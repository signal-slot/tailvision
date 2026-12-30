//! The setup sections of README.md and README.ja.md must stay in step and
//! say the same USB-first story: setup over the USB cable with the page on
//! GitHub Pages, name first, the hotspot only with `--hotspot`, and
//! `--no-usb-setup` to turn the console off.

#[path = "support/paths.rs"]
mod paths;

use std::collections::BTreeSet;

const PAGE: &str = "signal-slot.github.io/tailvision";

fn read(name: &str) -> String {
    let path = paths::repo(name).display().to_string();
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// Body of the `## ` section whose title starts with `prefix`, its `###`
/// subsections included.
fn section(doc: &str, prefix: &str) -> String {
    let mut out = Vec::new();
    let mut inside = false;
    let mut fenced = false;
    for line in doc.lines() {
        if line.starts_with("```") {
            fenced = !fenced;
        }
        if !fenced && line.starts_with("## ") {
            if inside {
                break;
            }
            inside = line[3..].starts_with(prefix);
            continue;
        }
        if inside {
            out.push(line);
        }
    }
    assert!(!out.is_empty(), "no section starting with {prefix:?}");
    out.join("\n")
}

fn en() -> String {
    read("README.md")
}
fn ja() -> String {
    read("README.ja.md")
}
fn en_setup() -> String {
    section(&en(), "First boot")
}
fn ja_setup() -> String {
    section(&ja(), "初回起動")
}

/// `--flag` names (letters, digits, hyphens) in `s`.
fn flags(s: &str) -> BTreeSet<String> {
    let mut set = BTreeSet::new();
    let b: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i + 2 < b.len() {
        let after_word = i > 0 && (b[i - 1].is_alphanumeric() || b[i - 1] == '-');
        if b[i] == '-' && b[i + 1] == '-' && !after_word && b[i + 2].is_ascii_lowercase() {
            let mut j = i + 2;
            while j < b.len() && (b[j].is_ascii_lowercase() || b[j].is_ascii_digit() || b[j] == '-')
            {
                j += 1;
            }
            let f: String = b[i..j].iter().collect();
            set.insert(f.trim_end_matches('-').to_string());
            i = j;
        } else {
            i += 1;
        }
    }
    set
}

/// Blank-line separated paragraphs (a code block without blank lines is one).
fn paragraphs(s: &str) -> Vec<String> {
    s.split("\n\n").map(str::to_string).collect()
}

#[test]
fn setup_sections_exist_and_are_not_empty() {
    assert!(en_setup().len() > 1000);
    assert!(ja_setup().len() > 500);
}

#[test]
fn both_name_the_published_page() {
    for (name, s) in [("README.md", en()), ("README.ja.md", ja())] {
        assert!(s.contains(PAGE), "{name}: no {PAGE}");
    }
    for (name, s) in [("README.md", en_setup()), ("README.ja.md", ja_setup())] {
        assert!(s.contains(PAGE), "{name}: First boot lacks {PAGE}");
        assert!(s.contains("web/index.html"), "{name}: no web/index.html");
    }
}

#[test]
fn both_document_no_usb_setup() {
    for (name, s) in [("README.md", en()), ("README.ja.md", ja())] {
        assert!(s.contains("--no-usb-setup"), "{name}: no --no-usb-setup");
    }
    for (name, s) in [("README.md", en_setup()), ("README.ja.md", ja_setup())] {
        assert!(
            s.contains("--no-usb-setup"),
            "{name}: First boot lacks --no-usb-setup"
        );
    }
}

#[test]
fn setup_steps_go_name_then_wifi_then_tailnet() {
    for (name, s) in [("README.md", en_setup()), ("README.ja.md", ja_setup())] {
        let at = |m: &str| s.find(m).unwrap_or_else(|| panic!("{name}: no {m}"));
        let (n, w, t) = (at("**Name**"), at("**Wi-Fi**"), at("**Your tailnet**"));
        assert!(n < w && w < t, "{name}: steps out of order");
    }
}

#[test]
fn hotspot_is_opt_in_in_both() {
    // The heading says it is off by default.
    assert!(en().contains("### The setup hotspot (off by default)"));
    assert!(ja().contains("### セットアップ用ホットスポット(既定ではオフ)"));
    // `--hotspot` is what turns it on, and `--hotspot-after` alone does not.
    for (name, s) in [("README.md", en()), ("README.ja.md", ja())] {
        assert!(
            s.contains("`--hotspot` ")
                || s.contains("`--hotspot`に")
                || s.contains("`--hotspot` を"),
            "{name}: `--hotspot` is not described"
        );
        assert!(
            s.contains("`--hotspot-after` on its own does nothing")
                || s.contains("`--hotspot-after` だけでは何も起きない"),
            "{name}: no note that --hotspot-after alone does nothing"
        );
    }
}

#[test]
fn hotspot_after_is_never_the_path_without_hotspot() {
    for (name, s) in [("README.md", en()), ("README.ja.md", ja())] {
        for p in paragraphs(&s) {
            if flags(&p).contains("--hotspot-after") {
                assert!(
                    flags(&p).contains("--hotspot"),
                    "{name}: a paragraph names --hotspot-after without --hotspot:\n{p}"
                );
            }
        }
        let lower = s.to_lowercase();
        for stale in [
            "rely on the hotspot",
            "relies on the hotspot",
            "ホットスポットに頼",
        ] {
            assert!(!lower.contains(stale), "{name}: stale wording {stale:?}");
        }
    }
}

#[test]
fn builder_wifi_prompt_points_to_usb_not_hotspot() {
    for (name, s) in [("README.md", en()), ("README.ja.md", ja())] {
        let sec = section(
            &s,
            if name == "README.md" {
                "Making the SD"
            } else {
                "SD カード"
            },
        );
        let p = paragraphs(&sec)
            .into_iter()
            .find(|p| p.contains("auth key"))
            .unwrap_or_else(|| panic!("{name}: no builder prompt paragraph"));
        assert!(
            p.contains("USB"),
            "{name}: Wi-Fi prompt paragraph does not mention the USB cable:\n{p}"
        );
        assert!(
            !flags(&p).contains("--hotspot"),
            "{name}: Wi-Fi prompt paragraph sends the reader to --hotspot:\n{p}"
        );
    }
}

#[test]
fn flags_in_the_setup_sections_match() {
    let (e, j) = (flags(&en_setup()), flags(&ja_setup()));
    assert!(e.contains("--no-usb-setup") && e.contains("--hotspot"));
    let only_en: Vec<_> = e.difference(&j).collect();
    let only_ja: Vec<_> = j.difference(&e).collect();
    assert!(
        only_en.is_empty() && only_ja.is_empty(),
        "only in README.md: {only_en:?}; only in README.ja.md: {only_ja:?}"
    );
}

#[test]
fn flags_of_the_options_synopsis_match() {
    let block = |s: String| {
        let sec = section(
            &s,
            if s.contains("## Options") {
                "Options"
            } else {
                "オプション"
            },
        );
        let start = sec.find("```").expect("no synopsis");
        let end = sec[start + 3..].find("```").expect("unterminated synopsis");
        flags(&sec[start..start + 3 + end])
    };
    assert_eq!(block(en()), block(ja()));
}
