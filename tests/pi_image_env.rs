//! deploy/image.env.example must document every setting deploy/build-image.sh
//! reads, and must not carry settings nothing reads.
//!
//! Rule for "a setting the script reads": an upper-case variable the script
//! gives a default with `${NAME:-...}` (the form every user-facing setting
//! uses), plus TV_HOSTNAME and HOSTNAME (read with `${X:-}` chains too).
//! Not settings, by design:
//! - `ENV_ONLY`: knobs for the calling environment. BASE_IMAGE_URL and
//!   TAILSCALE_VERSION are defaulted before the env file is sourced, so an
//!   empty `NAME=` line in the file would blank them; IMAGE_ENV chooses the
//!   file itself; CARGO_TARGET_DIR is cargo's own; BUILD_DIR picks the build
//!   directory (a build-host setting, not a per-unit one).
//! - HOSTNAME is the old alias of TV_HOSTNAME; the example names it in a
//!   comment only (the shell's own HOSTNAME must never be used).
//!
//! Variables of the example are the active `NAME=` lines. The example is
//! shared with deploy/build-image-lichee.sh, so `LICHEE_ONLY` entries are
//! accepted when that sibling script (read as text) reads them.

#[path = "support/paths.rs"]
mod paths;

use std::collections::BTreeSet;

const ENV_ONLY: &[&str] = &[
    "BASE_IMAGE_URL",
    "TAILSCALE_VERSION",
    "IMAGE_ENV",
    "CARGO_TARGET_DIR",
    "BUILD_DIR",
    "HOSTNAME",
];
const LICHEE_ONLY: &[&str] = &["LICHEE_USB_NETWORK"];

fn read(rel: &str) -> String {
    std::fs::read_to_string(paths::repo(rel)).unwrap()
}

fn is_name(s: &str) -> bool {
    !s.is_empty()
        && s.starts_with(|c: char| c.is_ascii_uppercase())
        && s.chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

/// Names X in `${X:-` on non-comment lines.
fn script_settings(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for line in text.lines().filter(|l| !l.trim_start().starts_with('#')) {
        let mut rest = line;
        while let Some(i) = rest.find("${") {
            rest = &rest[i + 2..];
            if let Some(j) = rest.find(":-")
                && is_name(&rest[..j])
            {
                out.insert(rest[..j].to_string());
            }
        }
    }
    out
}

/// Names of active `NAME=` lines.
fn example_vars(text: &str) -> BTreeSet<String> {
    text.lines()
        .filter_map(|l| l.split_once('='))
        .map(|(n, _)| n)
        .filter(|n| is_name(n))
        .map(String::from)
        .collect()
}

#[test]
fn every_setting_the_script_reads_is_in_the_example() {
    let script = script_settings(&read("deploy/build-image.sh"));
    let example = example_vars(&read("deploy/image.env.example"));
    assert!(script.len() >= 8, "extraction found too little: {script:?}");
    let missing: Vec<_> = script
        .iter()
        .filter(|v| !ENV_ONLY.contains(&v.as_str()) && !example.contains(*v))
        .collect();
    assert!(missing.is_empty(), "not in image.env.example: {missing:?}");
}

#[test]
fn every_variable_in_the_example_is_used() {
    let script = read("deploy/build-image.sh");
    let lichee = read("deploy/build-image-lichee.sh");
    let read_by = |text: &str, v: &str| script_settings(text).contains(v);
    let stale: Vec<_> = example_vars(&read("deploy/image.env.example"))
        .into_iter()
        .filter(|v| {
            !read_by(&script, v) && !(LICHEE_ONLY.contains(&v.as_str()) && read_by(&lichee, v))
        })
        .collect();
    assert!(stale.is_empty(), "unused in image.env.example: {stale:?}");
}

#[test]
fn rule_extracts_what_it_should() {
    let s = script_settings("A_B=\"${A_B:-x}\"\n# ${C:-1}\nz=\"${lower:-1}\" ${D1:-}\n");
    assert_eq!(s, ["A_B", "D1"].map(String::from).into());
    assert_eq!(example_vars("# X=1\nY=\nz=1\nW=a=b\n").len(), 2);
}
