# Mutation testing: `src/supervisor.rs`

This is Track B+ of plan #545. This file is the only change. Open plan **#536** owns `src/supervisor.rs`.
Line numbers refer to `src/supervisor.rs` at `b1dd22d`.

## Command and version

```
cargo install --locked cargo-mutants --root "$CONNECTED_DEPS_DIR/cargo-tools"   # cargo-mutants 27.1.0
export PATH="$CONNECTED_DEPS_DIR/cargo-tools/bin:$PATH"

# Pass 1: every mutant against the whole `cargo test`
cargo mutants --file src/supervisor.rs --timeout-multiplier 3 --build-timeout 900 -j3 \
    --output "$TMPDIR/mut"

# Pass 2: re-test the mutants pass 1 reported as caught by an integration test only,
# against the test targets that execute the real binary
cargo mutants --file src/supervisor.rs --re '^<exact mutant name>$' ... \
    --timeout-multiplier 3 --build-timeout 900 -j2 --output "$TMPDIR/mut2" \
    -- --bin tailvision --test http_surface --test pi_cli
```

The runs used host x86_64 Linux with rustc and cargo 1.100.1. The unmutated baseline was green with the full suite: 64 s to build and 136 s to test. cargo-mutants therefore set its test timeout to 410 s automatically. Pass 1 took 75 min and pass 2 took 38 min.

### Why a second pass was needed

Pass 1 reported 32 caught mutants. Only **9** of them failed a test that can execute `supervisor.rs`. The other 23 were caught only because one of these failed:

- `tests/lichee_init.rs` (22 mutants). The failing tests were `stop_gives_tailvision_its_grace_time_without_usleep`, `second_start_is_a_no_op`, `five_restarts_leave_one_loop_and_one_tailvision`, `aic_failure_is_logged_once` and `stop_kills_a_tailvision_that_ignores_term_after_about_5s`.
- `tests/http_surface.rs::http_gate_and_mcp_tools` (1 mutant, `rescan -> Ok(vec![])`). It panicked with `no header end in ""` after 0.05 s, which looks like a startup race.

`tests/lichee_init.rs` runs `deploy/lichee/S96tailvision` against a **stub** `tailvision` shell script (see its header comment). It never runs the Rust binary, so no change to `supervisor.rs` can affect it. These failures are the suite's timing assertions (about 5 s grace and kill windows) breaking under the load of three parallel mutant jobs. In pass 2, all 23 were re-tested with `--bin tailvision --test http_surface --test pi_cli`, at lower parallelism. These are the only test targets that can execute `supervisor.rs`: the unit tests, plus the two suites that spawn `CARGO_BIN_EXE_tailvision`. All 23 were **missed**. Pass 2 also re-tested `delete field ssid ... in join` because its name matched one of the patterns; it was missed again, as in pass 1.

This is a finding for the planner, outside `supervisor.rs`: `lichee_init` is load-sensitive. Any mutation run that includes it at `-j` > 1 reports false catches for every module.

## Totals

| Outcome | Count |
|---|---|
| Mutants generated | 65 |
| Caught | **9** |
| **Missed** | **47** |
| Unviable (do not compile) | 9 |
| Timeout | 0 |

Pass 1 reported 32 caught and 24 missed. The table above corrects that after pass 2.

**No mutant timed out, and none hung.** The timing tests only exercise the pure functions `offline_decision` and `grace_start`. The code that sleeps (`join`, `go_online`, `run`, `wait_for*`) is never awaited long enough by any test. The 9 caught mutants are in:
- `is_automatic_name`: 5, killed by `supervisor::tests::automatic_names`.
- `offline_decision`: 4, killed by the grace and retry tests.

`http_surface` does start `serve`, which calls `ensure_unique_hostname` and spawns `supervisor::run`. But it passes `--no-hotspot --no-led --status-file ""`, a nonexistent `--wifi-iface`, and the test host's hostname is not `tailvision*`. The test also ends before `run`'s first 10 s tick. So none of the supervisor's effects are observed.

Unviable mutants (not counted as missed):
- `rescan -> Ok(vec![Default::default()])`
- `ensure_unique_hostname` `&&` -> `||` (136:9) and `hotspot_ssid` `&&` -> `||` (147:9). A `||` cannot join an `if let` chain.
- `wait_for` `+` -> `*`, `wait_for_some` `+` -> `*`, `run` `+` -> `*`
- `wait_for_some -> Some(Default::default())`
- `grace_start -> Default::default()`, `offline_decision -> Default::default()`

The 47 missed mutants by class:

| Class | Count |
|---|---|
| Real gap, testable on the host today (pure code) | 17 |
| Real gap, needs a test `App` first (state on `App.net`, `cli.status_file`) | 4 |
| Device-only: shells out to `hostname`, nmcli or wpa_supplicant, `tailscale`, or sits in the endless `run` loop. Host-testable only after seam G6 | 22 |
| Equivalent: only a log line changes, or a one-nanosecond tie | 4 |

## Missed mutants

"G*n*" refers to the test sketches below.

| # | Line | Mutant | Class | Reason |
|---|---|---|---|---|
| 1 | 52 | `NetState::set_error` -> `()` | Real gap (G1) | Pure: stores into `last_error`, but no test reads it back. |
| 2 | 57 | `rescan` -> `Ok(vec![])` | Device-only (G6) | `netmgr::scan` runs nmcli or starts wpa_supplicant on the host; the cache write needs a fake `netmgr`. |
| 3 | 63 | `raise_hotspot` -> `()` | Device-only (G6) | `radio_on` and `hotspot_up` go through nmcli or wpa_supplicant. |
| 4 | 83 | `unit_suffix` -> `None` | Real gap (G2) | Reads `/sys/class/net/<if>/address`; the host has `lo`. |
| 5 | 83 | `unit_suffix` -> `Some("xyzzy".into())` | Real gap (G2) | same |
| 6 | 83 | `unit_suffix` -> `Some(String::new())` | Real gap (G2) | same |
| 7 | 91 | `==` -> `!=` (`digits.len() == 12`) | Real gap (G2) | For a 12-digit MAC it returns `None`; for a missing interface `""[8..]` panics. |
| 8 | 116 | `ensure_unique_hostname` -> `()` | Device-only (G6) | Reads the name with `hostname`, sets it with `hostnamectl`; on the test host the name is never automatic, so it returns early. |
| 9 | 119 | delete `!` (`!is_automatic_name`) | Device-only (G6) | same; the rename decision is inline, not a function |
| 10 | 126 | `==` -> `!=` (`name == host`) | Device-only (G6) | same |
| 11 | 135 | `!=` -> `==` (`host != PRODUCT_NAME`: rename the Tailscale node) | Device-only (G6) | same, plus `tailscale set` |
| 12 | 146 | `hotspot_ssid` -> `"xyzzy".into()` | Real gap (G3) | Pure apart from `unit_suffix`; untested. |
| 13 | 146 | `hotspot_ssid` -> `String::new()` | Real gap (G3) | same |
| 14 | 146 | `==` -> `!=` (`host == PRODUCT_NAME`) | Real gap (G3) | same |
| 15 | 159 | `join` -> `()` | Device-only (G6) | 1.5 s sleep, `netmgr::connect`, `tailscale::status`, up to 60 s of polling. |
| 16 | 164 | delete field `ssid` in `Provisioning { .. }` | Device-only (G6) | Inside `join`: the SSID the setup page shows. |
| 17 | 227 | `stay_online` -> `()` | Real gap, needs test `App` (G4) | Only writes state on `App.net`. |
| 18 | 241 | `go_online` -> `()` | Device-only (G6) | `netmgr::activate`, `tailscale::status`, 120 s wait. |
| 19 | 256 | delete first `!` (`!tailscale::status().is_running()`) | Device-only (G6) | Decides whether to start a login; needs `tailscale` and `login` fakes. |
| 20 | 256 | `&&` -> `\|\|` | Device-only (G6) | same |
| 21 | 256 | delete second `!` (`!login.view().running`) | Device-only (G6) | same |
| 22 | 290 | `cancel_provisioning` -> `()` | Real gap, needs test `App` (G4) | One line of state. |
| 23 | 298 | `wait_for` -> `false` | Real gap (G5) | Generic over a closure; pure. |
| 24 | 298 | `wait_for` -> `true` | Real gap (G5) | same |
| 25 | 298 | `+` -> `-` (deadline `now + limit`) | Real gap (G5) | With the deadline in the past, a hit on the 2nd poll is never reached. |
| 26 | 303 | `>=` -> `<` (deadline check) | Real gap (G5) | Returns `false` right after the first miss. |
| 27 | 315 | `wait_for_some` -> `None` | Real gap (G5) | Generic; pure. |
| 28 | 315 | `+` -> `-` (deadline) | Real gap (G5) | as row 25 |
| 29 | 320 | `>=` -> `<` (deadline check) | Real gap (G5) | as row 26 |
| 30 | 337 | `write_status` -> `()` | Real gap, needs test `App` (G4) | Writes `app.cli.status_file`; a failing `hostname` is tolerated (`unwrap_or_default`), so it runs on the host. |
| 31 | 356 | `!=` -> `==` (rewrite only on change) | Real gap, needs test `App` (G4) | same |
| 32 | 366 | `chrono_like_now` -> `"xyzzy".into()` | Real gap (G7) | `/proc/uptime` exists on any Linux host. |
| 33 | 366 | `chrono_like_now` -> `String::new()` | Real gap (G7) | same |
| 34 | 377 | `run` -> `()` | Device-only (G6) | The endless supervisor loop with a 10 s tick. `http_surface` spawns it but ends before the first tick. |
| 35 | 392 | delete `!` in match guard `!app.cli.no_led` | Equivalent | The guard only picks between `tracing::info!` lines and `None => {}`. |
| 36 | 392 | match guard -> `false` | Equivalent | same; only the "no status LED found" log line is lost |
| 37 | 392 | match guard -> `true` | Equivalent | same; that line is also logged with `--no-led` |
| 38 | 416 | `&&` -> `\|\|` (restart a leftover hotspot) | Device-only (G6) | Inline in `run`; restarts the hotspot through nmcli. |
| 39 | 443 | delete `!` (`!online`) | Device-only (G6) | Scan-cache warm-up: an extra scan through nmcli or wpa_supplicant. |
| 40 | 443 | first `&&` -> `\|\|` | Device-only (G6) | same |
| 41 | 443 | delete `!` (`!hotspot_up`) | Device-only (G6) | same |
| 42 | 443 | second `&&` -> `\|\|` | Device-only (G6) | same |
| 43 | 452 | delete `!` (`!ts.is_running()`) | Device-only (G6) | Decides whether the stored auth key is applied; `tailscale up` shells out. |
| 44 | 489 | `+` -> `-` (`now + 60 s` retry deadline) | Device-only (G6) | With the deadline in the past, the saved-network retry loop never runs and the hotspot comes back at once. |
| 45 | 491 | `<` -> `<=` (`while now < deadline`) | Equivalent | Differs from `<` only on an exact `Instant` tie. |
| 46 | 491 | `<` -> `==` | Device-only (G6) | The retry loop practically never runs, as in row 44. |
| 47 | 491 | `<` -> `>` | Device-only (G6) | same |

Count check:
- Real gap on the host: rows 1, 4-7, 12-14, 23-29, 32-33 (17).
- Needs a test `App`: rows 17, 22, 30, 31 (4).
- Equivalent: rows 35-37, 45 (4).
- Device-only: rows 2-3, 8-11, 15-16, 18-21, 34, 38-44, 46-47 (22).
- Total: 47.

## Test sketches for the real gaps

All of these go in `supervisor.rs`'s `mod tests` and need no board and no network. The crate's `tokio` has no `test-util` feature, so the sketches use real time; each costs at most one 3 s poll.

**G1: `set_error` (row 1).**
```rust
#[tokio::test]
async fn set_error_stores_the_text() {
    let n = NetState::default();
    n.set_error("boom").await;
    assert_eq!(n.last_error.lock().await.as_deref(), Some("boom"));
}
```

**G2: `unit_suffix` (rows 4-7).** The loopback interface has a 12-digit all-zero MAC on every Linux host.
```rust
#[test]
#[cfg(target_os = "linux")]
fn unit_suffix_is_the_last_four_mac_digits() {
    assert_eq!(unit_suffix("lo").as_deref(), Some("0000")); // kills None, "", "xyzzy", == -> !=
    assert_eq!(unit_suffix("tvtest-nonexistent0"), None);   // == -> != panics on ""[8..]
}
```
The slice `[8..]` and the lower-casing are only pinned through `lo` (all zeros). A later refactor could split out a pure `suffix_of(mac: &str)` and test `"AA:bb:cc:dd:91:0F"` -> `Some("910f")` and `"aa:bb"` -> `None`. That is a code change for #536.

**G3: `hotspot_ssid` (rows 12-14).**
```rust
#[test]
#[cfg(target_os = "linux")]
fn hotspot_ssid_follows_the_hostname() {
    // The image's default name falls back to the MAC suffix; any other name is used as is.
    assert_eq!(hotspot_ssid("tailvision", "lo"), "tailvision-0000-setup");
    assert_eq!(hotspot_ssid("tailvision", "tvtest-nonexistent0"), "tailvision-setup");
    assert_eq!(hotspot_ssid("bench-cam", "lo"), "bench-cam-setup");
}
```
- Case 1 kills `""`, `"xyzzy"` and `==` -> `!=`.
- Case 3 kills `==` -> `!=` from the other side.

**G4: state-only functions on `App` (rows 17, 22, 30, 31).** These need an `App` in `supervisor`'s tests. The existing builder is `web.rs::tests::test_app`, which is private to `web`. It would have to become `pub(crate)` or move to a shared `#[cfg(test)]` helper. That is a code change for #536 (coordinated with `web.rs`'s owner).
```rust
#[tokio::test]
async fn cancel_provisioning_drops_the_result() {
    let app = test_app(&dir, Backend::..);
    *app.net.provisioning.lock().await = Some(Provisioning::default());
    cancel_provisioning(&app).await;
    assert!(app.net.provisioning.lock().await.is_none());
}

#[tokio::test]
async fn stay_online_marks_tailscale_running_and_releases_the_loop() {
    let app = test_app(&dir, Backend::..);
    app.net.switching.store(true, Ordering::SeqCst);
    *app.net.hotspot_since.lock().await = Some(Instant::now());
    stay_online(&app, Provisioning { ssid: "home".into(), ..Default::default() }).await;
    let p = app.net.provisioning.lock().await.clone().unwrap();
    assert!(p.tailscale_running && p.ssid == "home");
    assert!(app.net.hotspot_since.lock().await.is_none());
    assert!(!app.net.switching.load(Ordering::SeqCst));
}

#[tokio::test]
async fn write_status_writes_once_and_rewrites_only_on_change() {
    // test App with --status-file <scratch dir>/status.txt
    let (mut last, wifi, ts) = (String::new(), WifiStatus::default(), tailscale::Status::default());
    write_status(&app, &mut last, &wifi, false, &ts).await;
    let first = std::fs::read_to_string(&path).unwrap();            // kills `-> ()`
    assert!(first.contains("online: false") && first.contains("updated: "));
    std::fs::remove_file(&path).unwrap();
    write_status(&app, &mut last, &wifi, false, &ts).await;
    assert!(!path.exists());                                         // same text: no rewrite (kills != -> ==)
    write_status(&app, &mut last, &wifi, true, &ts).await;
    assert!(std::fs::read_to_string(&path).unwrap().contains("online: true"));
}
```
A test App with `--status-file ""` should also write nothing.

**G5: `wait_for` and `wait_for_some` (rows 23-29).** Use a hit on the **second** poll: this is the only way to kill the `+` -> `-` deadline mutants, which return after the first poll. It costs one real 3 s sleep.
```rust
#[tokio::test]
async fn wait_for_polls_until_true_and_gives_up_at_the_deadline() {
    use std::sync::atomic::AtomicUsize;
    let n = AtomicUsize::new(0);
    // true on the 2nd poll, long limit -> true after 2 polls
    // (kills -> false, + -> -, >= -> <)
    assert!(wait_for(Duration::from_secs(60), || async { n.fetch_add(1, Ordering::SeqCst) >= 1 }).await);
    assert_eq!(n.load(Ordering::SeqCst), 2);
    // never true, zero limit -> false after one poll (kills -> true)
    assert!(!wait_for(Duration::ZERO, || async { false }).await);
}

#[tokio::test]
async fn wait_for_some_returns_the_first_hit() {
    use std::sync::atomic::AtomicUsize;
    let n = AtomicUsize::new(0);
    let got = wait_for_some(Duration::from_secs(60), || async {
        (n.fetch_add(1, Ordering::SeqCst) >= 1).then_some(7)
    })
    .await;
    assert_eq!(got, Some(7)); // kills -> None, + -> -, >= -> <
    assert_eq!(wait_for_some::<u8, _, _>(Duration::ZERO, || async { None }).await, None);
}
```

**G7: `chrono_like_now` (rows 32-33).**
```rust
#[test]
#[cfg(target_os = "linux")]
fn uptime_stamp_has_the_documented_shape() {
    let s = chrono_like_now();
    let secs = s.strip_suffix("s after boot").expect(&s);
    assert!(secs.parse::<f64>().is_ok(), "{s}");
}
```

### Device-only and equivalent rows

**G6: one seam covers the 22 device-only rows** (2-3, 8-11, 15-16, 18-21, 34, 38-44, 46-47). They all sit behind `netmgr::*` or `tailscale::*` calls, or inside the endless `run` loop. A host test cannot reach them without a seam. The recommendation is to:
- pass the `netmgr`, `tailscale` and `login` operations in as a trait object or as closures (the way `wait_for` already takes its `check` closure);
- pull the inline decisions out of `run` and `ensure_unique_hostname` as pure functions, as `offline_decision` already is.

The decisions that would then become testable:
- **Host rename plan** (rows 8-11): `is_automatic_name` -> suffix -> `name == host` -> rename the Tailscale node only if `host != PRODUCT_NAME`. Failing tests:
  - `assert_eq!(plan_rename("tailvision-0000", Some("0a3c")), Some(Rename { to: "tailvision-0a3c".into(), tailscale: true }))`
  - `assert_eq!(plan_rename("tailvision", Some("0a3c")).unwrap().tailscale, false)`
  - `assert_eq!(plan_rename("tailvision-0a3c", Some("0a3c")), None)`
  - `assert_eq!(plan_rename("bench-cam", Some("0a3c")), None)`
- **Per-tick actions** (rows 38-43), from `(online, hotspot_up, hotspot_since.is_some(), scan_cache_empty, ts_running, key_pending)`:
  - leftover hotspot: `hotspot_up && hotspot_since.is_none()`;
  - warm the scan cache: `!online && !hotspot_up && cache_empty`;
  - apply the stored key: `online && !ts_running && key_pending`.

  For example, `assert!(!tick_plan(online=true, hotspot_up=false, cache_empty=true, ..).warm_scan)` kills rows 39-40.
- **Go-online login start** (rows 19-21): `!ts_running && !login_running`, for example `assert!(!needs_login(true, false))` and `assert!(!needs_login(false, true))`.
- **Saved-network retry window** (rows 44, 46-47): pass the limit and the `any_online` probe in, then check that a probe that succeeds on its 2nd call ends with `joined = true`.
- **`join`, `go_online`, `raise_hotspot`, `rescan`, `run`** (rows 2-3, 15-16, 18, 34): with a fake `netmgr` and `tailscale`, test that `join` with a failing `connect` stores `Provisioning { ssid, error: Some(..), wifi_ok: false }` (this kills row 16). Also test that `raise_hotspot` with a working fake sets `hotspot_since`.

**Equivalent rows:**
- Rows 35-37: the `Some(_)` / `None if !no_led` / `None` arms only emit `tracing::info!`. The guard has no effect other than a log line.
- Row 45: `<=` and `<` differ only on an exact `Instant` tie with the deadline.

## Handoff

- **Owner: plan #536** (owns `src/supervisor.rs`).
- **Cheap wins, tests only, no code change:** G1, G2, G3, G5 and G7 cover 17 mutants. They take about 50 lines in `mod tests` and need nothing but the repo and a Linux host (for `lo` and `/proc/uptime`).
- **G4** (4 mutants) needs a shared test `App` builder. Today `web.rs::tests::test_app` is private.
- **G6** (22 mutants) needs a small refactor: a trait or closures for `netmgr`, `tailscale` and `login`, plus pure `plan_rename`, `tick_plan` and `needs_login`.
- Both G4 and G6 change code, so they belong to #536 and are not done here. `netmgr.rs` is owned by #528 and `netmgr/wpa.rs` by #536, so coordinate a fake `netmgr` for G6 with #528.
- **State of coverage:**
  - `offline_decision`, `grace_start` and `is_automatic_name` are well tested; every viable mutant there was caught.
  - The rest of the file has no killing test at all. That covers everything `run`, `join` and `go_online` do with those decisions, plus the hostname, SSID and status-file helpers.
- **For the planner and the other Track B items (not a `supervisor.rs` gap):** `tests/lichee_init.rs` fails under load (parallel cargo-mutants jobs). In pass 1 it produced 22 false catches here, and it would do the same for any module. Either run mutation tests with `--test`-scoped targets or at `-j1`, or make that suite's timing windows tolerate load (owned by #488/#523, `deploy/lichee`). One `http_surface` startup race (`no header end in ""`) was also seen once.

## Re-measured at 04ab79f (plan #604, item docs-sup-libcam, 2026-12-29)

Plan #604 closes the open mutation gaps. Its summary is [docs/mutation-4.md](../mutation-4.md)
(mutation-4). This section is the final measurement of `src/supervisor.rs`, taken after
the plan's supervisor tests (G1, G2, G3, G5, G7, G4 and its scrub) and the seams `JoinNet`, `OnlineNet`, `go_online_with`
and `hotspot_wanted` were on `main`. Host only (x86_64, rustc 1.100.1, cargo-mutants 27.1.0).
**Nothing ran on a board** (no Pi, LicheeRV, AM62P or M5Stack). No production code changed in this item.

```
CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 \
$CONNECTED_DEPS_DIR/cm/bin/cargo-mutants mutants -f src/supervisor.rs -j 2 -C --bin=tailvision \
    -- --bin tailvision supervisor::
```

Each `-j` job builds in its own copy of the tree. Only the `supervisor::` tests of the bin run, so
`tests/lichee_init.rs` is not part of the run. Survivors are matched by function; the line numbers
below are at 04ab79f, not b1dd22d.

### Totals

| | mutants | caught | timeout (caught by hang) | missed | unviable |
|---|---|---|---|---|---|
| b1dd22d (Totals above) | 65 | 9 | 0 | 47 | 9 |
| **04ab79f** | **117** | **50** | **5** | **44** | **18** |

The mutant count grew from 65 to 117 because the file grew (the `JoinNet`/`OnlineNet` adapters,
`go_online_with`, `attempt_join`, `link_back`, `led_set` and more). Of the 17 host-testable and 4
test-`App` gaps above, all are caught: `set_error`, `unit_suffix`, `hotspot_ssid`, `wait_for`,
`wait_for_some`, `chrono_like_now`, `write_status`, `stay_online` and `cancel_provisioning` no
longer appear among the survivors. The 5 timeouts count as caught by hang: both
`NetState::provisioning_now` constants, `go_online_with -> ()`, `wait_for` `>=` -> `<`, and
`led_set -> ()`.

### Verdict for every survivor (44)

Caught: none of these 44. Equivalent: 4. Device-only: 40. Open host-testable gap: none that a test
alone can reach (see the note below the table).

| Function (line at 04ab79f) | Mutants | Verdict | Reason |
|---|---|---|---|
| `rescan` (108) | `-> Ok(vec![])` | device-only | Its work is `netmgr::scan`, which runs nmcli or wpa_supplicant. |
| `raise_hotspot` (143, 150) | `-> ()`, delete `!`, `&&` -> `\|\|` | device-only | After the `hotspot_wanted` guard it calls `netmgr::radio_on`, `rescan` and `any_online`. No fake covers them. |
| `ensure_unique_hostname` (209, 212, 219, 228) | `-> ()`, delete `!`, `==` -> `!=`, `!=` -> `==` | device-only | Reads the name with `hostname`, sets it with `hostnamectl` and `tailscale set`. The pure parts (`is_automatic_name`, `unit_suffix`) are caught. |
| `join` (252, 257) | `-> ()`, delete field `ssid` | device-only | A 1.5 s sleep, `netmgr::hotspot_down`, then `attempt_join` with the real `Netmgr`. `attempt_join` itself is tested with a fake `JoinNet`. |
| `go_online` (331) | `-> ()` | device-only | Only forwards to `go_online_with` with `AppNet`. `go_online_with` is caught (its mutant times out). |
| `AppNet::hotspot_down` (391) | `-> ()` | device-only | 1.5 s sleep and `netmgr::hotspot_down`. |
| `AppNet::activate` (395) | `-> Ok(())` | device-only | `netmgr::activate` (nmcli or wpa_supplicant). |
| `AppNet::ensure_login` (398, 4 mutants) | `-> ()`, `&&` -> `\|\|`, delete each `!` | device-only | Reads `tailscale::status` and starts a real login. |
| `AppNet::wait_running` (404) | `-> true`, `-> false` | device-only | Polls `tailscale::status` for up to 120 s. `wait_for` itself is caught. |
| `AppNet::auth_url` (410) | `-> None`, `Some("")`, `Some("xyzzy")` | device-only | Reads `tailscale::status` for the URL. |
| `AppNet::raise_hotspot` (414) | `-> ()` | device-only | Delegates to `raise_hotspot`. |
| `Netmgr::failed_connect_keeps_saved` (476) | `-> true`, `-> false`, delete `!` | device-only | The answer is `!on_path("nmcli")`, so it depends on the host's PATH. A test would pass or fail by which machine runs it. |
| `Netmgr::saved_networks` (479) | `Ok(vec![])`, `Ok(vec![""])`, `Ok(vec!["xyzzy"])` | device-only | `netmgr::saved_networks` reads nmcli or wpa_supplicant. |
| `Netmgr::connect` (482) | `-> Ok(())` | device-only | `netmgr::connect`. |
| `Netmgr::forget` (485) | `-> Ok(())` | device-only | `netmgr::forget`. |
| `join_from_console` (518) | `-> Ok(true)`, `-> Ok(false)` | device-only | Uses `netmgr::wifi_status`, a real join and an Internet probe within 20 s. |
| `run` (616) | `-> ()` | device-only | The endless supervisor loop with a 10 s tick. |
| `run` match guard `!app.cli.no_led` (631, 3 mutants) | `-> true`, `-> false`, delete `!` | equivalent | The guard only chooses between `tracing::info!` lines and `None => {}`. |
| `run` leftover hotspot (656) | `&&` -> `\|\|` | device-only | Inline in the loop; restarts the hotspot through nmcli. |
| `run` (705) | delete `!` (`!ts.is_running()`) | device-only | Decides whether the stored auth key is applied; `tailscale up` shells out. |
| `run` (720) | delete `!` | device-only | Decision after the online check, inside the loop with real `netmgr` and `tailscale`. |
| `run` (741) | `+` -> `-` (retry deadline) | device-only | With the deadline in the past the saved-network retry loop never runs. Needs the loop with 3 s sleeps and `any_online`. |
| `run` (743) | `<` -> `==`, `<` -> `>` | device-only | Same retry loop. |
| `run` (743) | `<` -> `<=` | equivalent | Differs from `<` only on an exact `Instant` tie with the deadline. |

Count check: 1 + 3 + 4 + 2 + 1 + 1 + 1 + 4 + 2 + 3 + 1 + 3 + 3 + 1 + 1 + 2 + 1 + 3 + 1 + 1 + 1 + 1 + 2 + 1 = 44.
Equivalent: 631 x3 and 743 `<=` (4). Device-only: the other 40.

Note: every device-only row sits in a thin adapter (`AppNet`, `Netmgr`) or in `run` and `join`, whose
body is the real `netmgr`/`tailscale` call. Killing them on the host would take a fake `netmgr` and
`tailscale` behind `run` and `join` (the old G6 seam), which is a code change and out of scope here.

Not verified on a board: all 40 device-only rows, and the behaviour of the supervisor on a Pi or LicheeRV.
