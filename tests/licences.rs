// SPDX-License-Identifier: MIT
//! Guards THIRD-PARTY-NOTICES.md.
//!
//! For both release targets, every crate in the normal dependency tree
//! (except tailvision itself) must be named in THIRD-PARTY-NOTICES.md, must
//! declare a licence, and that licence expression must be satisfiable without
//! GPL, AGPL or LGPL. Crates are matched by name, not version, so lock-file
//! patch bumps do not break the test; an added or dropped crate does.
//!
//! Needs only cargo and an already populated registry (`--locked`, no other
//! network use).

#[path = "support/paths.rs"]
mod paths;

use std::collections::BTreeSet;
use std::process::Command;

const TARGETS: [&str; 2] = [
    "arm-unknown-linux-musleabihf",
    "riscv64gc-unknown-linux-musl",
];

/// One line of `cargo tree --prefix none --format '{p}|{l}'`.
#[derive(Debug, PartialEq)]
struct Crate {
    name: String,
    licence: String,
}

/// Parse the cargo tree output. Handles the `(*)` duplicate marker, the
/// `(proc-macro)` / `(/path)` annotations after the version, and blank lines.
fn parse_tree(out: &str) -> Vec<Crate> {
    out.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let (pkg, lic) = l.split_once('|').unwrap_or((l, ""));
            let lic = lic.trim();
            let lic = lic.strip_suffix("(*)").unwrap_or(lic).trim();
            Crate {
                name: pkg.split_whitespace().next().unwrap_or("").to_string(),
                licence: lic.to_string(),
            }
        })
        .collect()
}

/// Crate names listed as `` - `name` `` bullets in the notices file.
fn notice_names(notices: &str) -> BTreeSet<String> {
    notices
        .lines()
        .filter_map(|l| l.trim_start().strip_prefix("- `"))
        .filter_map(|r| r.split_once('`').map(|(n, _)| n.to_string()))
        .collect()
}

/// Is the SPDX identifier a (L/A)GPL one?
fn is_copyleft_id(id: &str) -> bool {
    let u = id.to_ascii_uppercase();
    u.starts_with("GPL") || u.starts_with("AGPL") || u.starts_with("LGPL")
}

/// Can the SPDX expression be satisfied without GPL/AGPL/LGPL?
/// `OR` needs one good alternative, `AND` needs all. `WITH exception` is
/// ignored, `/` is the legacy spelling of `OR`. Unparseable input is false.
fn acceptable(expr: &str) -> bool {
    let spaced = expr
        .replace('(', " ( ")
        .replace(')', " ) ")
        .replace('/', " OR ");
    let toks: Vec<&str> = spaced.split_whitespace().collect();
    let mut pos = 0;
    let r = parse_or(&toks, &mut pos);
    r.is_some_and(|v| v) && pos == toks.len()
}

fn parse_or(t: &[&str], p: &mut usize) -> Option<bool> {
    let mut v = parse_and(t, p)?;
    while t.get(*p) == Some(&"OR") {
        *p += 1;
        let r = parse_and(t, p)?;
        v = v || r;
    }
    Some(v)
}

fn parse_and(t: &[&str], p: &mut usize) -> Option<bool> {
    let mut v = parse_atom(t, p)?;
    while t.get(*p) == Some(&"AND") {
        *p += 1;
        let r = parse_atom(t, p)?;
        v = v && r;
    }
    Some(v)
}

fn parse_atom(t: &[&str], p: &mut usize) -> Option<bool> {
    let tok = *t.get(*p)?;
    *p += 1;
    match tok {
        "(" => {
            let v = parse_or(t, p)?;
            if t.get(*p) != Some(&")") {
                return None;
            }
            *p += 1;
            Some(v)
        }
        ")" | "AND" | "OR" | "WITH" => None,
        id => {
            if t.get(*p) == Some(&"WITH") {
                *p += 2; // exception id
            }
            Some(!is_copyleft_id(id))
        }
    }
}

/// All problems found for a set of crates against the notices names.
fn check(crates: &[Crate], names: &BTreeSet<String>) -> Vec<String> {
    let mut errs = Vec::new();
    for c in crates {
        if c.name == "tailvision" {
            continue;
        }
        if !names.contains(&c.name) {
            errs.push(format!("{}: not listed in THIRD-PARTY-NOTICES.md", c.name));
        }
        if c.licence.is_empty() {
            errs.push(format!("{}: no licence expression", c.name));
        } else if !acceptable(&c.licence) {
            errs.push(format!(
                "{}: licence `{}` needs GPL/AGPL/LGPL (or is unparseable)",
                c.name, c.licence
            ));
        }
    }
    errs
}

/// A cargo that runs: `$CARGO`, the build-time cargo, then `cargo` on PATH.
/// Spawn errors and a non-zero `--version` both mean "not available".
/// `cargo tree` also runs `rustc -vV`, so rustc must run too.
fn working_cargo() -> Option<String> {
    let runs = |c: &str| {
        Command::new(c)
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success())
    };
    if !runs("rustc") {
        return None;
    }
    let env = std::env::var("CARGO").ok();
    env.into_iter()
        .chain([env!("CARGO").to_string(), "cargo".to_string()])
        .find(|c| runs(c))
}

fn tree(cargo: &str, target: &str) -> String {
    let out = Command::new(cargo)
        .current_dir(paths::repo_root())
        .args([
            "tree", "--locked", "-e", "normal", "--target", target, "--prefix", "none", "--format",
            "{p}|{l}",
        ])
        .output()
        .expect("run cargo tree");
    assert!(
        out.status.success(),
        "cargo tree --target {target} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).expect("utf-8 cargo tree output")
}

#[test]
fn dependency_licences_match_notices() {
    let Some(cargo) = working_cargo() else {
        eprintln!("skipped: cargo not available");
        return;
    };
    let path = paths::repo("THIRD-PARTY-NOTICES.md");
    let notices = std::fs::read_to_string(&path).expect("read THIRD-PARTY-NOTICES.md");
    let names = notice_names(&notices);
    assert!(!names.is_empty(), "no crate bullets found in notices file");
    let mut errs = Vec::new();
    for t in TARGETS {
        let crates = parse_tree(&tree(&cargo, t));
        assert!(crates.len() > 10, "suspiciously small tree for {t}");
        for e in check(&crates, &names) {
            errs.push(format!("[{t}] {e}"));
        }
    }
    errs.sort();
    errs.dedup();
    assert!(errs.is_empty(), "licence problems:\n{}", errs.join("\n"));
}

#[cfg(test)]
mod unit {
    use super::*;

    fn names(v: &[&str]) -> BTreeSet<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    fn run(tree: &str, listed: &[&str]) -> Vec<String> {
        check(&parse_tree(tree), &names(listed))
    }

    #[test]
    fn parses_markers_and_proc_macros() {
        let c = parse_tree(
            "tailvision v0.1.0 (/x)|MIT\nserde_derive v1.0.1 (proc-macro)|MIT OR Apache-2.0\nbytes v1.0.0|MIT (*)\n\n",
        );
        assert_eq!(c.len(), 3);
        assert_eq!(c[1].name, "serde_derive");
        assert_eq!(c[1].licence, "MIT OR Apache-2.0");
        assert_eq!(c[2].licence, "MIT");
    }

    #[test]
    fn notice_bullets_parse() {
        let n = notice_names("- `a_b` 1.0 — MIT (used: MIT)\ntext\n  - `c` 2 — X\n");
        assert_eq!(n, names(&["a_b", "c"]));
    }

    #[test]
    fn good_tree_passes() {
        let t = "tailvision v0.1.0 (/x)|MIT\nfoo v1.0.0|MIT OR Apache-2.0\nfoo v1.0.0|MIT OR Apache-2.0 (*)\n";
        assert!(run(t, &["foo"]).is_empty());
    }

    #[test]
    fn missing_crate_fails() {
        let e = run("foo v1.0.0|MIT\nbar v1.0.0|MIT\n", &["foo"]);
        assert_eq!(e.len(), 1);
        assert!(e[0].starts_with("bar:"), "{e:?}");
    }

    #[test]
    fn missing_licence_fails() {
        let e = run("foo v1.0.0|\n", &["foo"]);
        assert!(e[0].contains("no licence"), "{e:?}");
    }

    #[test]
    fn gpl_only_fails() {
        assert_eq!(run("foo v1.0.0|GPL-2.0\n", &["foo"]).len(), 1);
    }

    #[test]
    fn agpl_fails() {
        assert_eq!(run("foo v1.0.0|AGPL-3.0\n", &["foo"]).len(), 1);
        assert_eq!(run("foo v1.0.0|LGPL-2.1-only\n", &["foo"]).len(), 1);
    }

    #[test]
    fn gpl_in_and_fails() {
        assert!(!acceptable("MIT AND GPL-2.0"));
        assert!(!acceptable("(MIT OR Apache-2.0) AND GPL-3.0-only"));
    }

    #[test]
    fn or_alternative_passes() {
        assert!(acceptable("MIT OR Apache-2.0 OR LGPL-2.1-or-later"));
        assert!(acceptable("(MIT OR Apache-2.0) AND IJG"));
        assert!(acceptable("Apache-2.0 WITH LLVM-exception"));
        assert!(acceptable("MIT/Apache-2.0"));
        assert!(run("foo v1.0.0|GPL-2.0 OR MIT\n", &["foo"]).is_empty());
    }

    #[test]
    fn garbage_fails() {
        assert!(!acceptable("MIT AND"));
        assert!(!acceptable("(MIT"));
    }
}
