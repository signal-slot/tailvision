# Mutation testing: `src/board.rs` and `src/tailscale.rs`

Owner: none open (**unowned**). Measurement only; no code or test was changed.

## Run

```
cargo install --locked cargo-mutants --root "$TMPDIR/tools"      # cargo-mutants 27.1.0
cargo mutants --file src/board.rs --file src/tailscale.rs \
    --jobs 4 --timeout 240 --output "$TMPDIR/mout" -- -- --skip screen::
```

- Tool: cargo-mutants 27.1.0, x86_64 Linux, 8 cores, 4 parallel jobs.
- Wall time: **22 min** (1320 s), plus about 3 min for the unmutated baseline build and test.
- Test scoping: the mutants run the whole `cargo test` (unit tests and every `tests/*.rs`), **except** that `--skip screen::` leaves out the `screen::tests::*` unit tests.
  They take about 136 s of the roughly 3 min suite. `screen.rs` does not reference `board` or `tailscale`, so they cannot kill a mutant here.
  Without the skip, the first attempt (`--timeout 120`) failed in the baseline because the screen tests alone exceed that timeout.
- Counts: **54 mutants: 41 caught, 9 missed, 4 unviable, 0 timeout.**

| file | mutants | caught | missed | unviable |
|---|---|---|---|---|
| src/board.rs | 13 | 10 | 0 | 3 (`-> Board` replaced with `Default::default()`; `Board` has no `Default`) |
| src/tailscale.rs | 41 | 31 | 9 | 1 (`&&` -> `||` in the `is_peer` let-chain) |

`board.rs` is fully killed: every mutant of the model matching, `boot_dir_in` and `boot_file` is caught.
`current()` reads `/proc/device-tree/model` once and caches it in a `OnceLock`. Its only mutant is unviable, so it does not matter here.

## Survivors

Every survivor sits in code that spawns the real `tailscale` binary found on `PATH`.
No unit test can reach those functions, because they are hard-wired to `Command::new("tailscale")`.
A host test **can** reach them by prepending a temporary directory with a stub `tailscale` shell script to `PATH`. The repo's `tests/pi_*.rs` and `tests/lichee_*.rs` already stub commands this way.
So these survivors are classed "real gap (needs PATH stub)": no test exists, but one is cheap to write. None is a hardware limit.
None are equivalent mutants. None needs a live tailscaled.

| # | mutant (line:col) | class | reason |
|---|---|---|---|
| 1 | `tailscale.rs:43:13` `status`: delete field `backend_state` (non-zero exit branch) | real gap (needs PATH stub) | A failing `tailscale status --json` must give `backend_state == "unavailable"`. Without the field the state is `""`, and `is_running()` is false anyway, so nothing notices. |
| 2 | `tailscale.rs:44:13` `status`: delete field `error` | real gap (needs PATH stub) | The stderr text is not asserted. The setup page and `/api` show it. |
| 3 | `tailscale.rs:97:24` `is_peer`: `<` -> `>` in the cache age check | real gap (needs PATH stub) | The 60 s cache would never hit: every call re-runs `tailscale whois`, and a stale entry older than 60 s would be served. Only observable by counting stub invocations. |
| 4 | `tailscale.rs:170:8` `logout`: delete `!` | real gap (needs PATH stub) | `logout` would return `Err` on success and `Ok` on failure. |
| 5 | `tailscale.rs:214:9` `Login::start` -> `Ok(None)` | real gap (needs PATH stub) | The returned login URL is never asserted. |
| 6 | `tailscale.rs:214:9` `Login::start` -> `Ok(Some(String::new()))` | real gap (needs PATH stub) | Same test as #5. |
| 7 | `tailscale.rs:247:27` match guard `st.success()` -> `true` | real gap (needs PATH stub) | A failed `tailscale up` would not set `last_error`. |
| 8 | `tailscale.rs:247:27` match guard `st.success()` -> `false` | real gap (needs PATH stub) | A successful `up` would set `last_error = Some("")`, and the unit would show an empty error. |
| 9 | `tailscale.rs:255:40` `Login::start`: delete `!` in `s.auth_url.is_some() \|\| !s.running` | real gap (needs PATH stub) | `start` would return after the first 250 ms tick while `up` is still running. The URL would be lost if it prints later. A `up` that exits at once without a URL would block the full 10 s. |

Missed/timeout total: 9. Real gaps: 9. Equivalent: 0. Not host-testable even with a stub: 0.

## Test sketches

All use one helper, which no test has today: write an executable `tailscale` shell script to a temp directory and prepend that directory to `PATH`.
These are `#[tokio::test]`s in `src/tailscale.rs`'s `mod tests`. `PATH` is process-global, so serialize them with a static `Mutex`, or run them as one integration test in `tests/tailscale_stub.rs`. The latter cannot call private items of a binary crate, so the unit-test location is preferred.

- **`status_failure_reports_unavailable_with_stderr`** (#1, #2)
  Stub: `echo 'daemon not running' >&2; exit 1`.
  Assert: `status().await` has `backend_state == "unavailable"` and `error.as_deref() == Some("daemon not running")`, and `!is_running()`.
  Also cover spawn failure (empty `PATH`): `backend_state == "unavailable"` and `error.is_some()`.

- **`is_peer_caches_for_a_minute`** (#3)
  Stub: `echo x >> "$COUNT"; echo '{"Node":{}}'`.
  Call `is_peer("100.64.0.9".parse().unwrap())` twice. Assert both return `true` and the count file has **one** line. The mutant runs the stub twice.
  Add a third call for a different IP: the count goes to 2. A `Node`-less answer (`echo '{}'`) and a non-zero exit both give `false`.
  Age expiry itself would need an injectable clock. The `<` -> `>` mutant is already killed by the "second call is served from the cache" assertion.

- **`logout_ok_and_err`** (#4)
  Stub exit 0: assert `logout().await.is_ok()`.
  Stub `echo nope >&2; exit 1`: assert the `Err` text contains `"tailscale logout failed: nope"`.

- **`login_start_returns_the_auth_url`** (#5, #6, #9)
  Stub for `up`: `sleep 0.6; echo '{"AuthURL":"https://login.tailscale.com/a/abc"}'; sleep 5`.
  Assert: `Arc::new(Login::default()).start().await.unwrap().as_deref() == Some("https://login.tailscale.com/a/abc")`, and then `view().await.running && auth_url == Some(same)`.
  The 0.6 s delay is longer than one 250 ms poll, so #9 returns `None` and fails. `Ok(None)` and `Ok(Some(""))` fail on the exact value.
  Tear down by letting the stub exit, or by killing it.

- **`login_start_exit_without_url_returns_none_quickly`** (#9)
  Stub: `exit 0`.
  Assert that `start()` returns `Ok(None)` in under about 2 s (`tokio::time::timeout`). The mutant waits the full 10 s. After that, `view().running == false`.

- **`login_failure_sets_last_error`** (#7)
  Stub: `echo 'boom' >&2; exit 1`.
  After `start()`, poll `view()` for up to 2 s until `!running`. Assert `last_error.as_deref() == Some("boom")`.

- **`login_success_leaves_no_error`** (#8)
  Stub: `exit 0`.
  After `!running`, assert `view().last_error.is_none()`. The mutant gives `Some("")`.

## Notes for the planner

- Doing #1 to #9 takes one stub helper and about 7 small tests. All mutants of the pure parsers (`parse_status`, `auth_url_from_line`, `Status::is_running`) and all of `board.rs` are already killed.
- If a stub helper is unwanted, the alternative is to split the exit-status handling out into pure functions, for example `fn check(out: &Output, what: &str) -> Result<()>`. That is a code change, so it is left to a later plan.
- `src/board.rs` has no open owner. `src/tailscale.rs` is called from `web.rs`, `supervisor.rs` (#536), `main.rs` and `gadget.rs` (#520), but the file itself is unowned.
