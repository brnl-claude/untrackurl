//! Support for the ClearURLs rule set (`rules/clearurls/data.min.json`, LGPL-3.0).

use regex::{Regex, RegexBuilder};
use serde::Deserialize;
use std::collections::BTreeMap;

const DATA: &str = include_str!("../../rules/clearurls/data.min.json");

#[derive(Deserialize)]
struct Data {
    providers: BTreeMap<String, ProviderData>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProviderData {
    url_pattern: String,
    #[serde(default)]
    rules: Vec<String>,
    #[serde(default)]
    referral_marketing: Vec<String>,
    #[serde(default)]
    raw_rules: Vec<String>,
    #[serde(default)]
    exceptions: Vec<String>,
    #[serde(default)]
    redirections: Vec<String>,
}

pub struct Provider {
    pub name: String,
    url_pattern: Regex,
    exceptions: Vec<Regex>,
    pub redirections: Vec<Regex>,
    pub raw_rules: Vec<Regex>,
    /// Matches a full (decoded) query parameter name that must be removed.
    pub params: Option<Regex>,
}

impl Provider {
    pub fn applies_to(&self, url: &str) -> bool {
        self.url_pattern.is_match(url) && !self.exceptions.iter().any(|e| e.is_match(url))
    }
}

fn ci(pattern: &str) -> Option<Regex> {
    RegexBuilder::new(pattern)
        .case_insensitive(true)
        .build()
        .ok()
}

/// Load the providers. Patterns the Rust regex engine cannot compile are skipped.
pub fn load() -> Vec<Provider> {
    let data: Data = serde_json::from_str(DATA).expect("valid ClearURLs data");
    data.providers
        .into_iter()
        .filter_map(|(name, p)| {
            let url_pattern = ci(&p.url_pattern)?;
            let rules: Vec<&String> = p.rules.iter().chain(&p.referral_marketing).collect();
            let params = if rules.is_empty() {
                None
            } else {
                let joined = rules
                    .iter()
                    .map(|r| format!("(?:{r})"))
                    .collect::<Vec<_>>()
                    .join("|");
                ci(&format!("^(?:{joined})$")).or_else(|| {
                    let ok: Vec<_> = rules
                        .iter()
                        .filter(|r| ci(r).is_some())
                        .map(|r| format!("(?:{r})"))
                        .collect();
                    ci(&format!("^(?:{})$", ok.join("|")))
                })
            };
            Some(Provider {
                name,
                url_pattern,
                exceptions: p.exceptions.iter().filter_map(|e| ci(e)).collect(),
                redirections: p.redirections.iter().filter_map(|e| ci(e)).collect(),
                raw_rules: p.raw_rules.iter().filter_map(|e| ci(e)).collect(),
                params,
            })
        })
        .collect()
}
