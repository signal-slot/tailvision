//! Guards the client-side hardening of the provisioning page (src/setup.html):
//! the Tailscale login link is https: only and built without innerHTML, the
//! secret fields ask for autocomplete="new-password", and the PSK is cleared
//! after a successful join.

const PAGE: &str = include_str!("../src/setup.html");

/// The opening `<input ...>` tag that carries `id="<id>"`.
fn input_tag(id: &str) -> &'static str {
    let at = PAGE
        .find(&format!("id=\"{id}\""))
        .unwrap_or_else(|| panic!("no element with id {id}"));
    let start = PAGE[..at].rfind('<').unwrap();
    let end = at + PAGE[at..].find('>').unwrap();
    &PAGE[start..=end]
}

#[test]
fn password_fields_ask_for_new_password() {
    for id in ["psk", "authkey"] {
        let tag = input_tag(id);
        assert!(tag.starts_with("<input"), "{id}: {tag}");
        assert!(tag.contains("type=\"password\""), "{id}: {tag}");
        assert!(
            tag.contains("autocomplete=\"new-password\""),
            "{id} must carry autocomplete=\"new-password\": {tag}"
        );
    }
}

#[test]
fn auth_url_is_not_interpolated_into_html() {
    // Every template literal interpolation `${...}` that mentions auth_url.
    for (i, _) in PAGE.match_indices("${") {
        let end = i + PAGE[i..].find('}').unwrap();
        let expr = &PAGE[i..=end];
        assert!(
            !expr.contains("auth_url"),
            "auth_url interpolated into a template: {expr}"
        );
    }
    assert!(
        !PAGE.contains("href=\"${"),
        "an href is built by interpolation"
    );
}

#[test]
fn login_link_is_https_only_and_dom_built() {
    assert!(
        PAGE.contains("protocol !== 'https:'") || PAGE.contains("protocol === 'https:'"),
        "no https: protocol check"
    );
    assert!(
        PAGE.contains("new URL("),
        "the login link is not parsed with new URL()"
    );
    assert!(
        PAGE.contains("createElement('a')"),
        "the anchor is not built with the DOM"
    );
    assert!(
        PAGE.contains("authLink(p.auth_url)"),
        "join-progress link not built by authLink"
    );
    assert!(
        PAGE.contains("authLink(t.auth_url)"),
        "#ts link not built by authLink"
    );
}

#[test]
fn psk_is_cleared_after_a_successful_join() {
    let at = PAGE.find("act('/api/wifi/join'").expect("no join call");
    let line = PAGE[at..].lines().next().unwrap();
    assert!(
        line.contains(".then(ok => { if (ok) $('#psk').value = ''; })"),
        "PSK not cleared after a successful join: {line}"
    );
}

#[test]
fn hotspot_without_key_gets_a_note_not_a_broken_step() {
    // /api/state sends `key` to tailnet peers only; `key_set` to everyone.
    assert!(
        PAGE.contains("$('#st-key').textContent = s.key_set ?"),
        "#st-key must follow key_set, not the (redacted) key"
    );
    assert!(
        PAGE.contains("else if (s.key_set) box.append(el('p', null, '2. ', keyElsewhere))"),
        "step 2 has no fallback when the key is withheld"
    );
    assert!(
        PAGE.contains("} else if (s.key_set) {\n    fill($('#key'), el('p', null, keyElsewhere));"),
        "#key has no fallback when the key is withheld"
    );
    assert!(
        PAGE.contains("const keyElsewhere = '"),
        "no keyElsewhere note"
    );
}

/// The setup API refuses POSTs without `Content-Type: application/json` or
/// `X-Tailvision: 1` (src/web.rs, CSRF); every call goes through `act`,
/// which sends both.
#[test]
fn posts_carry_the_json_type_and_the_custom_header() {
    let at = PAGE.find("async function act(").expect("no act()");
    let body = &PAGE[at..at + PAGE[at..].find("\n}\n").unwrap()];
    assert!(body.contains("method: 'POST'"), "{body}");
    assert!(
        body.contains("'content-type': 'application/json'"),
        "{body}"
    );
    assert!(body.contains("'x-tailvision': '1'"), "{body}");
    // no POST bypasses act()
    assert_eq!(PAGE.matches("method: 'POST'").count(), 1);
}

/// On the hotspot `/api/state` has no `key`, only `key_set`: the page must
/// not report "not set" there.
#[test]
fn key_status_comes_from_key_set() {
    assert!(PAGE.contains("s.key_set ? 'set' : 'not set'"));
}

/// Commit 1b93433 removed HTML-string injection and key-in-URL from the page;
/// keep them out. `?key=…` (with the ellipsis) is the one allowed form: it is
/// help text naming the parameter, not a URL the page builds.
#[test]
fn page_has_no_innerhtml_assignment_insertadjacenthtml_or_key_in_url() {
    assert!(
        !PAGE.contains("insertAdjacentHTML"),
        "setup.html must not use insertAdjacentHTML"
    );
    for (n, line) in PAGE.lines().enumerate() {
        let mut rest = line;
        while let Some(i) = rest.find("innerHTML") {
            let after = rest[i + "innerHTML".len()..].trim_start();
            assert!(
                !(after.starts_with('=') && !after.starts_with("==")),
                "line {}: innerHTML assignment: {line}",
                n + 1
            );
            rest = &rest[i + "innerHTML".len()..];
        }
        let mut rest = line;
        while let Some(i) = rest.find("?key=") {
            rest = &rest[i + "?key=".len()..];
            assert!(
                rest.starts_with('…'),
                "line {}: setup.html must not put the key in a URL: {line}",
                n + 1
            );
        }
    }
}

// ---------------------------------------------------------------- contract
//
// Sketch 3 of docs/test-coverage-setup-html.md: what the page calls and
// reads must exist on the server. No JS engine: the page and the Rust
// sources are scanned as text. src/main.rs is only read.

const MAIN_RS: &str = include_str!("../src/main.rs");
const WEB_RS: &str = include_str!("../src/web.rs");

/// `(path, method)` of every `.route("<path>", <method>(...))` in `src`.
fn routes_in(src: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (i, _) in src.match_indices(".route(\"") {
        let rest = &src[i + ".route(\"".len()..];
        let path = &rest[..rest.find('"').unwrap()];
        let after =
            rest[path.len() + 1..].trim_start_matches(|c: char| c == ',' || c.is_whitespace());
        let method = &after[..after.find('(').unwrap()];
        out.push((path.to_string(), method.to_string()));
    }
    out
}

/// Every `<prefix>'/api/...'` string argument in the page.
fn api_paths(page: &str, prefix: &str) -> Vec<String> {
    let needle = format!("{prefix}'/api/");
    page.match_indices(&needle)
        .map(|(i, _)| {
            let rest = &page[i + prefix.len() + 1..];
            rest[..rest.find('\'').unwrap()].to_string()
        })
        .collect()
}

fn has_route(routes: &[(String, String)], path: &str, method: &str) -> bool {
    routes.iter().any(|(p, m)| p == path && m == method)
}

/// Contract check on explicit sources, so the tests below can also be run
/// against a damaged copy.
fn route_problems(page: &str, main: &str) -> Vec<String> {
    let routes = routes_in(main);
    let mut bad = Vec::new();
    let acts = api_paths(page, "act(");
    if acts.is_empty() {
        bad.push("the page has no act('/api/...') call".to_string());
    }
    for p in acts {
        if !has_route(&routes, &p, "post") {
            bad.push(format!("act({p}) has no POST route in main.rs"));
        }
    }
    let fetches = api_paths(page, "fetch(");
    if !fetches.iter().any(|p| p == "/api/state") {
        bad.push("the page never fetches /api/state".to_string());
    }
    for p in fetches {
        if !has_route(&routes, &p, "get") {
            bad.push(format!("fetch({p}) has no GET route in main.rs"));
        }
    }
    bad
}

#[test]
fn every_api_call_of_the_page_has_a_route_with_the_right_method() {
    let bad = route_problems(PAGE, MAIN_RS);
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn contract_check_notices_a_renamed_path() {
    let page = PAGE.replace("act('/api/cancel'", "act('/api/cancel2'");
    assert!(!route_problems(&page, MAIN_RS).is_empty());
    let page = PAGE.replace("fetch('/api/state'", "fetch('/api/states'");
    assert!(!route_problems(&page, MAIN_RS).is_empty());
    // Right path, wrong method.
    let main = MAIN_RS.replace(
        ".route(\"/api/cancel\", post(",
        ".route(\"/api/cancel\", get(",
    );
    assert!(!route_problems(PAGE, &main).is_empty());
}

#[test]
fn act_sends_json() {
    let at = PAGE.find("async function act(").expect("no act()");
    let body = &PAGE[at..];
    let body = &body[..body.find("\n}\n").unwrap()];
    assert!(body.contains("method: 'POST'"), "{body}");
    assert!(
        body.contains("'content-type': 'application/json'"),
        "act() must send content-type: application/json: {body}"
    );
}

/// The field names of `struct <name>` in web.rs (a `#[serde(rename = "x")]`
/// on the line before a field wins over the field's own name).
fn struct_fields(web: &str, name: &str) -> Vec<String> {
    let head = format!("struct {name} {{");
    let at = web
        .find(&head)
        .unwrap_or_else(|| panic!("no {head} in web.rs"));
    let body = &web[at + head.len()..];
    let body = &body[..body.find("\n}").unwrap()];
    let mut fields = Vec::new();
    let mut rename: Option<String> = None;
    for line in body.lines().map(str::trim) {
        if let Some(r) = line.strip_prefix("#[serde(rename = \"") {
            rename = Some(r[..r.find('"').unwrap()].to_string());
        } else if line.starts_with('#') || line.starts_with("//") || line.is_empty() {
            continue;
        } else if let Some((f, _)) = line.split_once(':') {
            let f = f.trim().trim_start_matches("pub ").trim();
            fields.push(rename.take().unwrap_or_else(|| f.to_string()));
        }
    }
    fields
}

/// `x` in every `<var>.x` of `text`, with `<var>` a whole identifier.
/// Returns the optional second step too (`s.urls.local`).
fn reads(text: &str, var: &str) -> Vec<(String, Option<String>)> {
    let ident = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '$';
    let pat = format!("{var}.");
    let mut out = Vec::new();
    for (i, _) in text.match_indices(&pat) {
        if text[..i].chars().next_back().is_some_and(ident) {
            continue;
        }
        let rest = &text[i + pat.len()..];
        let field: String = rest.chars().take_while(|&c| ident(c)).collect();
        if field.is_empty() {
            continue;
        }
        let after = &rest[field.len()..];
        let sub = after
            .strip_prefix('.')
            .map(|r| r.chars().take_while(|&c| ident(c)).collect::<String>());
        out.push((field, sub.filter(|s| !s.is_empty())));
    }
    out
}

/// What `render()` reads that `StateJson` does not carry.
fn field_problems(page: &str, web: &str) -> Vec<String> {
    let start = page.find("function render() {").expect("no render()");
    let end = start + page[start..].find("\n}\n").unwrap();
    let render = &page[start..end];
    let top = struct_fields(web, "StateJson");
    // (variable in render(), struct that variable is)
    let vars = [
        ("s", "StateJson"),
        ("p", "ProvisioningJson"),
        ("t", "TailscaleJson"),
        ("w", "WifiJson"),
    ];
    let mut bad = Vec::new();
    let mut seen = 0;
    for (var, st) in vars {
        let fields = struct_fields(web, st);
        for (f, sub) in reads(render, var) {
            seen += 1;
            if !fields.contains(&f) {
                bad.push(format!("{var}.{f}: not a field of {st}"));
                continue;
            }
            // One nested level: s.camera.backend, s.urls.local.
            if var == "s" {
                let nested = match f.as_str() {
                    "camera" => Some("CameraJson"),
                    "urls" => Some("UrlsJson"),
                    _ => None,
                };
                if let (Some(n), Some(sub)) = (nested, sub)
                    && !struct_fields(web, n).contains(&sub)
                {
                    bad.push(format!("s.{f}.{sub}: not a field of {n}"));
                }
            }
        }
    }
    // `p` is `s.provisioning` and `t`, `w` are `s.tailscale`, `s.wifi`.
    for f in ["provisioning", "tailscale", "wifi"] {
        if !top.contains(&f.to_string()) {
            bad.push(format!("StateJson has no {f}"));
        }
    }
    assert!(seen > 20, "render() scan found only {seen} reads");
    bad
}

#[test]
fn render_reads_only_fields_state_json_has() {
    let bad = field_problems(PAGE, WEB_RS);
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn field_check_notices_a_renamed_field() {
    for (from, to) in [
        ("s.net_error", "s.net_err"),
        ("p.tailscale_running", "p.ts_running"),
        ("t.login_error", "t.login_err"),
        ("w.hotspot", "w.hot_spot"),
        ("s.urls.tailnet", "s.urls.tailnet_url"),
        ("s.camera.backend", "s.camera.kind"),
        ("s.setup_code", "s.setupcode"),
    ] {
        assert!(PAGE.contains(from), "{from} not in the page any more");
        let page = PAGE.replace(from, to);
        assert!(
            !field_problems(&page, WEB_RS).is_empty(),
            "{from} -> {to} not noticed"
        );
    }
    // And the other way round: a field dropped from the struct.
    let web = WEB_RS.replace("    net_error: Option<String>,", "");
    assert!(!field_problems(PAGE, &web).is_empty());
    let web = WEB_RS.replace("    setup_code: Option<String>,", "");
    assert!(!field_problems(PAGE, &web).is_empty());
}

// ---------------------------------------------------------------- setup code
//
// Plan #625: /api/state carries `setup_code` for tailnet peers only (src/web.rs
// `redact_for`); the page shows it there with a "new code" button, and says
// that "Tailscale, log out" removes it.

#[test]
fn setup_code_route_and_field_are_in_the_contract() {
    assert!(PAGE.contains("act('/api/setup-code/generate'"));
    assert!(
        MAIN_RS.contains(".route(\"/api/setup-code/generate\", post(web::setup_code_generate))")
    );
    assert!(struct_fields(WEB_RS, "StateJson").contains(&"setup_code".to_string()));
    let page = PAGE.replace(
        "act('/api/setup-code/generate'",
        "act('/api/setup-code/new'",
    );
    assert!(!route_problems(&page, MAIN_RS).is_empty());
    let main = MAIN_RS.replace(
        ".route(\"/api/setup-code/generate\", post(",
        ".route(\"/api/setup-code/generate\", get(",
    );
    assert!(!route_problems(PAGE, &main).is_empty());
}

#[test]
fn setup_code_is_shown_as_text_with_what_it_unlocks() {
    assert!(
        PAGE.contains("el('code', null, s.setup_code)"),
        "the code must become a text node"
    );
    for (i, _) in PAGE.match_indices("${") {
        let expr = &PAGE[i..=i + PAGE[i..].find('}').unwrap()];
        assert!(!expr.contains("setup_code"), "interpolated: {expr}");
    }
    assert!(PAGE.contains("unlocks the USB setup console"));
    // Off the tailnet the page says where to find it instead.
    assert!(PAGE.contains(
        "else if (s.client !== 'tailnet') fill($('#setupcode'), el('p', null, codeElsewhere)"
    ));
    assert!(PAGE.contains("over the tailnet"));
}

#[test]
fn logout_says_it_removes_the_setup_code() {
    let at = PAGE
        .find("lo = button('Log out')")
        .expect("no log out button");
    let block = &PAGE[at..at + PAGE[at..].find("\n  }\n").unwrap()];
    assert!(block.contains("USB setup code"), "{block}");
}
