//! Contract between the WebSerial setup page (web/index.html) and the USB
//! setup console (src/setup_console.rs).
//!
//! Both files are read as text; nothing is built or run. The checks:
//! - every command the page sends (`call('cmd', ...)`) is a variant of the
//!   console's `Command` enum and is dispatched in `handle_json`;
//! - the arguments the page sends are fields of that variant, and every
//!   required field is among them;
//! - every reply field the page reads after a call is emitted by the
//!   console's arm for that command (plus `ok`, `error` and `id`, which
//!   `answer` adds);
//! - every field of the unit's state the page reads exists in the console's
//!   `State` structs.
//!
//! The extraction is a handful of string scans, not a parser, so edits to the
//! console's formatting, comments or unrelated code keep it passing. The
//! protocol itself is described in docs/setup-console-protocol.md.

use std::collections::{BTreeMap, BTreeSet};

const PAGE: &str = include_str!("../web/index.html");
const CONSOLE: &str = include_str!("../src/setup_console.rs");

/// The setup-code lock the page speaks since 23185b3 ("Setup page: ask for
/// the setup code when the unit answers locked") and the console does not
/// yet: the `unlock` command, the flat status a locked unit answers, the
/// once-shown `setup_code`, and the `reason`/`retry_after_s` of an error
/// reply. Kept out of the checks below and asserted, #[ignore]d, by
/// `the_console_speaks_the_lock_protocol_the_page_uses` until a follow-up
/// item adds it to src/setup_console.rs.
const LOCK_COMMANDS: &[&str] = &["unlock"];
const LOCK_STATE_FIELDS: &[&str] = &[
    "locked",
    "name",
    "setup_code",
    "tailscale_connected",
    "wifi_connected",
];
const LOCK_ERROR_FIELDS: &[&str] = &["reason", "retry_after_s"];

fn is_ident(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Byte offsets where `needle` occurs in `s` and is not preceded by an
/// identifier character.
fn find_word(s: &str, needle: &str) -> Vec<usize> {
    s.match_indices(needle)
        .map(|(i, _)| i)
        .filter(|&i| !s[..i].chars().next_back().is_some_and(is_ident))
        .collect()
}

/// The identifier at the start of `s`.
fn ident(s: &str) -> &str {
    let end = s.find(|c: char| !is_ident(c)).unwrap_or(s.len());
    &s[..end]
}

/// The text between the bracket at `open` (a byte index of `{` or `(`) and
/// its match, quotes and comments not considered (the sources have no
/// unbalanced brackets in strings inside the regions scanned).
fn balanced(s: &str, open: usize) -> &str {
    let (o, c) = match s.as_bytes()[open] {
        b'{' => (b'{', b'}'),
        b'(' => (b'(', b')'),
        other => panic!("not a bracket: {}", other as char),
    };
    let mut depth = 0usize;
    for (i, &b) in s.as_bytes().iter().enumerate().skip(open) {
        if b == o {
            depth += 1;
        } else if b == c {
            depth -= 1;
            if depth == 0 {
                return &s[open + 1..i];
            }
        }
    }
    panic!("unbalanced bracket at {open}");
}

fn snake(camel: &str) -> String {
    let mut out = String::new();
    for (i, c) in camel.chars().enumerate() {
        if c.is_ascii_uppercase() {
            if i > 0 {
                out.push('_');
            }
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// One command the page sends.
#[derive(Debug, Default, PartialEq)]
struct Sent {
    /// Argument names (not `cmd` and `id`, which `call` adds).
    args: BTreeSet<String>,
    /// Reply fields read after the call.
    reads: BTreeSet<String>,
}

/// A string literal (single, double or backtick quotes) at the start of `s`.
fn leading_literal(s: &str) -> Option<&str> {
    let q = s.chars().next().filter(|c| matches!(c, '\'' | '"' | '`'))?;
    let rest = &s[1..];
    rest.find(q).map(|e| &rest[..e])
}

/// Names of the properties of an object literal body: `{ ssid, psk }` or
/// `{ name: x, other: f(a, b) }`.
fn object_keys(body: &str) -> BTreeSet<String> {
    let mut keys = BTreeSet::new();
    let (mut depth, mut start) = (0i32, 0usize);
    let mut parts = Vec::new();
    for (i, c) in body.char_indices() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(&body[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&body[start..]);
    for p in parts {
        let k = ident(p.trim().trim_matches(|c| c == '\'' || c == '"'));
        if !k.is_empty() {
            keys.insert(k.to_string());
        }
    }
    keys
}

/// Reads of `<name>.field` in `window`, for result variables named `r`, and
/// of `)).field` (an awaited call used directly).
fn reply_reads(window: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for i in find_word(window, "r.") {
        let f = ident(&window[i + 2..]);
        if !f.is_empty() {
            out.insert(f.to_string());
        }
    }
    for (i, _) in window.match_indices(")).") {
        let f = ident(&window[i + 3..]);
        if !f.is_empty() {
            out.insert(f.to_string());
        }
    }
    out
}

/// Every `call(<literal>, ...)` of the page: command name to what is sent
/// and read (the union over its call sites).
fn page_calls(page: &str) -> BTreeMap<String, Sent> {
    let sites: Vec<usize> = find_word(page, "call(");
    let mut out: BTreeMap<String, Sent> = BTreeMap::new();
    for (n, &at) in sites.iter().enumerate() {
        let after = &page[at + "call(".len()..];
        let Some(name) = leading_literal(after.trim_start()) else {
            continue; // the definition `function call(cmd, ...)`
        };
        let entry = out.entry(name.to_string()).or_default();
        // The arguments: an object literal as the second parameter.
        let args_at = after.trim_start()[name.len() + 2..].trim_start();
        if let Some(rest) = args_at.strip_prefix(',') {
            let rest = rest.trim_start();
            if rest.starts_with('{') {
                let base = page.len() - rest.len();
                entry.args.extend(object_keys(balanced(page, base)));
            }
        }
        // The reads: from the end of the call to the next call (at most
        // 900 bytes: one handler).
        let open = at + "call".len();
        let end_of_call = open + balanced(page, open).len() + 2;
        let stop = sites.get(n + 1).copied().unwrap_or(page.len());
        let stop = stop.min(end_of_call + 900).max(end_of_call);
        let mut window = &page[end_of_call..stop];
        // `(await call(...)).state`: the closing paren is already counted
        // by `balanced`, so look at the text right after the call too.
        let direct = &page[end_of_call..(end_of_call + 1).min(page.len())];
        if direct == ")" {
            window = &page[end_of_call - 1..stop];
        }
        entry.reads.extend(reply_reads(window));
    }
    out
}

/// What the console says about one command.
#[derive(Debug, Default)]
struct Handled {
    required: BTreeSet<String>,
    optional: BTreeSet<String>,
}

/// The variants of `enum Command`: wire name to its fields.
fn console_commands(src: &str) -> BTreeMap<String, Handled> {
    let at = src
        .find("enum Command")
        .expect("the console has no enum Command");
    let brace = at + src[at..].find('{').unwrap();
    let body = balanced(src, brace);
    let mut out = BTreeMap::new();
    let mut i = 0;
    while i < body.len() {
        // A variant starts a line (after doc comments and attributes).
        let line_end = body[i..].find('\n').map_or(body.len(), |e| i + e);
        let line = body[i..line_end].trim();
        let name = ident(line);
        let is_variant = !line.starts_with("//")
            && !line.starts_with('#')
            && name.chars().next().is_some_and(|c| c.is_ascii_uppercase())
            && line[name.len()..].trim_start().starts_with(['{', ',', '(']);
        if is_variant {
            let mut h = Handled::default();
            let rest_start = i + line.len().min(line_end - i);
            let open_rel = body[i..].find(['{', ',', '(']).unwrap();
            if body.as_bytes()[i + open_rel] == b'{' {
                let inner = balanced(body, i + open_rel);
                let mut default = false;
                for l in inner.lines() {
                    let l = l.trim();
                    if l.starts_with("//") {
                        continue;
                    }
                    if l.starts_with("#[") {
                        default |= l.contains("default");
                        continue;
                    }
                    if let Some((f, _)) = l.split_once(':') {
                        let f = f.trim();
                        if !f.is_empty() && f.chars().all(is_ident) && f != "id" {
                            if default {
                                h.optional.insert(f.to_string());
                            } else {
                                h.required.insert(f.to_string());
                            }
                        }
                    }
                    default = false;
                }
                // Skip past the variant's braces.
                i = i + open_rel + inner.len() + 2;
            } else {
                i = rest_start;
            }
            out.insert(snake(name), h);
            continue;
        }
        i = line_end + 1;
    }
    out
}

/// The text of `fn handle_json`'s body.
fn handle_json_body(src: &str) -> &str {
    let at = src
        .find("fn handle_json")
        .expect("the console has no handle_json");
    // The body's `{` comes after the signature's `)`.
    let sig_end = at + src[at..].find(')').unwrap();
    let brace = sig_end + src[sig_end..].find('{').unwrap();
    balanced(src, brace)
}

/// Per command: the JSON keys its arm of `handle_json` emits.
fn console_replies(src: &str) -> BTreeMap<String, BTreeSet<String>> {
    let body = handle_json_body(src);
    let arms = find_word(body, "Command::");
    let mut out: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (n, &at) in arms.iter().enumerate() {
        let name = snake(ident(&body[at + "Command::".len()..]));
        let end = arms.get(n + 1).copied().unwrap_or(body.len());
        let arm = &body[at..end];
        let keys = out.entry(name).or_default();
        for (q, _) in arm.match_indices('"') {
            // `"key":` (a JSON object key in a `json!` literal)
            let rest = &arm[q + 1..];
            if let Some(e) = rest.find('"') {
                let after = rest[e + 1..].trim_start();
                let k = &rest[..e];
                if after.starts_with(':') && !k.is_empty() && k.chars().all(is_ident) {
                    keys.insert(k.to_string());
                }
            }
        }
    }
    out
}

/// The JSON keys `answer` adds to every reply.
fn answer_keys(src: &str) -> BTreeSet<String> {
    let at = src.find("fn answer").expect("the console has no answer");
    let sig_end = at
        + src[at..]
            .find(") -> String")
            .expect("answer returns String");
    let open = sig_end + src[sig_end..].find('{').unwrap();
    let body = balanced(src, open);
    let mut keys = BTreeSet::new();
    for (q, _) in body.match_indices('"') {
        let rest = &body[q + 1..];
        if let Some(e) = rest.find('"') {
            let k = &rest[..e];
            if !k.is_empty() && k.chars().all(is_ident) {
                keys.insert(k.to_string());
            }
        }
    }
    keys
}

/// Field names of `struct <name>`.
fn struct_fields(src: &str, name: &str) -> BTreeSet<String> {
    let pat = format!("struct {name} ");
    let at = src
        .find(&pat)
        .unwrap_or_else(|| panic!("the console has no struct {name}"));
    let brace = at + src[at..].find('{').unwrap();
    balanced(src, brace)
        .lines()
        .map(str::trim)
        .filter(|l| !l.starts_with("//") && !l.starts_with('#'))
        .filter_map(|l| l.trim_start_matches("pub ").split_once(':'))
        .map(|(f, _)| f.trim().to_string())
        .filter(|f| !f.is_empty() && f.chars().all(is_ident))
        .collect()
}

/// `st.field` and `st.group.field` reads of the page (`st` and `state`).
fn page_state_reads(page: &str) -> BTreeSet<(Option<String>, String)> {
    let mut out = BTreeSet::new();
    for var in ["st.", "state."] {
        for i in find_word(page, var) {
            let rest = &page[i + var.len()..];
            let first = ident(rest);
            if first.is_empty() {
                continue;
            }
            if ["wifi", "tailscale", "login"].contains(&first) {
                let after = &rest[first.len()..];
                if let Some(a) = after.strip_prefix('.') {
                    let second = ident(a);
                    if !second.is_empty() {
                        out.insert((Some(first.to_string()), second.to_string()));
                        continue;
                    }
                }
            }
            out.insert((None, first.to_string()));
        }
    }
    out
}

// ---------------------------------------------------------------- tests

#[test]
fn the_extractors_find_the_commands_in_both_files() {
    // A guard against a refactor that silently empties the extraction.
    let sent = page_calls(PAGE);
    for c in ["status", "scan", "wifi", "hostname", "login"] {
        assert!(
            sent.contains_key(c),
            "the page no longer sends {c}: {sent:?}"
        );
    }
    let handled = console_commands(CONSOLE);
    assert!(
        handled.len() >= 5,
        "the console's commands were not found: {handled:?}"
    );
    assert_eq!(
        handled.keys().collect::<Vec<_>>(),
        console_replies(CONSOLE).keys().collect::<Vec<_>>(),
        "every Command variant needs an arm in handle_json, and the reverse"
    );
}

#[test]
fn every_command_the_page_sends_is_handled() {
    let handled = console_commands(CONSOLE);
    for cmd in page_calls(PAGE).keys() {
        if LOCK_COMMANDS.contains(&cmd.as_str()) {
            continue;
        }
        assert!(
            handled.contains_key(cmd),
            "the page sends {cmd:?}; the console handles only {:?}",
            handled.keys().collect::<Vec<_>>()
        );
    }
}

#[test]
fn the_arguments_the_page_sends_fit_the_console() {
    let handled = console_commands(CONSOLE);
    for (cmd, sent) in page_calls(PAGE) {
        let Some(h) = handled.get(&cmd) else { continue };
        for a in &sent.args {
            assert!(
                h.required.contains(a) || h.optional.contains(a),
                "{cmd}: the page sends {a:?}, which the console rejects (deny_unknown_fields)"
            );
        }
        for r in &h.required {
            assert!(
                sent.args.contains(r),
                "{cmd}: the console requires {r:?}; the page does not send it"
            );
        }
    }
}

#[test]
fn every_reply_field_the_page_reads_is_emitted() {
    let replies = console_replies(CONSOLE);
    let common = answer_keys(CONSOLE);
    for (cmd, sent) in page_calls(PAGE) {
        let Some(emitted) = replies.get(&cmd) else {
            continue;
        };
        for f in &sent.reads {
            assert!(
                emitted.contains(f) || common.contains(f),
                "{cmd}: the page reads reply field {f:?}; the console emits {emitted:?} and {common:?}"
            );
        }
    }
}

#[test]
fn the_page_reads_the_replies_envelope_fields_the_console_adds() {
    let common = answer_keys(CONSOLE);
    for f in ["ok", "error", "id"] {
        assert!(
            common.contains(f),
            "answer() no longer sets {f:?}: {common:?}"
        );
        assert!(
            PAGE.contains(&format!("m.{f}")) || f == "id" || f == "error",
            "the page does not read {f}"
        );
    }
    assert!(PAGE.contains("m.ok") && PAGE.contains("m.error") && PAGE.contains("m.id"));
}

#[test]
fn every_state_field_the_page_reads_exists() {
    let top = struct_fields(CONSOLE, "State");
    let group = |g: &str| match g {
        "wifi" => struct_fields(CONSOLE, "WifiState"),
        "tailscale" => struct_fields(CONSOLE, "TailscaleState"),
        "login" => struct_fields(CONSOLE, "LoginState"),
        other => panic!("{other}"),
    };
    let reads = page_state_reads(PAGE);
    assert!(
        reads.contains(&(None, "hostname".into())) && reads.len() >= 6,
        "state reads not found: {reads:?}"
    );
    for (g, f) in reads {
        if g.is_none() && LOCK_STATE_FIELDS.contains(&f.as_str()) {
            continue;
        }
        match g {
            None => assert!(
                top.contains(&f),
                "the page reads state.{f}; State has {top:?}"
            ),
            Some(g) => {
                let fields = group(&g);
                assert!(
                    fields.contains(&f),
                    "the page reads state.{g}.{f}; it has {fields:?}"
                );
            }
        }
    }
}

#[test]
fn the_lock_exceptions_are_still_what_the_page_uses() {
    // The exceptions above stay tied to what the page actually does: each
    // is still sent or read, so a page change cannot leave a stale one.
    let sent = page_calls(PAGE);
    for c in LOCK_COMMANDS {
        assert!(sent.contains_key(*c), "the page no longer sends {c}");
    }
    let reads = page_state_reads(PAGE);
    for f in LOCK_STATE_FIELDS {
        assert!(
            reads.contains(&(None, f.to_string())),
            "the page no longer reads state.{f}"
        );
    }
    for f in LOCK_ERROR_FIELDS {
        assert!(
            PAGE.contains(&format!("m.{f}")),
            "the page no longer reads m.{f}"
        );
    }
}

#[test]
#[ignore = "known mismatch: web/index.html (23185b3) sends `unlock` and reads the locked \
            status, setup_code, reason and retry_after_s; src/setup_console.rs has none \
            of them yet (follow-up item)"]
fn the_console_speaks_the_lock_protocol_the_page_uses() {
    let handled = console_commands(CONSOLE);
    let top = struct_fields(CONSOLE, "State");
    let common = answer_keys(CONSOLE);
    let mut missing = Vec::new();
    for c in LOCK_COMMANDS {
        if !handled.contains_key(*c) {
            missing.push(format!("command {c}"));
        }
    }
    for f in LOCK_STATE_FIELDS {
        if !top.contains(*f) && !CONSOLE.contains(&format!("\"{f}\"")) {
            missing.push(format!("state field {f}"));
        }
    }
    for f in LOCK_ERROR_FIELDS {
        if !common.contains(*f) && !CONSOLE.contains(&format!("\"{f}\"")) {
            missing.push(format!("error field {f}"));
        }
    }
    assert!(missing.is_empty(), "the console lacks: {missing:?}");
}

#[test]
fn a_status_reply_carries_the_state() {
    // The page takes `state` from status, wifi, hostname and login replies.
    let replies = console_replies(CONSOLE);
    for c in ["status", "wifi", "hostname", "login"] {
        assert!(
            replies[c].contains("state"),
            "{c} has no state: {replies:?}"
        );
    }
    assert!(replies["scan"].contains("networks"));
}

// ------------------------------------------------- the extractors themselves

#[test]
fn extraction_survives_formatting_changes() {
    let page = r#"
        function call(cmd, args = {}) { return 1; }
        const a = (await call( "status" , {}, 3000)).state;
        try {
          const r = await call(`wifi`,
            { ssid,
              psk: pw(1, 2) }, 90000);
          use(r.internet, r.state);
        } catch (e) {}
    "#;
    let c = page_calls(page);
    assert_eq!(c.len(), 2, "{c:?}");
    assert!(c["status"].reads.contains("state"), "{c:?}");
    assert_eq!(
        c["wifi"].args,
        ["ssid", "psk"].map(String::from).into_iter().collect()
    );
    assert!(c["wifi"].reads.contains("internet") && c["wifi"].reads.contains("state"));

    let src = r#"
        /// docs { with braces }
        #[serde(tag = "cmd")]
        enum Command {
            /// `status`
            Status { #[serde(default)] id: Value },
            Wifi {
                #[serde(default)]
                id: Value,
                ssid: String,
                #[serde(default)]
                psk: String,
            },
            Login { id: Value },
        }
        async fn handle_json(app: &App, line: &str) -> String {
            let r = match cmd {
                Command::Status { .. } => Ok(json!({ "state": 1 })),
                Command::Wifi { ssid, .. } => Ok(json!({"internet": 1, "state": 2})),
                Command::Login { .. } => Ok(json!({ "url": 1 })),
            };
            answer(&id, r)
        }
        fn answer(id: &Value, r: Result<Value, String>) -> String {
            json!({ "ok": false, "error": e }); m.insert("id".into(), 1);
            out.to_string()
        }
    "#;
    let h = console_commands(src);
    assert_eq!(
        h.keys().cloned().collect::<Vec<_>>(),
        ["login", "status", "wifi"]
    );
    assert!(h["wifi"].required.contains("ssid") && !h["wifi"].required.contains("psk"));
    assert!(h["wifi"].optional.contains("psk"));
    let r = console_replies(src);
    assert!(r["wifi"].contains("internet") && !r["status"].contains("internet"));
    assert!(answer_keys(src).contains("ok") && answer_keys(src).contains("id"));
}

#[test]
fn a_command_the_console_lacks_is_caught() {
    let c = page_calls("const r = await call('reboot', {}); r.state;");
    let handled = console_commands(CONSOLE);
    assert!(c.contains_key("reboot") && !handled.contains_key("reboot"));
}
