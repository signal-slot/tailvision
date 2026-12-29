//! The setup page (`web/index.html`) pins its one inline script and one inline
//! style by hash in a Content-Security-Policy meta tag. Editing either without
//! updating the hash makes the page blank in the browser, so recompute them.

use base64::Engine as _;
use sha2::Digest as _;

fn hash(text: &str) -> String {
    let d = sha2::Sha256::digest(text.as_bytes());
    format!(
        "'sha256-{}'",
        base64::engine::general_purpose::STANDARD.encode(d)
    )
}

/// The text between `<tag>` and `</tag>`; the tag must occur exactly once.
fn inline<'a>(page: &'a str, tag: &str) -> &'a str {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    assert_eq!(page.matches(&open).count(), 1, "exactly one inline <{tag}>");
    let from = page.find(&open).unwrap() + open.len();
    let len = page[from..].find(&close).expect("closing tag");
    &page[from..from + len]
}

fn policy(page: &str) -> &str {
    let key = "http-equiv=\"Content-Security-Policy\" content=\"";
    let from = page.find(key).expect("CSP meta tag") + key.len();
    let len = page[from..].find('"').unwrap();
    &page[from..from + len]
}

#[test]
fn csp_hashes_match_the_inline_script_and_style() {
    let page = include_str!("../web/index.html");
    let csp = policy(page);
    let script = format!("script-src {};", hash(inline(page, "script")));
    let style = format!("style-src {};", hash(inline(page, "style")));
    assert!(csp.contains(&script), "script hash is stale: want {script}");
    assert!(csp.contains(&style), "style hash is stale: want {style}");
}

#[test]
fn csp_is_locked_down() {
    let csp = policy(include_str!("../web/index.html"));
    for d in [
        "default-src 'none'",
        "connect-src 'none'",
        "base-uri 'none'",
        "form-action 'none'",
    ] {
        assert!(csp.contains(d), "missing {d}");
    }
    assert!(!csp.contains("unsafe-inline") && !csp.contains("unsafe-eval"));
}
