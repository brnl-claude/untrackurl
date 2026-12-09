//! Optional server-side redirect check: follows a tracker's redirect chain to reveal the destination.
//!
//! Only public IP addresses are contacted (also after DNS resolution, so DNS rebinding cannot reach
//! internal services), only ports 80 and 443 are allowed, no cookies are kept and response bodies
//! are never read.

use std::{
    collections::HashMap,
    net::{IpAddr, SocketAddr},
    sync::Mutex,
    time::{Duration, Instant},
};

use reqwest::{
    dns::{Addrs, Name, Resolve, Resolving},
    header::LOCATION,
    redirect,
};
use serde::Serialize;
use url::{Host, Url};

use crate::engine::{Cleaned, Cleaner};

#[derive(Debug)]
pub enum Error {
    Invalid(crate::engine::Error),
    Forbidden,
    Upstream,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Invalid(e) => e.fmt(f),
            Error::Forbidden => f.write_str("this destination is not allowed"),
            Error::Upstream => f.write_str("could not follow the redirect"),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Resolved {
    /// Every URL visited, starting with the input.
    pub hops: Vec<String>,
    /// The cleaned final URL.
    pub result: Cleaned,
}

pub struct Resolver {
    client: reqwest::Client,
    max_hops: usize,
}

impl Resolver {
    /// # Errors
    /// Fails when the HTTP client cannot be built.
    pub fn new(timeout: Duration, max_hops: usize) -> Result<Self, reqwest::Error> {
        let client = reqwest::Client::builder()
            .redirect(redirect::Policy::none())
            .no_proxy()
            .dns_resolver(PublicOnly)
            .timeout(timeout)
            .user_agent("Mozilla/5.0 (compatible; UntrackURL)")
            .build()?;
        Ok(Self { client, max_hops })
    }

    /// Follow redirects from `input` until the chain leaves known trackers or ends.
    ///
    /// # Errors
    /// See [`Error`].
    pub async fn resolve(&self, cleaner: &Cleaner, input: &str) -> Result<Resolved, Error> {
        let mut url: Url = cleaner
            .clean(input)
            .map_err(Error::Invalid)
            .map(|c| c.url.parse().expect("cleaned URLs are valid"))?;
        let mut hops = vec![url.to_string()];
        for _ in 0..self.max_hops {
            check_allowed(&url)?;
            let res = self
                .client
                .get(url.clone())
                .send()
                .await
                .map_err(|_| Error::Upstream)?;
            if !res.status().is_redirection() {
                break;
            }
            let next = res
                .headers()
                .get(LOCATION)
                .and_then(|l| l.to_str().ok())
                .and_then(|l| url.join(l).ok())
                .filter(|u| matches!(u.scheme(), "http" | "https"))
                .ok_or(Error::Upstream)?;
            drop(res);
            url = next;
            hops.push(url.to_string());
            // Stop as soon as the chain has left the trackers: the destination itself is never
            // contacted.
            if !cleaner
                .clean(url.as_str())
                .is_ok_and(|c| c.redirect_required)
            {
                break;
            }
        }
        let result = cleaner.clean(url.as_str()).map_err(Error::Invalid)?;
        Ok(Resolved { hops, result })
    }
}

fn check_allowed(url: &Url) -> Result<(), Error> {
    if !matches!(url.port_or_known_default(), Some(80 | 443)) {
        return Err(Error::Forbidden);
    }
    match url.host() {
        Some(Host::Ipv4(ip)) if !is_public(IpAddr::V4(ip)) => Err(Error::Forbidden),
        Some(Host::Ipv6(ip)) if !is_public(IpAddr::V6(ip)) => Err(Error::Forbidden),
        Some(Host::Domain(d)) if d == "localhost" || d.ends_with(".localhost") => {
            Err(Error::Forbidden)
        }
        Some(_) => Ok(()),
        None => Err(Error::Forbidden),
    }
}

/// Whether an address is on the public internet.
pub fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, ..] = v4.octets();
            !(v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local()
                || v4.is_broadcast()
                || v4.is_documentation()
                || v4.is_unspecified()
                || v4.is_multicast()
                || a == 0
                || a >= 240
                || (a == 100 && (64..128).contains(&b)) // shared address space (CGNAT)
                || (a == 198 && (18..20).contains(&b)) // benchmarking
                || (a == 192 && b == 0 && v4.octets()[2] == 0)) // IETF protocol assignments
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_public(IpAddr::V4(v4));
            }
            let s = v6.segments();
            !(v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (s[0] & 0xfe00) == 0xfc00 // unique local
                || (s[0] & 0xffc0) == 0xfe80 // link local
                || (s[0] == 0x2001 && s[1] == 0x0db8) // documentation
                || (s[0] == 0x0064 && s[1] == 0xff9b)) // NAT64
        }
    }
}

/// DNS resolver that only returns public addresses.
struct PublicOnly;

impl Resolve for PublicOnly {
    fn resolve(&self, name: Name) -> Resolving {
        Box::pin(async move {
            let addrs: Vec<SocketAddr> = tokio::net::lookup_host((name.as_str(), 0))
                .await?
                .filter(|a| is_public(a.ip()))
                .collect();
            if addrs.is_empty() {
                return Err("no public address".into());
            }
            Ok(Box::new(addrs.into_iter()) as Addrs)
        })
    }
}

/// A simple fixed-window rate limiter per client IP.
pub struct RateLimiter {
    per_minute: u32,
    windows: Mutex<HashMap<IpAddr, (Instant, u32)>>,
}

impl RateLimiter {
    pub fn new(per_minute: u32) -> Self {
        Self {
            per_minute,
            windows: Mutex::new(HashMap::new()),
        }
    }

    /// Record a request; returns `false` when the client is over its limit.
    pub fn check(&self, ip: IpAddr) -> bool {
        let now = Instant::now();
        let window = Duration::from_secs(60);
        let mut map = self.windows.lock().unwrap_or_else(|e| e.into_inner());
        if map.len() > 10_000 {
            map.retain(|_, (start, _)| now.duration_since(*start) < window);
        }
        let entry = map.entry(ip).or_insert((now, 0));
        if now.duration_since(entry.0) >= window {
            *entry = (now, 0);
        }
        entry.1 += 1;
        entry.1 <= self.per_minute
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_addresses_are_not_public() {
        for ip in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "::1",
            "fd00::1",
            "fe80::1",
            "::ffff:10.0.0.1",
        ] {
            assert!(!is_public(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["1.1.1.1", "93.184.216.34", "2606:4700:4700::1111"] {
            assert!(is_public(ip.parse().unwrap()), "{ip}");
        }
    }

    #[test]
    fn blocks_internal_urls() {
        for u in [
            "http://127.0.0.1/",
            "http://[::1]/",
            "http://localhost/",
            "https://example.com:8443/",
            "http://169.254.169.254/latest/meta-data",
        ] {
            assert!(check_allowed(&u.parse().unwrap()).is_err(), "{u}");
        }
        assert!(check_allowed(&"https://example.com/".parse().unwrap()).is_ok());
    }

    #[test]
    fn rate_limiter_limits_per_ip() {
        let rl = RateLimiter::new(2);
        let a: IpAddr = "1.2.3.4".parse().unwrap();
        assert!(rl.check(a) && rl.check(a));
        assert!(!rl.check(a));
        assert!(rl.check("5.6.7.8".parse().unwrap()));
    }
}
