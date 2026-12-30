# Mutation testing: `src/supervisor.rs`, console, join and hotspot paths

Item `supervisor-console-mutants` of plan #613. The base is `main` at `0d65564`.
Line numbers in the "after" tables refer to `src/supervisor.rs` with this change applied.
The earlier whole-file run is in [supervisor.md](supervisor.md) (plan #545, at `b1dd22d`).
Many of its gaps have been closed since then by the `JoinPath`, `OnlineNet` and `hotspot_wanted` work.

## Command and version

```
cargo install --locked cargo-mutants --root "$CONNECTED_DEPS_DIR/cargo-mutants"   # cargo-mutants 27.1.0
export PATH="$CONNECTED_DEPS_DIR/cargo-mutants/bin:$PATH"

cargo mutants --file src/supervisor.rs --timeout 120 --build-timeout 900 -j3 \
    -C --bin -C tailvision --output target/mut-before \
    -- -- supervisor:: setup_console:: setup_lock:: web::
```

The "after" run used the same command with `--output target/mut-after`.

The runs used host x86_64 Linux, 8 cores, 7.9 GB RAM, and rustc and cargo 1.100.1.

How the command is scoped:

- **Whole file, no `--re`.** With the test scope below, a full pass takes 11 to 16 minutes, so narrowing was not needed.
- **`-C --bin -C tailvision`**, so cargo-mutants builds only the binary's unit-test target. A first attempt without it built every `tests/*.rs` target in each of 4 parallel copies. That ran out of memory on this 8 GB host: the builds were killed and reported as false "timeouts". It was aborted and is not counted.
- **Test filter `supervisor:: setup_console:: setup_lock:: web::`.** These are the modules that call into `supervisor.rs`:
  - `setup_console`: `rescan` and `join_from_console`
  - `setup_lock`: `status_text`
  - `web`: `join`, `go_online`, `cancel_provisioning` and `rescan`
  - `main` only builds `NetState` and spawns `run`.

  With the filter, 157 tests run in 3 to 4 s. The whole unit suite takes 175 s; `screen::tests::measures_the_lens_from_the_screen_edges` alone runs for over 60 s.
- **Integration tests are left out.** The earlier run showed why (supervisor.md, "Why a second pass was needed"):
  - `tests/lichee_init.rs` runs a stub shell script, not the binary, and gives false catches under load.
  - `http_surface` and `pi_cli` start the binary with `--no-hotspot` and a nonexistent interface, and stop before the first 10 s tick. They observe none of the supervisor's effects.
- **`--timeout 120`.** The baseline test run takes 3 s, so 120 s only expires on a real hang.

## Totals

| Outcome | Before | After |
|---|---|---|
| Mutants generated | 132 | 140 (+8 from the new `hotspot_up_with` seam) |
| Caught | 54 | **62** |
| Missed | 55 | **60** |
| Unviable | 18 | 18 |
| Timeout | 5 | **0** |

From before to after:

- **The 5 timeouts are now caught.** In each case a test hung instead of failing:
  - `provisioning_now -> (None, 0)` and `(None, 1)`, and `go_online_with -> ()`: `go_online_cancelled_midway` waited forever for `activate`. The wait is now bounded at 5 s.
  - `wait_for` `>=` -> `<`: the zero-limit `link_back` call in `f1b_raise_hotspot_stays_down_when_the_rescan_brought_the_link_back` looped forever. It is now under a 10 s `tokio::time::timeout`.
  - `led_set -> ()`: `led_write_does_not_block_the_runtime` joined a reader thread that was stuck opening the FIFO. The test now lets the reader go by opening the write end non-blocking, and then fails on its tick assertion.
- **`delete field ssid ... in join_with` is now caught.** `a_failed_web_join_raises_the_hotspot_only_when_wanted` now asserts that the stored result names the network (`p.ssid == "Cafe"`).
- **`&&` -> `||` in the hotspot recheck is now caught.** It was missed before, at line 152 in `hotspot_up_unchecked`. The body of `hotspot_up_unchecked` moved into `hotspot_up_with(net, wifi_iface, h: &impl HotspotNet, recheck)`, behind a new `trait HotspotNet` (`radio_on`, `rescan`, `link_back`, `hostname`, `hotspot_up`). `AppHotspot` makes the same netmgr calls in the same order. Four new tests with `FakeHotspot` cover the F1b recheck that finds the link back, the raise on purpose that does not look at the link, the recheck that raises, and the failed raise that records `last_error` and no start time. They kill `hotspot_up_with -> ()` and the `&&` -> `||` mutant.
- **The 8 new mutants** are `hotspot_up_with` `-> ()` and `&&` -> `||` (both caught), plus 7 in the one-line `AppHotspot` adapter (missed, device-only, like the other adapters).

None of the changes alter behaviour outside the tests. The seam keeps the order radio_on, rescan, link_back (only with `recheck`), hostname, hotspot_up.

## Survivors after the change (60 missed, 0 timeout)

Classes:

- **Device**: untestable without hardware. The code shells out to nmcli, wpa_cli or wpa_supplicant, `hostname` or `tailscale`, or it sits in the endless `run` loop. A host test would need a fake on `PATH`, or a seam inside `src/netmgr.rs` or `src/tailscale.rs`, which this item may not touch.
- **Equivalent**: the observable behaviour is the same.
- **Real gap**: host-testable logic with no test yet.

| # | Line | Mutant | Class | Reason |
|---|---|---|---|---|
| 1 | 108 | `rescan -> Ok(vec![])` | Device | `netmgr::scan` runs the real scan. Its cache write is two lines with no logic of its own. |
| 2 | 144 | `raise_hotspot -> ()` | Device | One-line adapter: `hotspot_if_wanted(cli, hotspot_up_unchecked(app, ..))`. Both halves are tested: the gate through `join_with` and the `hotspot_wanted` tests, the body through `hotspot_up_with`. With `--hotspot` it reaches the real radio. |
| 3 | 149 | `hotspot_up_unchecked -> ()` | Device | One-line adapter onto `hotspot_up_with(.., &AppHotspot(app), ..)`, which is tested. |
| 4-10 | 194-211 | `AppHotspot::{radio_on, rescan, link_back (true/false), hostname ("", "xyzzy"), hotspot_up -> Ok(())}` | Device | Each calls one `netmgr` function: `radio_on`, `scan`, `any_online`, `hostname` or `hotspot_up`. |
| 11 | 250 | `ensure_unique_hostname -> ()` | Device | One-line adapter: `ensure_unique_hostname_with(&AppNaming, ..)`, which is tested with `FakeNaming`. Its decisions are caught by the follow-up run (see below). |
| 12 | 253 | `delete !` in `ensure_unique_hostname` | Closed | Now in `ensure_unique_hostname_with`; caught by `a_chosen_name_is_left_alone` and the rename tests. |
| 13 | 260 | `==` -> `!=` in `ensure_unique_hostname` | Closed | caught by `a_name_that_already_matches_is_left_alone` |
| 14 | 269 | `!=` -> `==` in `ensure_unique_hostname` | Closed | caught by `the_image_name_becomes_the_unit_name_without_a_node_rename` and `a_card_moved_to_another_board_renames_host_and_node` |
| 15 | 293 | `join -> ()` | Device | One-line adapter: `join_with(.., &AppJoin(&app), ..)`, which is tested with `FakeJoin`. |
| 16 | 369 | `go_online -> ()` | Device | One-line adapter: `go_online_with(.., &AppNet(&app))`, which is tested with `SlowOnline`. |
| 17 | 429 | `AppNet::hotspot_down -> ()` | Device | 1.5 s sleep, then `netmgr::hotspot_down`. |
| 18 | 433 | `AppNet::activate -> Ok(())` | Device | `netmgr::activate` |
| 19-22 | 436 | `AppNet::ensure_login -> ()`, `delete !` (x2), `&&` -> `\|\|` | Device | Condition on `tailscale::status()` (the real `tailscale` CLI) and `Login::view()`. Testing it needs a fake `tailscale` on `PATH`, and `PATH` is process-global. |
| 23-24 | 442 | `AppNet::wait_running -> true / false` | Device | Polls `tailscale::status()` for up to 120 s. |
| 25-27 | 448 | `AppNet::auth_url -> None / "" / "xyzzy"` | Device | `tailscale::status()` |
| 28 | 452 | `AppNet::raise_hotspot -> ()` | Device | Adapter onto `raise_hotspot` |
| 29-31 | 534 | `AppJoin::saved_networks -> Ok(vec![]) / [""] / ["xyzzy"]` | Device | `netmgr::saved_networks`. The decision it feeds, `attempt_join` (keep or forget), is fully caught. |
| 32 | 537 | `AppJoin::connect -> Ok(())` | Device | `netmgr::connect` |
| 33 | 540 | `AppJoin::forget -> Ok(())` | Device | `netmgr::forget` |
| 34 | 547 | `AppJoin::hotspot_down -> ()` | Device | 1.5 s sleep, then `netmgr::hotspot_down`. |
| 35 | 551 | `AppJoin::hotspot_down_if_up -> ()` | Device | `netmgr::wifi_status().is_hotspot()`, then `hotspot_down`. Its use in `console_join_with` is caught with `FakeJoin`. |
| 36-38 | 559 | `AppJoin::wifi_ip -> None / "" / "xyzzy"` | Device | `netmgr::wifi_status` |
| 39-40 | 565 | `AppJoin::internet_reachable -> true / false` | Device | Polls `netmgr::internet_reachable` for up to 20 s. |
| 41-42 | 568 | `AppJoin::tailscale_running -> true / false` | Device | `tailscale::status()` |
| 43-46 | 571 | `AppJoin::login_link -> None / Some(None) / Some(Some("")) / Some(Some("xyzzy"))` | Device | Starts a real Tailscale login and polls for 40 s. All three answers are handled in `join_with` and caught with `FakeJoin`. |
| 47 | 586 | `AppJoin::raise_hotspot -> ()` | Device | Adapter onto `hotspot_up_unchecked` |
| 48-49 | 620 | `join_from_console -> Ok(true) / Ok(false)` | Device | One-line adapter: `console_join_with(.., &AppJoin(app), ..)`. Its `Ok(true)` and `Ok(false)` are both caught (`a_successful_console_join_goes_online_without_the_hotspot`, `a_console_join_without_internet_reports_it`). `setup_console`'s own tests do not drive a real join, and must not on the host. |
| 50 | 722 | `run -> ()` | Device | The endless tick loop over the real `netmgr` and `tailscale`. Its decisions are pure functions and are caught: `offline_decision`, `client_action`, `grace_start`, `hotspot_wanted`. |
| 51-53 | 737 | match guard `!app.cli.no_led` -> `true` / `false`, `delete !` | Equivalent | The guard only picks between the log line "no status LED found" and no log. `led` is `None` in both arms either way. |
| 54 | 762 | `&&` -> `\|\|` in `run` (leftover-hotspot restart) | Device | Inside `run`. Reads `netmgr::wifi_status`. |
| 55 | 811 | `delete !` in `run` (`!ts.is_running()`, pending auth key) | Device | Inside `run`. Calls `tailscale::up_with_key`. |
| 56 | 826 | `delete !` in `run` (`no_hotspot: !hotspot_wanted(..)`) | Device | Inside `run`. The pure parts are caught: `hotspot_wanted`, and `offline_decision` with `no_hotspot`. Only the wiring between them is untested. |
| 57 | 847 | `+` -> `-` in `run` (60 s retry deadline) | Device | Inside `run`. With a past deadline the retry loop never polls `netmgr::any_online`. |
| 58 | 849 | `<` -> `<=` in `run` | Equivalent | `Instant` tie at the deadline: at most one extra 3 s poll. |
| 59-60 | 849 | `<` -> `==` / `>` in `run` | Device | Inside `run`, same retry loop as #57. |

Summary of the 60 survivors:

| Class | Count |
|---|---|
| Device (adapters onto netmgr or tailscale, and the `run` loop) | 52 |
| Equivalent | 4 |
| Real gap, not closed | 0 (the 4 `ensure_unique_hostname` survivors were closed by the `hostname-seam` item, rows 11-14: 3 closed, 1 reclassified Device) |

Every console, join and hotspot decision in `supervisor.rs` is now killed by a unit test, apart from the hardware adapters:

- `hotspot_wanted`
- `hotspot_if_wanted`
- `join_with`
- `console_join_with`
- `attempt_join`
- `hotspot_up_with`
- `go_online_with`
- `stay_online`
- `NetState`'s transition, cancel and write-back bookkeeping
- `status_text` and `write_status`

### Unviable (18, not counted as missed)

- `begin_transition` and `try_begin_tick`: `MutexGuard::new()`, `::new(())`, `::from(())` and `::from_iter([()])` (8). A tokio `MutexGuard` cannot be built.
- `rescan -> Ok(vec![Default::default()])`. `AccessPoint` has no `Default`.
- `&&` -> `||` in `ensure_unique_hostname` and in `hotspot_ssid`. A `||` cannot join an `if let` chain.
- `+` -> `*` in `wait_for`, `wait_for_some` and `run`. `Instant * Duration` does not exist.
- `wait_for_some -> Some(Default::default())`, `client_action`, `grace_start` and `offline_decision -> Default::default()`. These types have no `Default`.

## Checks

- `cargo test supervisor`: 50 passed, 0 failed. That is the binary's unit-test target; the `debug_peak_alloc` bin, which includes the module, also passes its 50.
- `cargo fmt --check`: clean.
- `cargo clippy --all-targets -- -D warnings`: clean.

## Rerun: `ensure_unique_hostname` (item `hostname-seam`)

Rows 11-14 above are the state before this item. The line numbers there are from the earlier run.

A `Naming` trait (`hostname`, `unit_suffix`, `set_hostname`, `set_node_name`) now sits behind `ensure_unique_hostname`, in the style of `HotspotNet` and `JoinPath`. `AppNaming` delegates to `netmgr::hostname`, `unit_suffix`, `netmgr::set_hostname` and `tailscale::set_hostname`. `ensure_unique_hostname(wifi_iface)` keeps its signature and calls `ensure_unique_hostname_with(&AppNaming, ..)`. The tests use `FakeNaming` in the test module (7 tests).

```
export PATH="$CONNECTED_DEPS_DIR/cargo-mutants/bin:$PATH"   # cargo-mutants 27.1.0
cargo mutants --file src/supervisor.rs --re ensure_unique_hostname --timeout 120 --build-timeout 900 -j2 \
    -C --bin -C tailvision --output target/mut-host -- -- supervisor::
```

Result: 7 mutants, 5 caught, 1 unviable, 1 missed, 0 timeout.

- Caught (5): `ensure_unique_hostname_with -> ()`, `delete !` (287), `==` -> `!=` (294), `!=` -> `==` (303), and `delete field ssid` in `join_with` (matched by the regex through the name `ensure_unique_hostname` in a comment; not a naming mutant).
- Unviable (1): `&&` -> `||` cannot join an `if let` chain.
- Missed (1): `ensure_unique_hostname -> ()`, line 250. Class **Device**: a one-line adapter onto `ensure_unique_hostname_with(&AppNaming, ..)`, the same kind as `join` and `go_online`. Its body is covered through `FakeNaming`; the adapter itself would need a real hostname and Tailscale.

So 0 real gaps are left. Host only: nothing here was run on a board, and the real `hostnamectl` and `tailscale` calls behind `AppNaming` are not exercised.

Checks: `cargo test --bin tailvision supervisor` 57 passed; `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings` clean; `cargo build --release` passes for `arm-unknown-linux-musleabihf` and `riscv64gc-unknown-linux-musl`.
