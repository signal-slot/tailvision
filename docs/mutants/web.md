# Mutation testing: `src/web.rs` (HTTP handlers and access gate)

Track B of plan #545, item mut-web. Measurement only: no code, test or other doc was changed.

## Scope

Every function in `src/web.rs` outside `#[cfg(test)]` was mutated (cargo-mutants skips the test module itself). Nothing was filtered out: 78 mutants. That is the access gate (`require_key`, `classify`, `on_hotspot*`, `in_tailnet_range`, `is_link_local`, `query_param`), the setup page (`index`, `api_state`, `camera_backend`), the `/api/*` actions (`wifi`, `go_online`, `cancel`, `forget`, `rescan`, `hostname`, `tailscale_*`, `key_generate`, `save_key`), and the captive-portal `fallback`/`portal_url`/`kernel_hostname`.

**The MCP tool handlers (`#[tool]` methods, `/mcp` service, `shot_jpg`, `screen_jpg`, `debug_jpg`) are not in `src/web.rs`; they live in `src/main.rs`.** They are out of scope for this item (file-scoped to web.rs). `/mcp` is only reached here through `require_key`, which is covered.

Run against the full `cargo test` (unit tests, `tests/http_surface.rs`, `tests/setup_page.rs`, all other integration tests), not `--lib`.

## Commands, tool, timing

```
cargo install --locked cargo-mutants --root "$TMPDIR/tools"      # cargo-mutants 27.1.0
export PATH="$TMPDIR/tools/bin:$PATH"
cargo mutants -f src/web.rs --jobs 3 --build-timeout 1800 --timeout 900 -o "$TMPDIR/out"
```

- Tool: cargo-mutants 27.1.0; rustc/cargo 1.100.1; x86_64 Linux host, 8 cores.
- Baseline (unmutated): 115 s build + 146 s test.
- Wall time: 4012 s (67 min), 3 jobs. No sharding needed; the whole file ran in one pass (all 78 mutants, no `--shard`).
- Two earlier attempts were discarded: a first one with `--copy-target=false` and the default build timeout (cold concurrent builds exceeded the auto build timeout and reported spurious TIMEOUTs), and a first full run killed by the tool's background time limit. Only the final run is reported.

## Counts

| total | caught | missed | timeout | unviable |
|---|---|---|---|---|
| 78 | 38 | 16 | 0 | 24 |

Unviable (do not compile, nothing to classify): `Default::default()` replacements of `classify`, `done`, `fail`, `fallback`, and every `ActionResult` handler (`wifi`, `go_online`, `cancel`, `forget`, `rescan`, `hostname`, `tailscale_key/logout/login`, `key_generate`); the `Html::new/from_iter` and `Json::new/from_iter/from` replacements of `index`/`api_state`; and `&& -> ||` at `hostname` line 412 (let-chain type error).

Caught includes all of `require_key`, `on_hotspot`, `in_tailnet_range`, `is_link_local`, `query_param`, `portal_url`, `camera_backend`, `hostname`'s `&&`. Note: the viable handler-body mutants of the `/api/*` actions that only return `Default` are unviable, so those handlers' bodies are effectively unmeasured by this tool.

## Survivors (16 MISSED, 0 TIMEOUT)

Owner column: `src/setup.html` is owned by open plan #537; the netmgr side of the setup actions by #528; otherwise web.rs is unowned.

| # | Line | Mutant | Class | Reason | Owner |
|---|---|---|---|---|---|
| 1 | 99 | `on_hotspot_link_local -> bool with false` | real gap | no test makes a link-local IPv6 hotspot peer succeed | unowned |
| 2 | 102:8 | delete `!` in `on_hotspot_link_local` | real gap | no test passes a link-local address with a scope | unowned |
| 3 | 102:32 | `\|\|` -> `&&` in `on_hotspot_link_local` | real gap | no test for non-link-local-with-scope / link-local-with-scope-0 | unowned |
| 4 | 102:49 | `==` -> `!=` (`scope_id() == 0`) | real gap | same | unowned |
| 5 | 108:13 | `==` -> `!=` (`ifindex == Some(scope)`) | real gap | no test with matching vs mismatching ifindex | unowned |
| 6 | 108:36 | `&&` -> `\|\|` (ifindex match and hotspot up) | real gap | no test with ifindex match but hotspot down | unowned |
| 7 | 131:23 | `\|\|` -> `&&` in `classify` | real gap | no test classifies a 10.42.0.x peer as `Hotspot` through `classify` | unowned |
| 8 | 134:29 | `&&` -> `\|\|` in `classify` | real gap | no test of a tailnet-range address that `tailscale whois` does not know (must be `Other`) | unowned |
| 9 | 151 | `index -> Html::from("")` | real gap | nothing reads `GET /` content on an allowed path; the integration server only sees 127.0.0.1 -> 403. `tests/setup_page.rs` greps the file, not the handler | #537 (page) / web.rs unowned (handler) |
| 10 | 151 | `index -> Html::from("xyzzy")` | real gap | same | #537 / unowned |
| 11 | 430 | delete `!` in `tailscale_key` | real gap | `/api/tailscale/key` never called in any test | #528 (online check) / unowned (handler) |
| 12 | 461 | `save_key -> Ok(())` | real gap | `/api/key/generate` never called; nothing checks the key is stored | unowned |
| 13 | 462 | delete field `mcp_key` in `save_key` | real gap | same | unowned |
| 14 | 518 | `kernel_hostname -> None` | real gap | `fallback` for a hotspot peer is never called | unowned (hostname side: #528) |
| 15 | 518 | `kernel_hostname -> Some(String::new())` | real gap | same | unowned |
| 16 | 518 | `kernel_hostname -> Some("xyzzy".into())` | real gap | same | unowned |

Equivalent mutants: **none**. All 16 survivors are real gaps; they come from five untested paths: (a) the IPv6 link-local hotspot check, (b) `classify` as a whole for hotspot/tailnet peers, (c) `GET /` content, (d) `/api/tailscale/key` and `/api/key/generate`, (e) `fallback` for a hotspot peer. Root cause common to (a)-(c), (e): the integration server (`tests/http_surface.rs` `serve`, `src/web.rs` tests) is reached from 127.0.0.1, which `classify` always calls `Other`, so hotspot/tailnet branches can only be driven by calling the functions directly in a unit test inside `src/web.rs` (`test_app()` already builds an `App`).

## Failing-test sketches

All are unit tests in `src/web.rs` `mod tests` using the existing `test_app(dir, backend)` helper, unless noted. (Tests cannot go in `tests/http_surface.rs` for the peer-dependent ones: that binary only sees loopback peers.)

**A. Link-local hotspot peer (#1-#6).** Test `classify_link_local_peer`. Build `app = test_app(..)` with `cli.wifi_iface = "lo"` (pass `--wifi-iface lo` to the clap args; `/sys/class/net/lo/ifindex` is `1`). Let `scope = 1`.
- `*app.net.hotspot_since.lock().await = Some(Instant::now())`; `classify(&app, "[fe80::1%1]:1234".parse())` (build via `SocketAddrV6::new(fe80::1, 1234, 0, 1)`) must be `Client::Hotspot` (kills #1, #2).
- Same address with scope id `0` -> `Client::Other` (kills #3, #4).
- `2001:db8::1` with scope `1` -> `Other` (kills #3).
- `fe80::1` with scope `2` (ifindex mismatch) -> `Other` (kills #5).
- `hotspot_since = None`, scope `1` -> `Other` (kills #6).

**B. `classify` (#7, #8).** In the same module:
- `classify(&app, "10.42.0.5:1".parse())` -> `Client::Hotspot` (kills #7; with `&&` the link-local half is false so it would be `Other`).
- `classify(&app, "100.64.1.2:1".parse())` -> `Client::Other` on a host without a `tailscale` binary/peer (kills #8: `||` would return `Tailnet` for any in-range address). Also `8.8.8.8` -> `Other`.

**C. `GET /` (#9, #10).** Unit test `index_serves_setup_page`: `let h = index().await; assert_eq!(h.0, include_str!("setup.html")); assert!(h.0.contains("<html"));`. Alternative in `tests/http_surface.rs`: not possible from loopback (403); would need the unit approach. Page content belongs to #537; the handler assertion is independent of it.

**D. `POST /api/tailscale/key` (#11).** Unit test `tailscale_key_stores_when_offline`: `let (st, Json(r)) = tailscale_key(State(app.clone()), Json(AuthKeyForm{authkey:" tskey-x ".into()})).await;` On a host with no `nmcli`, `any_online()` is an error -> offline: expect `st == 200`, `r.ok`, `r.message.contains("stored")`, and `*app.net.pending_auth_key.lock().await == Some("tskey-x".into())`. The mutant skips the store and tries `tailscale up`, which fails (500, no pending key). Also an `"  "` key -> 400-class `fail("auth key is empty")`. (Fields of `Reply`/`AuthKeyForm` are private to the module, fine inside `mod tests`.)

**E. `POST /api/key/generate` (#12, #13).** Unit test `key_generate_persists_and_applies`: with `state-dir` = scratch dir, `let (st, Json(r)) = key_generate(State(app.clone())).await; assert!(r.ok);` then `let k = app.config.read().await.mcp_key.clone(); assert!(k.is_some() && k.as_deref() != Some(KEY));` and `config::Store::new(dir).load().unwrap().mcp_key == k`. Kills `Ok(())` (nothing written, key unchanged) and the dropped field (`mcp_key` stays default/None -> mismatch with the old key). Also assert that a failing store (read-only dir) gives `ok == false`.

**F. Captive-portal `fallback` (#14-#16).** Unit test `fallback_for_hotspot_peer_redirects_to_hostname`: `let r = fallback(ConnectInfo("10.42.0.5:4000".parse().unwrap())).await.into_response(); assert_eq!(r.status(), 307);` `Location` must equal `portal_url(std::fs::read_to_string("/proc/sys/kernel/hostname").ok().as_deref())` and, for a hostname that is non-empty, start with `http://` and end with `.local/` and not equal `http://10.42.0.1/` (kills `None`, `""`, `"xyzzy"`). Also `fallback` for `192.168.1.5:1` -> `Location: /`. To avoid depending on the machine's hostname, make `kernel_hostname` read a path that the test can override (a refactor for the owner) or assert against the file's current content as above.

## Notes for the planner

- 24 of 78 mutants are unviable; the `ActionResult` handlers (`wifi`, `forget`, `rescan`, `go_online`, `cancel`, `tailscale_login/logout`) therefore have no surviving body-replacement mutants, but their real behaviour is still untested over HTTP (they call into `netmgr`/`tailscale`, which need a board). That is a coverage question for Track A, not a mutation result. Nothing in this run measures `api_state`'s field mapping (only its return value could be mutated, and those variants were unviable).
- Peer-dependent logic cannot be reached from `tests/http_surface.rs` (loopback only); fixing the gaps means unit tests in `src/web.rs`, or a test-only way to inject the peer address.

## Re-measured at 839907c (plan #600)

cargo-mutants 27.1.0, the whole file, tests scoped to the module, host only (nothing ran on a board):

```
cargo mutants --file src/web.rs -j3 --timeout 300 --output "$TMPDIR/mut-before" -- --bin tailvision web::
```

`src/web.rs` has grown since b1dd22d (Host check, CSRF header, CSP, probe cache, `redact_uri`): 201 mutants now, not 78. "Before" is the tip as it was; "after" is the same tree with the new tests, and no change to production code.

| | total | caught | missed | timeout | unviable |
|---|---|---|---|---|---|
| before (839907c) | 201 | 142 | 25 | 2 | 32 |
| after (new tests) | 201 | 165 | 2 | 2 | 32 |

Wall time: 36 min before, 52 min after (3 jobs, 8 cores; baseline 45 s build + 3 s test).

### The 16 survivors of b1dd22d, matched by function

| # | Mutant | Before, at the tip | After | Killed by (`web::tests::`) |
|---|---|---|---|---|
| 1 | `on_hotspot_link_local -> false` | missed | caught | `link_local_peer_is_the_hotspot_only_on_the_wifi_interface` |
| 2-4 | delete `!`, `\|\|` -> `&&`, `==` -> `!=` in the link-local / scope check | missed | caught | same |
| 5-6 | `==` -> `!=` (ifindex), `&&` -> `\|\|` (hotspot up) | missed | caught | same (`--wifi-iface lo`; the ifindex is read from /sys) |
| 7 | `classify`: `\|\|` -> `&&` | already caught | caught | (and `classify_covers_hotspot_tailnet_and_other`) |
| 8 | `classify`: `&&` -> `\|\|` | missed | caught | `classify_covers_hotspot_tailnet_and_other`: an address in the tailnet range that `tailscale whois` does not know is `Other` |
| 9-10 | `index -> Html::from("")`, `"xyzzy"` | missed | caught | `index_serves_the_setup_page` |
| 11 | `tailscale_key`: delete `!` | missed | caught | `tailscale_key_is_kept_while_offline_and_tried_at_once_while_online` |
| 12-13 | `save_key -> Ok(())`, dropped `mcp_key` | already caught | caught | (and `key_generate_stores_a_new_key_and_says_where_to_find_it`, `save_key_keeps_the_rest_of_the_config_and_reports_a_failed_save`) |
| 14-16 | `kernel_hostname -> None`, `Some("")`, `Some("xyzzy")` | missed | caught | `kernel_hostname_is_the_proc_file`, `fallback_sends_a_hotspot_peer_to_its_local_name_and_others_home` |

Note on #11: which branch of `tailscale_key` runs depends on whether the test host has a default route. The test checks both: offline the key is kept for the supervisor, online it goes to `tailscale up`, which under `cfg(test)` is a path that does not exist (`tailscale::cli`), so the call fails at once and never reaches a real tailscaled. The mutant swaps the two outcomes and fails on either kind of host. The measuring host was online.

### Survivors that are new since b1dd22d (12 at the tip)

| Mutant | After | Verdict / killed by |
|---|---|---|
| `gate`: `\|\|` -> `&&` (`/record.mp4` or `/recordings/`) | caught | `recording_paths_need_the_key_from_outside` |
| `is_own_ip`: `\|\|` -> `&&` (IPv6 unspecified or multicast) | caught | `unspecified_and_multicast_ipv6_are_not_own_addresses` |
| `host_allowed`: `==` -> `!=` (probed Tailscale / Wi-Fi addresses) | caught | `host_check_knows_the_probed_addresses_and_tailnet_names` |
| `host_allowed`: delete `!`, `&&` -> `\|\|`, `\|\|` -> `&&`, `==` -> `!=` (twice) in the tailnet-name line | caught | same |
| `routed`: `\|\|` -> `&&` | caught | `routed_names_the_router_paths` |
| `redact_uri`: match guard `pair.is_empty()` -> `false` | caught | `redact_uri_adds_nothing_for_an_empty_pair` |
| `redact_uri`: match guard `pair.is_empty()` -> `true` | **missed** | **equivalent.** `name` is `None` only for an empty pair: `serde_urlencoded` decodes lossily and never fails for `Vec<(String, String)>`, and a non-empty piece between two `&` always yields one pair. So the arm after the guard ("undecodable: keep nothing of it") is never reached, and making the guard always true changes nothing. |
| `ProbeCache::get`: `<` -> `<=` (`at.elapsed() < PROBE_TTL`) | **missed** | **equivalent in practice.** The two differ only when the elapsed time is exactly 3 s to the nanosecond; `Instant` cannot be set from a test and there is no clock seam. |

`host_check_knows_the_probed_addresses_and_tailnet_names` puts its own probes into the process-wide `PROBES` cache, which every test of the binary shares. It accepts its answers only if the cache still holds those very probes afterwards, retries otherwise, and empties the cache before returning; the probes are the real ones plus addresses and a name from the documentation ranges.

After the full run only a host name inside that test was changed (a string literal); the 10 `host_allowed` mutants were run again on the final tree with `-F host_allowed`: 10 caught.

### Timeouts (2, before and after)

`inline_scripts`: `+` -> `-` and `+` -> `*` in `open + "<script".len()`. Both make the scan loop forever, so the tests hang until the 300 s limit: detected, not survivors.

### Result

No undocumented survivor: 2 missed, both equivalent; none is device-only. 32 unviable, as before.

### Related changes of the same item

- The `key_generate` copy bug (the reply said the browser would ask for the key) was already fixed at the tip by 5277088: the reply is `KEY_SET_MSG`, guarded by `key_toast_does_not_promise_a_prompt`. The new `key_generate_stores_a_new_key_and_says_where_to_find_it` also checks the reply the handler really sends. Both fail when the old text is put back.
- Sketch 3 of `docs/test-coverage-setup-html.md` (routes and state fields the page uses) is in `tests/setup_page.rs`.
- No production code changed.
