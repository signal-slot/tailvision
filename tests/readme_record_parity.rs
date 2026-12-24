//! The record sections of README.md and README.ja.md must stay in step:
//! same code blocks, inline code spans, paths, parameter names, numbers and
//! table shapes. Prose may differ between English and Japanese.

#[path = "support/paths.rs"]
mod paths;

use std::collections::BTreeSet;

fn read(name: &str) -> String {
    let path = paths::repo(name).display().to_string();
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// Body of the `## ` section whose title starts with one of `prefixes`.
fn section(doc: &str, prefixes: &[&str]) -> String {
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
            inside = prefixes.iter().any(|p| line[3..].starts_with(p));
            continue;
        }
        if inside {
            out.push(line);
        }
    }
    assert!(!out.is_empty(), "no section starting with {prefixes:?}");
    out.join("\n")
}

fn en() -> String {
    section(&read("README.md"), &["Recording"])
}
fn ja() -> String {
    section(&read("README.ja.md"), &["録画"])
}

/// Contents of fenced code blocks, in order.
fn code_blocks(s: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut cur: Option<Vec<&str>> = None;
    for line in s.lines() {
        if line.starts_with("```") {
            match cur.take() {
                Some(b) => blocks.push(b.join("\n")),
                None => cur = Some(vec![line]),
            }
        } else if let Some(b) = cur.as_mut() {
            b.push(line);
        }
    }
    assert!(cur.is_none(), "unterminated code fence");
    blocks
}

/// Text with fenced code blocks removed.
fn prose(s: &str) -> String {
    let mut out = String::new();
    let mut fenced = false;
    for line in s.lines() {
        if line.starts_with("```") {
            fenced = !fenced;
        } else if !fenced {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

fn inline_code(s: &str) -> BTreeSet<String> {
    let p = prose(s);
    p.split('`')
        .skip(1)
        .step_by(2)
        .map(str::to_string)
        .collect()
}

fn numbers(s: &str) -> BTreeSet<String> {
    let mut set = BTreeSet::new();
    let mut cur = String::new();
    let flush = |cur: &mut String, set: &mut BTreeSet<String>| {
        // "1..60" is a range: the same numbers as "1〜60".
        for t in cur.split("..") {
            let t = t.trim_end_matches('.');
            if !t.is_empty() {
                set.insert(t.to_string());
            }
        }
        cur.clear();
    };
    for c in prose(s).chars() {
        if c.is_ascii_digit() || (c == '.' && !cur.is_empty()) {
            cur.push(c);
        } else {
            flush(&mut cur, &mut set);
        }
    }
    flush(&mut cur, &mut set);
    set
}

/// Number of rows of each table (header and separator included).
fn table_rows(s: &str) -> Vec<usize> {
    let mut tables = Vec::new();
    let mut n = 0;
    for line in prose(s).lines() {
        if line.starts_with('|') {
            n += 1;
        } else if n > 0 {
            tables.push(n);
            n = 0;
        }
    }
    if n > 0 {
        tables.push(n);
    }
    tables
}

fn table_columns(s: &str) -> Vec<usize> {
    prose(s)
        .lines()
        .filter(|l| l.starts_with('|'))
        .map(|l| l.matches('|').count())
        .collect()
}

#[test]
fn sections_exist_and_are_not_empty() {
    assert!(en().len() > 500);
    assert!(ja().len() > 500);
}

#[test]
fn code_blocks_are_identical() {
    let (e, j) = (code_blocks(&en()), code_blocks(&ja()));
    assert_eq!(e, j);
}

#[test]
fn inline_code_spans_match() {
    let (e, j) = (inline_code(&en()), inline_code(&ja()));
    let only_en: Vec<_> = e.difference(&j).collect();
    let only_ja: Vec<_> = j.difference(&e).collect();
    assert!(
        only_en.is_empty() && only_ja.is_empty(),
        "only in README.md: {only_en:?}; only in README.ja.md: {only_ja:?}"
    );
}

#[test]
fn parameter_names_are_named_in_both() {
    let (e, j) = (en(), ja());
    for name in [
        "seconds",
        "fps",
        "crop",
        "screen",
        "region",
        "reuse_detection",
    ] {
        let tick = format!("`{name}`");
        assert!(e.contains(&tick), "README.md lacks {tick}");
        assert!(j.contains(&tick), "README.ja.md lacks {tick}");
    }
    for q in ["region=x0,y0,x1,y1", "?seconds=N"] {
        assert!(e.contains(q), "README.md lacks {q}");
        assert!(j.contains(q), "README.ja.md lacks {q}");
    }
}

#[test]
fn urls_and_paths_match() {
    for needle in [
        "/record.mp4",
        "/recordings/<id>/video.mp4",
        "report.json",
        "--record-dir",
    ] {
        assert!(en().contains(needle), "README.md lacks {needle}");
        assert!(ja().contains(needle), "README.ja.md lacks {needle}");
    }
}

#[test]
fn numbers_match() {
    let (e, j) = (numbers(&en()), numbers(&ja()));
    let only_en: Vec<_> = e.difference(&j).collect();
    let only_ja: Vec<_> = j.difference(&e).collect();
    assert!(
        only_en.is_empty() && only_ja.is_empty(),
        "only in README.md: {only_en:?}; only in README.ja.md: {only_ja:?}"
    );
}

#[test]
fn tables_have_the_same_shape() {
    let (e, j) = (en(), ja());
    assert!(!table_rows(&e).is_empty());
    assert_eq!(table_rows(&e), table_rows(&j), "table row counts");
    assert_eq!(table_columns(&e), table_columns(&j), "table column counts");
}

#[test]
fn http_table_row_for_record_matches() {
    let row = |doc: &str| {
        doc.lines()
            .find(|l| l.starts_with("| `/record.mp4`"))
            .map(inline_code)
            .unwrap_or_else(|| panic!("no /record.mp4 row in the HTTP endpoints table"))
    };
    assert_eq!(row(&read("README.md")), row(&read("README.ja.md")));
}

#[test]
fn tools_table_lists_record_in_both() {
    // The MCP tools table must list `record` in both files.
    for f in ["README.md", "README.ja.md"] {
        assert!(
            read(f).lines().any(|l| l.starts_with("| `record`")),
            "{f}: no `record` row in the tools table"
        );
    }
}

// ---- c9: language-independent markers (docs item fills in the content) ----

/// `NxM` sizes and `N fps` rates in the record section, as "2304x1296" / "56fps".
fn mode_tokens(s: &str) -> BTreeSet<String> {
    let b: Vec<char> = s.chars().collect();
    let mut set = BTreeSet::new();
    let digits = |from: usize| b[from..].iter().take_while(|c| c.is_ascii_digit()).count();
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_digit() && (i == 0 || !(b[i - 1].is_ascii_digit() || b[i - 1] == '.')) {
            let n = digits(i);
            let num: String = b[i..i + n].iter().collect();
            let j = i + n;
            if b.get(j) == Some(&'x') && b.get(j + 1).is_some_and(|c| c.is_ascii_digit()) {
                let m = digits(j + 1);
                let h: String = b[j + 1..j + 1 + m].iter().collect();
                set.insert(format!("{num}x{h}"));
            } else {
                let mut k = j;
                while b.get(k) == Some(&' ') {
                    k += 1;
                }
                if b[k.min(b.len())..].starts_with(&['f', 'p', 's']) {
                    set.insert(format!("{num}fps"));
                }
            }
            i = j.max(i + 1);
        } else {
            i += 1;
        }
    }
    set
}

#[test]
fn mode_table_sizes_and_rates_are_the_same_in_both() {
    let (e, j) = (mode_tokens(&en()), mode_tokens(&ja()));
    assert_eq!(e, j, "NxM / N fps tokens of the record sections differ");
}

#[test]
fn record_sections_carry_the_mode_table_numbers() {
    for (name, s) in [("README.md", en()), ("README.ja.md", ja())] {
        let t = mode_tokens(&s);
        assert!(
            t.contains("2304x1296"),
            "{name}: no 2304x1296 in the record section: {t:?}"
        );
        assert!(
            t.iter().any(|x| x.ends_with("fps")),
            "{name}: no N fps value: {t:?}"
        );
    }
}

#[test]
fn record_sections_name_tool_endpoint_and_query_parameters() {
    for (name, s) in [("README.md", en()), ("README.ja.md", ja())] {
        for m in [
            "`record`",
            "/record.mp4",
            "seconds",
            "fps",
            "crop",
            "region",
            "reuse",
            "reuse_detection",
        ] {
            assert!(s.contains(m), "{name}: record section lacks {m}");
        }
    }
}

#[test]
#[ignore = "until the docs item lands"]
fn banding_is_explained_in_each_language() {
    assert!(
        en().to_lowercase().contains("banding"),
        "README.md: no 'banding'"
    );
    assert!(
        ja().contains("バンディング"),
        "README.ja.md: no 'バンディング'"
    );
    assert!(read("lichee/README.md").to_lowercase().contains("banding"));
}

#[test]
fn lichee_readme_documents_modes_and_full_frame_exposure() {
    let l = read("lichee/README.md");
    for m in ["2304x1296", "fps", "xposure", "banding", "record"] {
        assert!(l.contains(m), "lichee/README.md lacks {m}");
    }
}
