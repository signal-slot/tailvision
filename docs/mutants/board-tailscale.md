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
  Stub: `echo '{"BackendState":"Running","Self":{"DNSName":"a.tailnet.example.invalid.","TailscaleIPs":["100.1.2.3"]}}'`
  (exit 0). Assert `is_running()`, `dns_name == Some("a.tailnet.example.invalid")`, `error.is_none()`.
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

## tailscale.rs re-measured at 41bfa94 (plan #600)

Host only; nothing ran on a board. The survivors above are from b1dd22d; lines
have moved, so they are matched by function here.

```sh
# cargo-mutants 27.1.0, installed with
#   cargo install --locked cargo-mutants@27.1.0 --root "$CONNECTED_DEPS_DIR/cm"
cargo mutants --file src/tailscale.rs -j3 --timeout 120 \
    --output "$TMPDIR/mut-before" -- --bin tailvision tailscale::
```

- Each job builds in its own cargo-mutants tree copy (no shared `CARGO_TARGET_DIR`); tests
  are scoped to `tailscale::` in the bin, so `tests/lichee_init.rs` never runs.
- Machine: x86_64 Linux, 8 cores, 7 GB RAM, rustc 1.100.1.
- Both runs were cut short by the task machine and finished with the same command plus
  `--re 'tailscale.rs:3[0-9][0-9]:'` for the mutants not yet tested (the `Login` ones): the
  before run again at `-j3`, the after run at `-j1`, because `-j3` kept being killed on this
  7 GB box. The tallies are the union. Mutants tested in both parts got the same verdict.
- At `-j3` this box can run out of memory while rustc links the test binary; cargo-mutants
  then reports the mutant "unviable" (its log shows `SIGKILL`). That happened once, in the
  after run (`read_line_capped` `+ -> -`); re-run with `-j1` it is caught, and the after
  row counts it as caught.

| run | mutants | caught | timeout | missed | unviable |
|---|---|---|---|---|---|
| before (41bfa94) | 70 | 43 | 2 | **22** | 3 |
| after (this change) | 71 | 67 | 0 | **1** | 3 |

The two timeouts of the before run are `read_line_capped` `108:27` `+ -> *` and `+ -> -`:
the mutated reader never consumes the newline, so the `capped_reader_*` tests loop,
collecting empty lines, until the 120 s limit or until the test process runs out of memory
(then the mutant reads "caught", as in the after run). They count as detected. The after run has one mutant more,
`cli -> Command with Default::default()`, unviable (`Command` has no `Default`). The other
two unviable mutants are the let-chain `&& -> ||` in `is_peer` and
`cli_error -> Default::default()`, which the compiler rejects.

### What changed

- **Test seam, no behaviour change in the binary.** Every CLI call now goes through
  `fn cli() -> Command`. Outside `cfg(test)` it is `Command::new("tailscale")`, the same
  program found on `PATH` as before. Under `cfg(test)` it runs the current test thread's stub
  (`tests::Stub`). A test that sets no stub gets `/nonexistent/tailvision-test/tailscale`, so
  no test in the crate (including `tests/fuzz_regressions.rs`, which compiles `src/` again)
  runs a real `tailscale`. `Login::start_with` now takes a `Command` instead of a program name.
- **Harness.** `Stub::new(body)` writes an executable `/bin/sh` script into a fresh dir
  under `$TMPDIR`. The script records each call (`calls`) and the argv of the last call (`args`),
  then runs `body`. The stub lives in a `thread_local`. `#[tokio::test]` polls on its own test
  thread, so parallel tests never see each other's stub, and `PATH` is never touched. To avoid
  ETXTBSY while other test threads fork, the helper execs the script once (`__probe`) and
  retries until no forked child still holds the write descriptor. `is_peer`'s
  process-global cache is handled with addresses from the documentation ranges (RFC 5737)
  that no other test hands to `is_peer`.
- **No production fault found.** Every new test passes against the unmutated code; each
  fails against the mutants it targets (the after run), which is the failing-first evidence.

### Verdict per survivor (before run, 22)

| function | mutant (line at 41bfa94) | verdict | caught by |
|---|---|---|---|
| `status` | `27:5` -> `Default::default()` | caught | `status_parses_running_json` |
| `MAX_LINE` | `90:28` `64 * 1024` -> `64 + 1024` | caught | `a_long_up_line_up_to_the_cap_keeps_its_url` (a survivor that is not in the b1dd22d list: a 60 KB `up --json` line keeps its AuthURL) |
| `is_peer` | `156:5` -> `true` | caught | `is_peer_reads_whois_exit_and_node` |
| `is_peer` | `156:5` -> `false` | caught | `is_peer_reads_whois_exit_and_node`, `is_peer_caches_for_a_minute` |
| `is_peer` | `162:24` cache age `<` -> `==` | caught | `is_peer_caches_for_a_minute` (counts stub calls) |
| `is_peer` | `162:24` cache age `<` -> `>` | caught | `is_peer_caches_for_a_minute` |
| `is_peer` | `162:24` cache age `<` -> `<=` | **equivalent** | Differs only when `elapsed()` is exactly 60 s. With no injectable clock, no test can hit that instant. Still MISSED (after: `168:24`), the only survivor |
| `is_peer` | `171:18` guard `o.status.success()` -> `true` | caught | `is_peer_reads_whois_exit_and_node` (exit 1 printing a Node) |
| `is_peer` | `171:18` guard -> `false` | caught | `is_peer_reads_whois_exit_and_node` |
| `up_with_key` | `249:5` -> `Ok(())` | caught | `up_with_key_maps_exit_status` |
| `up_with_key` | `254:8` delete `!` | caught | `up_with_key_maps_exit_status` (also checks the recorded argv and that the key echoed by the CLI is `[redacted]`) |
| `set_hostname` | `262:5` -> `Ok(())` | caught | `set_hostname_maps_exit_status` |
| `set_hostname` | `267:8` delete `!` | caught | `set_hostname_maps_exit_status` |
| `logout` | `283:5` -> `Ok(())` | caught | `logout_maps_exit_status` |
| `logout` | `288:8` delete `!` | caught | `logout_maps_exit_status` |
| `Login::start` | `329:9` -> `Ok(None)` | caught | `login_start_returns_the_auth_url` |
| `Login::start` | `329:9` -> `Ok(Some(String::new()))` | caught | `login_start_returns_the_auth_url` |
| `Login::start` | `329:9` -> `Ok(Some("xyzzy".into()))` | caught | `login_start_returns_the_auth_url` |
| `Login::start_with` | `377:27` guard `st.success()` -> `true` | caught | `login_start_exit_sets_last_error` |
| `Login::start_with` | `377:27` guard -> `false` | caught | `login_start_clean_exit_has_no_error` |
| `Login::start_with` | `385:37` `\|\|` -> `&&` | caught | `login_start_returns_the_auth_url` (`&&` returns `None` after 10 s) |
| `Login::start_with` | `385:40` delete `!` | caught | `login_start_returns_the_auth_url` (returns `None` at the first 250 ms tick) |

### `Login::cancel`, re-tested at 23b116d (plan #600, item tailscale-cancel)

`Login::cancel` was added in 422c918, after 41bfa94, so the runs above do not have its
mutants. The plan's acceptance run at a later tip found both missed. Only these were
re-tested, not the whole file:

```sh
cargo mutants --file src/tailscale.rs --re 'Login::cancel' -j1 --timeout 120 \
    --output "$TMPDIR/out" -- --bin tailvision tailscale::
```

`--re 'Login::cancel'` also selects the six `status_from_output` / `parse_status` field
deletions (cargo-mutants 27.1.0 lists them under that filter as well). They are caught both
before and after, so the runs below test 8 mutants.

| run | mutants | caught | missed |
|---|---|---|---|
| before (23b116d) | 8 | 6 | **2** (`351:9` -> `()`, `355:16` delete `!`) |
| after (this change) | 8 | 8 | **0** |

| function | mutant (line at 23b116d) | verdict | caught by |
|---|---|---|---|
| `Login::cancel` | `351:9` -> `()` | caught | `login_cancel_waits_for_up_to_exit` |
| `Login::cancel` | `355:16` delete `!` in the wait loop | caught | `login_cancel_waits_for_up_to_exit` |

The test starts a login whose stub prints the AuthURL and then `exec sleep 60`, so the
killed process is the one that holds stdout. Right after `cancel().await` it checks that the
login is idle (`running == false`, no link, no error), with no sleep in between, and that a
`start` right after spawns a second `up` (`stub.calls() == 2`). Both mutants leave `running`
true when `cancel` returns. The test runs on the current-thread `#[tokio::test]` runtime, so
the login task cannot finish before the mutated `cancel` checks the state. It failed under
each mutant applied by hand and passed 20 runs out of 20. No production code changed.

The b1dd22d `status_from_output` field-deletion survivors (#2-#6 above) were already
caught at 41bfa94 by the pure `status_of_a_cli_that_cannot_be_run` /
`status_of_a_failing_cli_ignores_its_stdout` tests. `status_reports_spawn_failure` and
`status_reports_failing_cli_stderr` now also cover them through `status()` itself.

Timing: the login stub prints its link 1.5 s after it starts and then keeps running for 6 s.
The test allows 8 s (`start` gives up at 10 s). Neither the `&&` mutant nor the deleted-`!`
mutant can pass by luck, because each returns `None`. `cargo test --bin tailvision tailscale::`
passed 5 times in a row (52 tests, about 1.5 s each run).

## `Login::start_with` guard `cancelled` (plan #600, tailscale-start-guard)

`Login::cancel` (422c918, after the 41bfa94 runs above) added a `_ if cancelled => {}`
arm to the exit-status match in `start_with`: a `tailscale up` killed by a cancel is not a
failed login. The acceptance run of plan #600 found `replace match guard cancelled with
false` missed (435:22 at 0b8afbc). Host only; only the `start_with` mutants were run:

```sh
cargo-mutants mutants --file src/tailscale.rs --re 'start_with' -j1 --timeout 120 \
    --output "$TMPDIR/out" -- --bin tailvision tailscale::
```

| run (0b8afbc; re-run at 0e436e1, same lines and outcomes) | mutants | caught | missed | timeout | unviable |
|---|---|---|---|---|---|
| before | 17 | 14 | **1** (`435:22` guard `cancelled` -> `false`) | 0 | 2 |
| after (new test) | 17 | 15 | **0** | 0 | 2 |

(`--re 'start_with'` also selects the six `status_from_output` / `parse_status` field
deletions, all caught; the 2 unviable are `delete match arm Ok(_)` and `Err(e)`, which leave the
match non-exhaustive.)

- Verdict: **caught** by `login_start_cancelled_up_leaves_no_error`. The stub prints an
  AuthURL, writes `pending` to stderr and `exec`s `sleep 30`, so the SIGKILL from the cancel
  hits the process holding the pipes and the reader gets EOF at once. The test waits for the
  link from `start`, then for `cancel()` (which returns once `running` is false), and checks
  `running == false`, `last_error == None`, `auth_url == None`. No sleep is used for sync.
- Under the mutant (applied by hand) the test fails with `left: Some("pending")`, `right: None`.
- `cargo test --bin tailvision tailscale::` passed 20 times in a row (54 tests).
- The `cancelled` -> `true` mutant was already caught (`login_start_exit_sets_last_error`).
- No production fault found; no production code changed.

## Whole-file total at the integration tip (plan #600, tailscale-doc-sync)

Doc-only; nothing was re-run and nothing ran on a board. The last verified result for
`src/tailscale.rs` (cargo-mutants 27.1.0, whole file, `-j2 --timeout 120`, then three
single-mutant re-runs in item tailscale-is-peer-check) is 74 mutants: 70-71 caught, 0-1 missed (run B: 70/1, run A: 71/0),
0 timeout, 3 unviable. The one mutant that can be missed is `is_peer` cache age `<` -> `<=` (equivalent,
see the verdict table above). The per-mutant "after 0 missed" figures in the `Login::cancel`
and `start_with` sections are filtered runs, not whole-file totals: the whole-file verdict is
74 generated / 70-71 caught / 0-1 missed / 0 timeouts / 3 unviable. Two runs are recorded:
run A (verify-c3-tailscale) 71 caught, 0 missed; run B (tailscale-is-peer-check) 70 caught,
1 missed. The only mutant that differs is `is_peer` `<` to `<=`: equivalent, caught in one run
and missed in the other, so it is no real gap either way. Matches section 3.4 of `docs/mutation-3.md`.
