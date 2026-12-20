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
