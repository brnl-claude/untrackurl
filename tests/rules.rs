//! Runs every `[[test]]` from `rules/trackers/*.toml`, plus engine behaviour tests.

use untrackurl::engine::{Action, Cleaner, Error};

fn cleaner() -> Cleaner {
    Cleaner::new().expect("bundled rules are valid")
}

#[test]
fn every_tracker_rule_test_passes() {
    let c = cleaner();
    assert!(!c.trackers().is_empty());
    let mut failures = Vec::new();
    for t in c.trackers() {
        for test in &t.tests {
            let out = c.clean(&test.input).unwrap();
            let ok = match &test.expected {
                Some(exp) => &out.url == exp,
                None => out.redirect_required,
            };
            if !ok {
                failures.push(format!(
                    "{} ({}):\n  input:    {}\n  expected: {}\n  got:      {} (redirect_required={})",
                    t.file,
                    t.name,
                    test.input,
                    test.expected.as_deref().unwrap_or("<redirect_required>"),
                    out.url,
                    out.redirect_required
                ));
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

#[test]
fn strips_utm_parameters_and_keeps_others() {
    let out = cleaner()
        .clean("https://example.com/a?utm_source=x&id=5&utm_medium=email&fbclid=abc")
        .unwrap();
    assert_eq!(out.url, "https://example.com/a?id=5");
    assert!(out.changed);
    assert!(out.steps.iter().any(|s| matches!(&s.action, Action::StripParams { params } if params.contains(&"utm_source".to_string()))));
}

#[test]
fn clean_url_is_unchanged() {
    let out = cleaner().clean("https://example.com/path?q=1").unwrap();
    assert_eq!(out.url, "https://example.com/path?q=1");
    assert!(!out.changed);
    assert!(out.steps.is_empty());
}

#[test]
fn unwraps_clearurls_redirection() {
    let out = cleaner()
        .clean("https://www.google.com/url?q=https%3A%2F%2Fexample.com%2Fx&sa=D&usg=abc")
        .unwrap();
    assert_eq!(out.url, "https://example.com/x");
}

#[test]
fn unwraps_nested_wrappers() {
    let inner = "https%253A%252F%252Fexample.com%252Fdeep%253Futm_campaign%253Dx";
    let out = cleaner()
        .clean(&format!(
            "https://eur01.safelinks.protection.outlook.com/?url=https%3A%2F%2Fwww.awin1.com%2Fcread.php%3Fued%3D{inner}&data=x"
        ))
        .unwrap();
    assert_eq!(out.url, "https://example.com/deep");
    let unwraps = out
        .steps
        .iter()
        .filter(|s| matches!(s.action, Action::Unwrap { .. }))
        .count();
    assert_eq!(unwraps, 2);
}

#[test]
fn flags_opaque_trackers() {
    let out = cleaner()
        .clean("https://u1.ct.sendgrid.net/ls/click?upn=abc&utm_source=x")
        .unwrap();
    assert!(out.redirect_required);
    assert!(!out.changed, "opaque tracker URLs must be left intact");
}

#[test]
fn adds_missing_scheme() {
    let out = cleaner().clean("example.com/?utm_source=x").unwrap();
    assert_eq!(out.url, "https://example.com/");
}

#[test]
fn rejects_bad_input() {
    let c = cleaner();
    assert_eq!(
        c.clean("javascript:alert(1)"),
        Err(Error::UnsupportedScheme)
    );
    assert_eq!(
        c.clean("ftp://example.com/x"),
        Err(Error::UnsupportedScheme)
    );
    assert_eq!(c.clean("http://"), Err(Error::InvalidUrl));
}
