# Coverage map of `src/setup.html` by the host tests

Owner: open plan **#537** (src/setup.html). Written on the host, no device.
`cargo llvm-cov` cannot see the page's HTML/JS, so this is a hand map.

## What covers the page today

| Test | How | What it pins |
|---|---|---|
| `tests/setup_page.rs` (4 tests) | `include_str!` + **string match only**; nothing is parsed or run | `psk`/`authkey` carry `type="password"` and `autocomplete="new-password"`; no `${...}` containing `auth_url`; no `href="${`; the text `protocol !== 'https:'`, `new URL(`, `createElement('a')`, `authLink(p.auth_url)`, `authLink(t.auth_url)` exist; the `act('/api/wifi/join'` line contains `.then(ok => { if (ok) $('#psk').value = ''; })` |
| `tests/http_surface.rs` `http_gate_and_mcp_tools` | real binary, HTTP over loopback | only the **refusal**: `GET /` and `GET /api/state` from loopback return 403 |
| `src/web.rs` unit tests | Rust | `camera_backend()` (the `st-camera` text) and the gate helpers; no test calls `index`, `api_state` or any `/api/*` action handler |

No JS engine exists on the host (`node`, `deno`, `bun`, `qjs` all absent), and
no test runs a line of the page's script. Nothing fetches `/` or `/api/state`
from a hotspot or tailnet peer (the harness is loopback, always "other"), so
the 200 path of the page and every `/api/*` POST is unexercised end to end.

Legend for "Test": **S** = string match in `setup_page.rs`; **G** = 403 gate in
`http_surface.rs`; **none** = nothing asserts on it.

## Endpoints the page calls (all exist)

All eleven routes are registered in `src/main.rs:989-999` (not in `web.rs`; the
router in `web.rs`'s test module only has `/`, `/shot.jpg`, `/debug.jpg`, `/mcp`).
The page's three image links also exist: `/screen.jpg`, `/debug.jpg`, `/shot.jpg`.

| Page call | Method / body sent | Handler (`src/web.rs`) | Request shape | Reply | Test |
|---|---|---|---|---|---|
| `refresh()` | GET `/api/state`, `cache:no-store` | `api_state` | none | `StateJson` (below) | **G** (403 only) |
| join submit | POST `/api/wifi/join` `{ssid, psk}` | `wifi` | `WifiForm`, both `#[serde(default)]`; ssid trimmed, empty -> 400 | `{ok,message}` | **S** (psk-clear line only) |
| forget button | POST `/api/wifi/forget` `{ssid}` | `forget` | `SsidForm`, `ssid` required (422 if missing) | `{ok,message}` | none |
| `#rescan` | POST `/api/wifi/rescan` `{}` | `rescan` | none read | `{ok,message}` | none |
| Go online | POST `/api/go-online` `{}` | `go_online` | none; 400 if no provisioning result | `{ok,message}` | none |
| Cancel | POST `/api/cancel` `{}` | `cancel` | none | `{ok,message}` | none |
| `#f-host` | POST `/api/hostname` `{hostname}` | `hostname` | `HostnameForm`, required, trimmed | `{ok,message}` | none |
| `#f-ts-login` | POST `/api/tailscale/login` `{}` | `tailscale_login` | none | `{ok,message}` | none |
| `#f-ts-key` | POST `/api/tailscale/key` `{authkey}` | `tailscale_key` | `AuthKeyForm`, required; empty -> 400; offline -> stored, 200 | `{ok,message}` | none |
| Log out | POST `/api/tailscale/logout` `{}` | `tailscale_logout` | none | `{ok,message}` | none |
| `#keygen` | POST `/api/key/generate` `{}` | `key_generate` | none | `{ok,message}` | none |

Shape facts nobody pins: (1) `act()` sends `content-type: application/json`;
axum's `Json` extractor returns 415/422 without it, and no test would notice if
the header were dropped. (2) `act()` reads `j.message` and `r.ok`, so the
handlers' `Reply{ok,message}` and the 400-on-failure convention (`fail()`) are
a contract with the page; renaming `message` silently degrades every toast to
"done"/"failed". (3) `/api/state` field names, optionality and types (below)
are read by `render()` with no schema check on either side.

### `/api/state` fields read by `render()` vs `StateJson`

| JS reads | Rust field | Notes |
|---|---|---|
| `hostname`, `key`, `gadget`, `net_error` | `hostname`, `key: Option`, `gadget: bool`, `net_error: Option` | `key` is the **secret** MCP key, sent to any hotspot/tailnet client |
| `wifi.hotspot/state/ssid/ip` | `WifiJson` | `ssid` is `None` while on the hotspot |
| `scan[].ssid/signal/open` | `ApJson` | |
| `saved[]` | `Vec<String>` | |
| `provisioning.ssid/ip/internet/tailscale_running/auth_url/note/error` | `ProvisioningJson` | |
| `tailscale.state/running/dns_name/ips/auth_url/login_running/login_error/error` | `TailscaleJson` | |
| `camera.backend` | `CameraJson` | |
| `urls.tailnet`, `urls.local` | `UrlsJson` | |
| (unused by the page) `client` | `client` | dead field on the page side |

Every JS read has a Rust field (checked by hand); no test keeps it that way.

## Table: every function, handler and behaviour of the page

| # | Item | What it does | Test | How |
|---|---|---|---|---|
| 1 | `$` | querySelector helper | none | |
| 2 | `el()` | builds nodes; strings become text nodes (no innerHTML) | none | the "never innerHTML" claim is only guarded by the absence of `${...auth_url}`; no test greps for `innerHTML` at all |
| 3 | `fill()` | replaceChildren, same text-node rule | none | |
| 4 | `button()` | button with onclick | none | |
| 5 | `newTab()` | anchor with `target=_blank` (no `rel`) | none | |
| 6 | `toast()` | message + error colour, 4 s timer | none | |
| 7 | `refresh()` | GET `/api/state`; `lost` counter; after 2 failures shows `#conn` banner | none | endpoint 403 only (G) |
| 8 | `setInterval(refresh, 3000)` / first `refresh()` | polling | none | |
| 9 | `act()` | POST JSON; toast from `j.message`; disables button; refreshes | none | psk-clear line only (S) |
| 10 | `authLink()` | https-only link, DOM-built, `rel=noopener` | S | text present: `new URL(`, `protocol !== 'https:'`, `createElement('a')`; behaviour on `javascript:`, `http:`, garbage never run |
| 11 | `setOptions()` | rebuilds `<select>` only when scan signature changes; keeps selection | none | |
| 12 | `render()` | whole UI from state | none | |
| 12a | - hostname/title/`#neterr` | text from state | none | |
| 12b | - `#prov` error branch | "Join failed." | none | |
| 12c | - `#prov` already-on-Tailscale branch | | none | |
| 12d | - `#prov` normal branch: internet yes/no, `auth_url` link, key, `note`, Go online, Cancel | | S (only that `authLink(p.auth_url)` appears) | |
| 12e | - status list `#st-*`, `#st-links` | | none | |
| 12f | - `#scan-note`, saved list + `forget` buttons | | none | |
| 12g | - `#hostname-in` sync (skips if focused) | | none | |
| 12h | - Tailscale block: logged-in text, **Log out** two-click arm, auth link, waiting, login error | | S (`authLink(t.auth_url)` text only) | |
| 12i | - Access-key block: `claude mcp add` commands with Bearer key / "No key yet" | | none | |
| 13 | `#f-wifi.onsubmit` | manual name wins over dropdown; empty -> toast; clear PSK on ok | S | only the `.then(ok => ...)` text; ssid choice and empty check unpinned |
| 14 | `#rescan.onclick` | POST rescan | none | |
| 15 | `#f-host.onsubmit` | POST hostname, trimmed | none | |
| 16 | `#f-ts-login.onsubmit` | POST login | none | |
| 17 | `#f-ts-key.onsubmit` | POST key, clear field on ok | none | (the PSK-clear test does not cover `authkey`) |
| 18 | `#keygen.onclick` | two-click confirm, 5 s disarm | none | |
| 19 | Go online / Cancel / forget / Log out handlers | all via `act()` | none | |
| 20 | HTML: `psk`, `authkey` password fields | `autocomplete=new-password` | S | solid |
| 21 | HTML: `#hostname-in pattern="[A-Za-z0-9-]+"` | client-side hint | none | server check is `netmgr::set_hostname` |
| 22 | `GET /` serves this file | `web::index` | none (G covers 403 only) | |

## Untested behaviours, ranked by risk

1. **Secret exposure / XSS surface in `render()` (high).** The only XSS guard is
   a text search for `auth_url`. `el()`/`fill()` text-node discipline for SSIDs,
   hostname, `net_error`, `note`, `error`, `login_error` is unpinned; one
   `innerHTML` or template-built href added later passes every test. The state
   also carries the MCP `key` to the page; nothing pins who may fetch it.
2. **`authLink()` behaviour (high).** Only its text is matched. `javascript:`,
   `data:`, `http:` and unparsable URLs are never fed to it.
3. **Request/response contract page <-> `web.rs` (high).** Content-type header,
   `{ssid,psk}` / `{hostname}` / `{authkey}` / `{ssid}` bodies, `{ok,message}`
   reply, and `/api/state` field names. A rename on either side breaks the
   page with all tests green.
4. **Join flow (medium).** manual name vs dropdown precedence, empty-name
   toast, PSK cleared only on `ok`, button re-enabled in `finally`.
5. **Destructive two-click guards (medium).** Log out and Generate-key must
   not fire on the first click and must disarm after 5 s; `keygen` invalidates
   the key immediately, Log out leaves the tailnet.
6. **Provisioning panel branches (medium).** error / already-on-Tailscale /
   normal with `p.auth_url`, `s.key`, `p.note` conditionals, and the Go
   online / Cancel wiring.
7. **Connection-lost banner (medium).** Appears on the 2nd consecutive
   failure, clears on success; it is the only feedback during the hotspot gap.
8. **`setOptions` stability (low-medium).** The dropdown must not reset every
   3 s refresh, and a non-listed current value is dropped.
9. **`/` and `/api/state` 200 path (medium).** No test reaches it (loopback is
   "other"); `StateJson` serialization is untested.
10. **Cosmetic text (low).** status strings, notes, `claude mcp add` command
    text (the commands are user-facing copy/paste: wrong URL or quoting would
    ship). The post-`key_generate` message says "the browser will ask for it
    now", which contradicts the page's own text that the browser never needs
    the key (copy bug, no test).

## Test sketches

There is no JS engine on the host. Options for #537, cheapest first: (a) extend
the string-match style; (b) a Rust dev-dependency JS engine (e.g. `boa_engine`)
plus a tiny DOM shim, in `tests/setup_page_js.rs` (needs `Cargo.toml`, so it
must be allowed by #537); (c) skip when `node` is absent. The sketches say
which level each needs.

1. **No innerHTML (string, now).** `assert!(!script.contains("innerHTML"))` and
   `!contains("insertAdjacentHTML")`, `!contains("document.write")`, over the
   `<script>` body. Cheap, closes most of #1.
2. **`authLink` (JS).** Extract the function, call with
   `"javascript:alert(1)"`, `"http://x"`, `"nonsense"`, `"https://a/b?c=<x>"`;
   expect a muted `span` for the first three and an `a` with `href` equal to
   the parsed URL, `rel=noopener`, text = href, for the last.
3. **Contract (Rust, no JS).** Parse the page for `act('/api/...'` strings and
   `fetch('/api/state'`, extract the paths, and assert each is a route in
   `src/main.rs` (grep `.route("`) with the right method (POST vs GET). Also
   assert `'content-type': 'application/json'` is in `act`, and that each
   `state` field name read in `render()` (`s\.(\w+)`, `p\.`, `t\.`, `w\.`) is a
   field of the matching `StateJson` struct in `web.rs` (regex over source).
4. **State JSON shape (Rust).** Build `StateJson` via `api_state` with
   `test_app` (needs a hotspot peer, e.g. call it directly with a
   `ConnectInfo(10.42.0.5:1)`), serialize, and assert the key set equals the
   set of keys the page reads. Also assert 200 for `GET /` from a 10.42.0.x
   peer through the router (extend the `web.rs` test router with `/api/*`).
5. **Action handlers (Rust).** `wifi` with `{"ssid":"  "}` -> 400
   `ok:false`; `go_online` with no provisioning -> 400; `tailscale_key` with
   `" "` -> 400; `forget` with `{}` -> 422; `key_generate` -> 200, key stored
   and changes on a second call; all return `{"ok":..,"message":..}`.
6. **Join form (JS).** With a DOM shim and a recording `fetch`: manual name
   `" Home "` + dropdown `"Other"` posts `ssid:"Home"`; both empty posts
   nothing and toasts an error; fetch ok clears `#psk`, fetch 400 keeps it;
   same for `authkey`.
7. **Two-click guards (JS, fake timers).** First click on `#keygen` / Log out
   posts nothing and changes the label; second click posts; after 5000 ms with
   no second click the label is restored and the next click only arms.
8. **Provisioning branches (JS).** Render with `provisioning` = error / already
   on Tailscale / normal; assert box class, presence of Go online/Cancel, the
   key line only when `key` set, `auth_url` rendered through `authLink`.
9. **Lost banner (JS).** Two rejected fetches show `#conn`; the next success
   hides it; one failure alone does not show it.
10. **`setOptions` (JS).** Same scan twice keeps the same option nodes;
    changed signal rebuilds; selected value preserved when still present.
11. **Hostile strings (JS).** Render with SSID `<img src=x onerror=alert(1)>`,
    hostname, `note`, `net_error`: no element other than expected appears
    (`querySelectorAll('img').length == 0`) and the text equals the input.

## Handoff to #537

- The page is currently guarded only by `tests/setup_page.rs` string matches
  and a 403 gate test; every function in the table above is "none" except
  `authLink` text, the PSK-clear line and the password-field attributes.
- Do first, no new dependency: sketches 1 and 3 (innerHTML ban, route and
  state-field contract) in `tests/setup_page.rs`, and 5 in `src/web.rs` tests
  once #536/#528 settle `supervisor`/`netmgr` signatures.
- Needs a decision: a JS engine for sketches 2, 6-11. Not available on the
  host; `Cargo.toml` is outside this plan's remit.
- If #537 renames any `/api/*` path, JSON field or the `{ok,message}` reply,
  update `src/main.rs` routes and `src/web.rs` structs together; today nothing
  would fail.
- Copy bug: `key_generate` replies "the browser will ask for it now" although
  the page never asks for the key.
- Out of scope here and left unchanged: all code. Facts above were read from
  `src/setup.html`, `src/web.rs`, `src/main.rs`, `tests/setup_page.rs`,
  `tests/http_surface.rs`.
