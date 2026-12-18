# Mutation testing: `src/board.rs` + `src/tailscale.rs`

Track B item `mut-board-tailscale`. Measurement only: no code or test was changed.
Owner: none open — **unowned**.

## Run

```sh
cargo install --locked cargo-mutants --root "$TMPDIR/tools"   # cargo-mutants 27.1.0
cargo mutants --file src/board.rs --file src/tailscale.rs \
    --jobs 3 --output "$TMPDIR/mut"
```

- Tool: cargo-mutants 27.1.0, rustc 1.100.1, x86_64 Linux, 8 cores / 7 GB RAM.
  Tree copies and output were under `$TMPDIR` (`cargo-mutants-task-*.tmp` build dirs, one per job).
- Wall time: **43 min 44 s** for the run below. Unmutated baseline: 35 s build + 145 s test.
- Test scoping: the **full `cargo test`, no skips** — 320 tests (all `src/` unit tests plus the 9
  `tests/*.rs` integration files). No `--timeout` was given; cargo-mutants auto-set the test
  timeout to 729 s (5 × the 145 s baseline).
- Counts as recorded: **54 mutants — 27 caught, 23 missed, 0 timeout, 4 unviable**.
  See "Flake correction" below for the corrected tally: **24 caught, 26 missed**.

| file | mutants | caught | missed | unviable | timeout |
|---|---|---|---|---|---|
| `src/board.rs` | 13 | 10 | **0** | 3 | 0 |
| `src/tailscale.rs` | 41 | 17 | 23 | 1 | 0 |

`src/board.rs` is fully killed: the model matching (`from_model_bytes`/`from_model`),
`boot_dir_in` and `boot_file` are caught by the unit tests in `src/board.rs` and by
`boot_file_defaults_name_the_files` in `tests/pi_cli.rs` (which runs `tailvision --help` and
checks the `/boot/firmware/` prefix). The 3 unviable board mutants are each file's
`replace … -> Board with Default::default()` (`Board` has no `Default`, so they don't
compile); the one unviable tailscale mutant is `tailscale.rs:97:9: replace && with ||`
(let-chains only accept `&&`). Both are compiler-caught, not test work.

## Flake correction

The run above used `--jobs 3`, and one process-timing test
(`tests/lichee_init.rs::five_restarts_leave_one_loop_and_one_tailvision`, which counts live
`tailvision` processes after 5 service restarts) intermittently failed under that load.
It was the *only* test failing for three mutants that nothing else can reach, so all four
Login mutants in that range were re-run single-job on an idle machine:

```sh
cargo mutants -f src/tailscale.rs \
    -F "tailscale.rs:214:9|tailscale.rs:247:27" --jobs 1 --output "$TMPDIR/mut2"
# 11 mutants in 24 min 24 s: 9 missed, 2 caught
```

Result: `214:9 replace Login::start … with Ok(None)`, `Ok(Some(String::new()))`, `Ok(Some("xyzzy".into()))`
and `247:27 replace match guard st.success() with true` **all MISSED** when nothing else
contended for the box (only `57:17`/`58:17` stayed caught — by the real unit test
`malformed_json_is_unavailable`, and the four `status` field-deletion survivors were re-confirmed
too). So the corrected tally for the 54 mutants is **24 caught, 26 missed, 0 timeout, 4 unviable**,
and the 26-row survivors table below treats those three 214:9 mutants and the 247:27 `true`
mutant as survivors. (Planner note: `five_restarts_…` flakes under ≥3 concurrent full suites —
worth stabilizing before more mutation work on this tree.)

## Survivors (26)

Every survivor sits in `src/tailscale.rs` code that spawns the real `tailscale` CLI through
`PATH`. Nothing on a host reaches it today: the unit tests in `mod tests` call only the pure
parsers (`parse_status`, `auth_url_from_line`, `Login::view`/`reset`), `tests/http_surface.rs`
never authenticates to an endpoint that touches Tailscale, and `tests/lichee_s95.rs` stubs the
CLI only for the `deploy/lichee/S95tailscaled` shell script, not for Rust.

Classification key — **gap**: real test gap; host-testable with a `PATH`-stub of the
`tailscale` CLI, the pattern this repo already uses (`tests/lichee_s95.rs`,
`tests/pi_update_via_bridge.rs`). No survivor needs a board or a live `tailscaled`, so none is
"not host-testable". **equiv**: equivalent mutant.

| # | mutant | class | reason |
|---|---|---|---|
| 1 | `27:5` `status` → `Default::default()` | gap | No test calls `status()`; the default `Status` parses as "not running", same as every real failure, so nothing notices. |
| 2 | `35:17` delete field `backend_state` (spawn-error branch) | gap | With the CLI missing, `backend_state` becomes `""` instead of `"unavailable"`; both are `!is_running()`, and nothing asserts the string. |
| 3 | `36:17` delete field `error` (spawn-error branch) | gap | The spawn error text is dropped; no test asserts `error`. |
| 4 | `41:8` delete `!` in `if !out.status.success()` | gap | Success would be reported as `unavailable` (and vice versa); no test feeds `status()` a CLI run. |
| 5 | `43:13` delete field `backend_state` (non-zero exit branch) | gap | A failing `tailscale status --json` must say `"unavailable"`; nothing checks it. |
| 6 | `44:13` delete field `error` (non-zero exit branch) | gap | stderr (`"daemon not running"` etc.) is never asserted; it is shown on the setup page. |
| 7 | `91:5` `is_peer` → `true` | gap | Every 100.x peer would be treated as an authenticated tailnet peer (`web.rs classify`); no test reaches `is_peer`. |
| 8 | `91:5` `is_peer` → `false` | gap | Every tailnet peer would lose the gate; same untested entry point. |
| 9 | `97:24` `<` → `==` (cache age) | gap | `elapsed() == 60s` is never true: the 60 s cache would never hit and `whois` would re-run per request. Only visible by counting stub invocations. |
| 10 | `97:24` `<` → `>` (cache age) | gap | Fresh entries would never be served from cache (and entries older than 60 s would). Same counting test kills it. |
| 11 | `97:24` `<` → `<=` (cache age) | equiv | Differs only when `elapsed()` is exactly 60.000…s; no host test (no injectable clock) can observe it. |
| 12 | `106:18` guard `o.status.success()` → `true` | gap | A failed `tailscale whois` printing `{"Node":…}` would be trusted as a peer. |
| 13 | `106:18` guard `o.status.success()` → `false` | gap | A successful `whois` would deny every real peer. |
| 14 | `117:5` `up_with_key` → `Ok(())` | gap | A rejected auth key (`tailscale up` exit 1) would read as "joined the tailnet" (`web.rs tailscale_key`, `supervisor.rs`). |
| 15 | `130:8` delete `!` in `up_with_key` | gap | Success would become an error; the error branch would report an empty stderr. |
| 16 | `141:5` `set_hostname` → `Ok(())` | gap | A failed `tailscale set --hostname` is silently ok for `web.rs hostname` / `supervisor.rs`. |
| 17 | `146:8` delete `!` in `set_hostname` | gap | Inverts success: a working rename reports `tailscale set failed: `. |
| 18 | `165:5` `logout` → `Ok(())` | gap | A failed logout would reset the login state and tell the user "logged out". |
| 19 | `170:8` delete `!` in `logout` | gap | A successful logout would error out of `tailscale_logout` with an empty message. |
| 20 | `214:9` `Login::start` → `Ok(None)` | gap | The auth URL the user must open is never asserted anywhere; start would report "no URL needed". |
| 21 | `214:9` `Login::start` → `Ok(Some(String::new()))` | gap | Same: an empty URL string flows to the setup page. |
| 22 | `214:9` `Login::start` → `Ok(Some("xyzzy".into()))` | gap | Same: a bogus URL flows to the setup page. |
| 23 | `247:27` guard `st.success()` → `true` | gap | A failed `tailscale up` would leave `last_error` unset; the unit shows no reason. |
| 24 | `247:27` guard `st.success()` → `false` | gap | A successful `tailscale up` would set `last_error = Some("")`. |
| 25 | `255:37` `auth_url.is_some() \|\| !s.running` → `&&` | gap | `start()` would hold until `up` exits (10 s cap) instead of returning the URL as soon as it is printed. |
| 26 | `255:40` delete `!` (same guard) | gap | `start()` would return after the first 250 ms tick, before `up` prints the URL. |

Total: 26 survivors → **25 real test gaps, 1 equivalent, 0 not host-testable** (a `PATH`
stub exercises every one). All 26 are `src/tailscale.rs`; `src/board.rs` has none.

## Test sketches

All go in `src/tailscale.rs`'s `mod tests` (a bin crate — integration tests cannot import it).
One shared helper, which is also the only new machinery needed: write an executable
`tailscale` shell script into a per-test temp dir and prepend it to `PATH` (the
`tests/lichee_s95.rs` / `tests/pi_update_via_bridge.rs` stub pattern). `PATH` is process-global,
so guard the helper with a `static Mutex` (`#[tokio::test]`s share one process), and give
each test a distinct IP because `is_peer`'s cache is a process-global `OnceLock`.
Sketch name → mutants it kills:

- `status_reports_spawn_failure` → #2 #3 (and #1)
  Run `status()` with `PATH` set to an empty dir. Assert `backend_state == "unavailable"`,
  `error.is_some()`, `!is_running()`.

- `status_reports_failing_cli_stderr` → #5 #6
  Stub: `echo 'daemon not running' >&2; exit 1`.
  Assert `backend_state == "unavailable"` and `error.as_deref() == Some("daemon not running")`.

- `status_parses_running_json` → #1 #4
  Stub: `echo '{"BackendState":"Running","Self":{"DNSName":"a.tailnet.ts.net.","TailscaleIPs":["100.1.2.3"]}}'`
  (exit 0). Assert `is_running()`, `dns_name == Some("a.tailnet.ts.net")`, `error.is_none()`.
  The `!` mutant #4 would answer `unavailable` here.

- `is_peer_reads_whois_exit_and_node` → #7 #8 #12 #13
  Stub matrix: exit 0 + `{"Node":{}}` → `true`; exit 0 + `{}` → `false`; exit 1 → `false`
  (even with `{"Node":{}}` stdout — that column kills the guard-true mutant).

- `is_peer_caches_for_a_minute` → #9 #10
  Stub appends one line to `$COUNT` then prints `{"Node":{}}`. Two `is_peer(ip)` calls for
  the same IP must leave **1** line; a second IP brings it to 2. Both age mutants re-spawn and
  leave 2 lines on the first IP. (Age *expiry* would need an injectable clock; the surviving
  `<=` mutant is the 60.000 s boundary and stays equivalent.)

- `up_with_key_maps_exit_status` → #14 #15
  Stub exit 0 → `up_with_key(" tskey-abc ").await.is_ok()` and the recorded args contain
  `["--auth-key", "tskey-abc"]`; stub `echo denied >&2; exit 1` → `Err` text is
  `"tailscale up failed: denied"`.

- `set_hostname_maps_exit_status` → #16 #17
  Stub records args, exit 0 → `Ok`; stub exit 1 with stderr `nope` → `Err` contains
  `"tailscale set failed: nope"`; recorded args `["set", "--hostname", "tailvision-01"]`.

- `logout_maps_exit_status` → #18 #19
  Stub exit 0 → `logout().await.is_ok()`; stub `echo nope >&2; exit 1` → `Err` contains
  `"tailscale logout failed: nope"`.

- `login_start_returns_the_auth_url` → #20 #21 #22 #25 #26
  Stub for `up`: `sleep 0.6; echo '{"AuthURL":"https://login.tailscale.com/a/abc"}'; sleep 3`.
  `Arc::new(Login::default()).start().await.unwrap()` must be
  `Some("https://login.tailscale.com/a/abc")` within ~2 s. The `Ok(None)`/`""`/`xyzzy`
  mutants fail the value; deleting the `!` (#26) returns `Ok(None)` at the first 250 ms tick;
  `&&` (#25) holds until `up` exits and returns `Ok(None)`. Afterwards `view().auth_url`
  equals the same URL while `up` runs.

- `login_start_exit_sets_last_error` → #23 #24
  Stub `echo boom >&2; exit 1`: after `start()` returns, poll `view()` until `!running`;
  assert `last_error.as_deref() == Some("boom")` (kills guard-true) and with stub `exit 0`
  assert `last_error.is_none()` (kills guard-false, which stores `Some("")`).

Together these ~10 tests close all 25 real gaps. The pure parsers and `Login::view`/`reset`
already have real kills (`running`, `needs_login_with_auth_url`, `malformed_json_is_unavailable`,
`auth_url_from_up_json_lines`, `login_view_starts_idle_and_resets`), and the surviving
equivalent mutant (#11) needs no test.

## Notes for the planner

- `src/board.rs`: no action — every viable mutant is killed; consider it mutation-clean.
  Its only host-visible behavior left unproven by mutants is that the code paths exist;
  the detection strings are pinned by `models`/`licheerv_variants`/`unknown_and_empty`.
- `src/tailscale.rs` is **unowned** (no open plan claims it; it is consumed by
  `web.rs` (unowned), `supervisor.rs` (#536) and `main.rs`). Hand the 25 gaps to whoever
  lands the tailscale work, or to the `web.rs` owner since `classify`/`tailscale_logout`
  are the attack surface the `is_peer`/`logout` mutants expose.
- `tests/lichee_init.rs::five_restarts_leave_one_loop_and_one_tailvision` is load-flaky
  (fails with `tailvisions()==0` under ≥3 parallel suites) and produced three false "caught"
  verdicts here; stabilize it or mutation runs will keep reporting lucky kills.
