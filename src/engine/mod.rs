//! The cleaning engine: unwrap tracking redirects and strip tracking parameters.

mod clearurls;
mod trackers;

use base64::{Engine as _, engine::general_purpose as b64};
use percent_encoding::percent_decode_str;
use serde::Serialize;
use url::Url;

pub use trackers::{Decode, RuleTest, Tracker};

/// Upper bound on nested wrappers (a tracker wrapping a tracker wrapping …).
const MAX_DEPTH: usize = 10;

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    InvalidUrl,
    UnsupportedScheme,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Error::InvalidUrl => "not a valid URL",
            Error::UnsupportedScheme => "only http and https URLs are supported",
        })
    }
}

impl std::error::Error for Error {}

/// The result of cleaning one URL.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Cleaned {
    /// The cleaned URL.
    pub url: String,
    /// Whether anything was changed.
    pub changed: bool,
    /// The destination is hidden by a tracker and can only be revealed by following the redirect.
    pub redirect_required: bool,
    /// What was done, in order.
    pub steps: Vec<Step>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Step {
    /// The rule that matched, e.g. `Amazon SES click tracking` or `clearurls:google`.
    pub rule: String,
    pub action: Action,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case", tag = "type")]
pub enum Action {
    /// The tracking wrapper was removed; `url` is the URL it pointed to.
    Unwrap { url: String },
    /// These query parameters were removed.
    StripParams { params: Vec<String> },
    /// A ClearURLs raw rule removed part of the URL.
    RawRule,
}

/// Holds the compiled rule sets. Build it once and share it.
pub struct Cleaner {
    trackers: Vec<Tracker>,
    clearurls: Vec<clearurls::Provider>,
}

impl Cleaner {
    /// Load the bundled rules.
    ///
    /// # Errors
    /// Returns a description of the first invalid tracker rule file.
    pub fn new() -> Result<Self, String> {
        Ok(Self {
            trackers: trackers::load()?,
            clearurls: clearurls::load(),
        })
    }

    /// UntrackURL's own tracker rules.
    pub fn trackers(&self) -> &[Tracker] {
        &self.trackers
    }

    /// Clean a URL.
    ///
    /// # Errors
    /// Fails when the input is not an http(s) URL.
    pub fn clean(&self, input: &str) -> Result<Cleaned, Error> {
        let start = parse(input)?;
        let mut url = start.clone();
        let mut steps = Vec::new();

        for _ in 0..MAX_DEPTH {
            let Some((rule, next)) = self
                .unwrap_own(&url)
                .or_else(|| self.unwrap_clearurls(&url))
            else {
                break;
            };
            steps.push(Step {
                rule,
                action: Action::Unwrap {
                    url: next.to_string(),
                },
            });
            url = next;
        }

        let redirect_required = url.host_str().is_some_and(|h| {
            self.trackers
                .iter()
                .any(|t| t.redirect_required && t.matches_host(h))
        });
        if !redirect_required {
            self.strip(&mut url, &mut steps);
        }

        Ok(Cleaned {
            changed: url != start,
            url: url.into(),
            redirect_required,
            steps,
        })
    }

    fn unwrap_own(&self, url: &Url) -> Option<(String, Url)> {
        let host = url.host_str()?;
        let path = url.path();
        let subject = match url.query() {
            Some(q) => format!("{path}?{q}"),
            None => path.to_string(),
        };
        self.trackers
            .iter()
            .filter(|t| t.matches_host(host))
            .find_map(|t| {
                t.unwrap.iter().find_map(|u| {
                    if u.path.as_ref().is_some_and(|re| !re.is_match(path)) {
                        return None;
                    }
                    let (raw, already_decoded) = match &u.source {
                        trackers::Source::Param(name) => (
                            url.query_pairs().find(|(k, _)| k == name)?.1.into_owned(),
                            true,
                        ),
                        trackers::Source::Capture(re) => {
                            (re.captures(&subject)?.get(1)?.as_str().to_string(), false)
                        }
                    };
                    let decoded = decode(&raw, u.decode, already_decoded)?;
                    Some((t.name.clone(), parse_target(&decoded)?))
                })
            })
    }

    fn unwrap_clearurls(&self, url: &Url) -> Option<(String, Url)> {
        let s = url.as_str();
        self.clearurls
            .iter()
            .filter(|p| !p.redirections.is_empty() && p.applies_to(s))
            .find_map(|p| {
                p.redirections.iter().find_map(|re| {
                    let raw = re.captures(s)?.get(1)?.as_str();
                    let target = decode(raw, Decode::Percent, false)?;
                    Some((format!("clearurls:{}", p.name), parse_target(&target)?))
                })
            })
    }

    fn strip(&self, url: &mut Url, steps: &mut Vec<Step>) {
        for p in &self.clearurls {
            if !p.applies_to(url.as_str()) {
                continue;
            }
            let rule = || format!("clearurls:{}", p.name);
            for re in &p.raw_rules {
                let replaced = re.replace_all(url.as_str(), "");
                if replaced != url.as_str() {
                    if let Ok(u) = Url::parse(&replaced) {
                        *url = u;
                        steps.push(Step {
                            rule: rule(),
                            action: Action::RawRule,
                        });
                    }
                }
            }
            let (Some(params), Some(query)) = (&p.params, url.query()) else {
                continue;
            };
            let mut removed = Vec::new();
            let kept: Vec<&str> = query
                .split('&')
                .filter(|pair| {
                    let key = pair.split('=').next().unwrap_or_default();
                    let key = percent_decode_str(&key.replace('+', " "))
                        .decode_utf8_lossy()
                        .into_owned();
                    if !pair.is_empty() && params.is_match(&key) {
                        removed.push(key);
                        false
                    } else {
                        !pair.is_empty()
                    }
                })
                .collect();
            if !removed.is_empty() {
                let kept = kept.join("&");
                url.set_query((!kept.is_empty()).then_some(kept.as_str()));
                steps.push(Step {
                    rule: rule(),
                    action: Action::StripParams { params: removed },
                });
            }
        }
    }
}

/// Parse user input, adding `https://` when the scheme is missing.
fn parse(input: &str) -> Result<Url, Error> {
    let input = input.trim();
    let url = match Url::parse(input) {
        Ok(u) => u,
        Err(url::ParseError::RelativeUrlWithoutBase) => {
            Url::parse(&format!("https://{input}")).map_err(|_| Error::InvalidUrl)?
        }
        Err(_) => return Err(Error::InvalidUrl),
    };
    if !matches!(url.scheme(), "http" | "https") {
        return Err(Error::UnsupportedScheme);
    }
    if url.host_str().is_none_or(str::is_empty) {
        return Err(Error::InvalidUrl);
    }
    Ok(url)
}

/// An unwrapped target counts only if it is itself an http(s) URL.
fn parse_target(s: &str) -> Option<Url> {
    let url = Url::parse(s.trim()).ok()?;
    (matches!(url.scheme(), "http" | "https") && url.host_str().is_some()).then_some(url)
}

fn decode(raw: &str, how: Decode, already_percent_decoded: bool) -> Option<String> {
    match how {
        Decode::None => Some(raw.to_string()),
        Decode::Percent if already_percent_decoded => Some(raw.to_string()),
        Decode::Percent => percent_decode_str(raw).decode_utf8().ok().map(Into::into),
        Decode::Base64 | Decode::Base64url => {
            let raw = raw.trim_end_matches('=');
            [b64::STANDARD_NO_PAD, b64::URL_SAFE_NO_PAD]
                .iter()
                .find_map(|e| e.decode(raw).ok())
                .and_then(|b| String::from_utf8(b).ok())
        }
    }
}
