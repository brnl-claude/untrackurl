//! UntrackURL's own tracker rules, one TOML file per tracker in `rules/trackers/`.

use regex::Regex;
use serde::Deserialize;

include!(concat!(env!("OUT_DIR"), "/tracker_files.rs"));

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TrackerFile {
    name: String,
    /// Hosts this tracker uses; a host also matches all of its subdomains.
    hosts: Vec<String>,
    #[serde(default)]
    unwrap: Vec<UnwrapFile>,
    /// The destination cannot be recovered offline; only following the redirect reveals it.
    #[serde(default)]
    redirect_required: bool,
    #[serde(default, rename = "test")]
    tests: Vec<RuleTest>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct UnwrapFile {
    /// Only apply when the URL path matches this regex.
    path: Option<String>,
    /// Take the target from this query parameter...
    param: Option<String>,
    /// ...or from capture group 1 of this regex, applied to the path (plus `?query`).
    capture: Option<String>,
    #[serde(default)]
    decode: Decode,
}

/// How an extracted value is decoded into the target URL.
#[derive(Debug, Clone, Copy, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Decode {
    /// Percent-decoding (already done by the URL parser for query parameters).
    #[default]
    Percent,
    Base64,
    Base64url,
    None,
}

/// An example from a rule file: `input` must clean to `expected`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuleTest {
    pub input: String,
    /// Expected clean URL. Omit for trackers that require a redirect.
    pub expected: Option<String>,
}

#[derive(Debug)]
pub struct Tracker {
    pub name: String,
    pub file: &'static str,
    hosts: Vec<String>,
    pub unwrap: Vec<Unwrap>,
    pub redirect_required: bool,
    pub tests: Vec<RuleTest>,
}

#[derive(Debug)]
pub struct Unwrap {
    pub path: Option<Regex>,
    pub source: Source,
    pub decode: Decode,
}

#[derive(Debug)]
pub enum Source {
    Param(String),
    Capture(Regex),
}

impl Tracker {
    pub fn matches_host(&self, host: &str) -> bool {
        let host = host.trim_end_matches('.').to_ascii_lowercase();
        self.hosts
            .iter()
            .any(|h| host == *h || host.ends_with(&format!(".{h}")))
    }
}

/// Parse all embedded tracker files.
pub fn load() -> Result<Vec<Tracker>, String> {
    TRACKER_FILES.iter().map(|(f, s)| parse(f, s)).collect()
}

fn parse(file: &'static str, src: &str) -> Result<Tracker, String> {
    let err = |e: String| format!("rules/trackers/{file}: {e}");
    let t: TrackerFile = toml::from_str(src).map_err(|e| err(e.to_string()))?;
    if t.hosts.is_empty() {
        return Err(err("`hosts` must not be empty".into()));
    }
    if t.tests.is_empty() {
        return Err(err("at least one [[test]] is required".into()));
    }
    if t.unwrap.is_empty() && !t.redirect_required {
        return Err(err(
            "needs [[unwrap]] rules or `redirect_required = true`".into()
        ));
    }
    let re = |s: &str| Regex::new(s).map_err(|e| err(e.to_string()));
    let unwrap = t
        .unwrap
        .into_iter()
        .map(|u| {
            let source = match (u.param, u.capture) {
                (Some(p), None) => Source::Param(p),
                (None, Some(c)) => Source::Capture(re(&c)?),
                _ => {
                    return Err(err(
                        "each [[unwrap]] needs exactly one of `param`, `capture`".into(),
                    ));
                }
            };
            Ok(Unwrap {
                path: u.path.as_deref().map(re).transpose()?,
                source,
                decode: u.decode,
            })
        })
        .collect::<Result<_, _>>()?;
    Ok(Tracker {
        name: t.name,
        file,
        hosts: t
            .hosts
            .into_iter()
            .map(|h| h.to_ascii_lowercase())
            .collect(),
        unwrap,
        redirect_required: t.redirect_required,
        tests: t.tests,
    })
}
