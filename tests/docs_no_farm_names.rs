//! Docs and READMEs must not carry a tailnet MagicDNS suffix or a tailnet
//! carrier-grade-NAT range address. The patterns are built at runtime so this
//! source never spells them out.

use std::fs;
use std::path::{Path, PathBuf};

/// Files another open item is editing; remove from this list once they land.
const EXCLUDED: &[&str] = &[
    // held by the setup-console items (protocol doc)
    "docs/setup-console-protocol.md",
    // held by g1-row / security-doc-console
    "docs/setup-console-security.md",
    // held by setup-console-e2e
    "docs/mutants/setup_console.md",
];

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            collect(&p, out);
        } else if p.extension().is_some_and(|x| x == "md") {
            out.push(p);
        }
    }
}

/// True if `text` holds a dotted quad whose first octet is 100 and second is
/// in 64..=127.
fn has_cgnat_addr(text: &str) -> Option<String> {
    let b = text.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_digit() && (i == 0 || !(b[i - 1].is_ascii_digit() || b[i - 1] == b'.')) {
            let mut j = i;
            while j < b.len() && (b[j].is_ascii_digit() || b[j] == b'.') {
                j += 1;
            }
            let parts: Vec<&str> = text[i..j].split('.').collect();
            // A CIDR range description ("<addr>/10") names the range, not a host.
            let is_range = text[j..].starts_with("/10");
            if parts.len() >= 3 && !is_range {
                let a = parts[0].parse::<u32>().ok();
                let s = parts[1].parse::<u32>().ok();
                if a == Some(100) && s.is_some_and(|s| (64..=127).contains(&s)) {
                    return Some(text[i..j].to_string());
                }
            }
            i = j;
        } else {
            i += 1;
        }
    }
    None
}

#[test]
fn docs_carry_no_tailnet_suffix_or_address() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let suffix = format!(".{}", ["ts", "net"].join("."));
    let suffix = suffix.as_str();
    let mut files = vec![root.join("README.md"), root.join("README.ja.md")];
    collect(&root.join("docs"), &mut files);
    let mut hits = Vec::new();
    for f in files {
        let rel = f
            .strip_prefix(root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        if EXCLUDED.contains(&rel.as_str()) {
            continue;
        }
        let Ok(text) = fs::read_to_string(&f) else {
            continue;
        };
        for (n, line) in text.lines().enumerate() {
            if line.contains(suffix) {
                hits.push(format!("{rel}:{}: tailnet suffix", n + 1));
            }
            if let Some(a) = has_cgnat_addr(line) {
                hits.push(format!("{rel}:{}: tailnet address {a}", n + 1));
            }
        }
    }
    assert!(hits.is_empty(), "farm names in docs:\n{}", hits.join("\n"));
}
