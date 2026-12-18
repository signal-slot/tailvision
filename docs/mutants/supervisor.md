# Mutation testing: `src/supervisor.rs`

Track B+ of plan #545. Nothing was changed except this file. The file is owned by open plan **#536**.

## Command and version

```
cargo install --locked cargo-mutants --root "$CONNECTED_DEPS_DIR/cargo-tools"   # cargo-mutants 27.1.0
export CARGO_TARGET_DIR=$TMPDIR/target
cargo-mutants mutants --file src/supervisor.rs --timeout 60 --build-timeout 600 -j2 \
    -- --bin tailvision -- --skip screen::
```

Host x86_64 Linux, rustc/cargo 1.100.1. The mutant tests ran as `cargo test --bin tailvision -- --skip screen::`.

Why the test run is narrowed. On this machine an unmutated `cargo test` is not green, and cargo-mutants refuses to start from a red baseline.
- The `screen::` tests (6) panic because `tests/fixtures/*.jpg` is missing from this clone.
- The image-build integration tests (`pi_build_image`, `image_lichee_*`) fail in the sandbox.

Only the unit tests of the binary can reach `supervisor.rs`. `grep` finds no use of it in `tests/`, except `pi_build_image.rs`, which only matches the word in a shell script. The integration tests therefore cannot kill any mutant here. The `screen::` tests do not touch it either. Unit tests run: 220 pass.

## Totals

| Outcome | Count |
|---|---|
| Mutants generated | 65 |
| Caught | 12 |
| **Missed** | **46** |
| Unviable (do not compile) | 7 |
| Timeout | 0 |

No mutant timed out, and no hang appeared under mutation. The timing tests only use pure functions (`offline_decision`, `grace_start`). Everything that sleeps (`join`, `go_online`, `run`) is untested, so it is not reached. Caught mutants are 11 of the 12 in the pure functions `is_automatic_name`, `unit_suffix`, `offline_decision`, plus `wait_for` and `go_online:256`. Coverage of the state machine's real driver, `run`, is zero.

Summary by classification of the 46 missed mutants:

| Class | Count |
|---|---|
| Real gap, testable on host today | 16 |
| Real gap, needs a test `App` first | 4 |
| Device-only (shells out to nmcli, hostnamectl, tailscale; or the endless loop `run`; testable only after seam G6) | 22 |
| Equivalent (only changes a log line) | 4 |

## Missed mutants

Line numbers refer to `src/supervisor.rs` at `b1dd22d`. "Gap #n" refers to the sketches below.

| # | Line | Mutant | Class | Reason |
|---|---|---|---|---|
| 1 | 52 | `NetState::set_error` -> `()` | Real gap (G1) | Pure: stores into `last_error`; no test calls it. |
| 2 | 57 | `rescan` -> `Ok(vec![])` | Device-only | Calls `netmgr::scan` (nmcli). Needs a seam to test the cache write. |
| 3 | 63 | `raise_hotspot` -> `()` | Device-only | `radio_on`, `hotspot_up`, hostname via nmcli/hostnamectl. |
| 4 | 83 | `unit_suffix` -> `None` | Real gap (G2) | Pure given a readable `/sys/class/net/<if>/address`; host has `lo`. |
| 5 | 83 | `unit_suffix` -> `Some(String::new())` | Real gap (G2) | same |
| 6 | 83 | `unit_suffix` -> `Some("xyzzy".into())` | Real gap (G2) | same |
| 7 | 116 | `ensure_unique_hostname` -> `()` | Device-only (seam: G6) | Reads and sets the hostname through `hostnamectl`. |
| 8 | 119 | delete `!` in `ensure_unique_hostname` | Device-only (seam: G6) | same; the decision is inline, not a function. |
| 9 | 126 | `==` -> `!=` (`name == host`) | Device-only (seam: G6) | same |
| 10 | 135 | `!=` -> `==` (`host != PRODUCT_NAME`) | Device-only (seam: G6) | same |
| 11 | 136 | `&&` -> `\|\|` (rename the Tailscale node) | Device-only (seam: G6) | same |
| 12 | 146 | `hotspot_ssid` -> `String::new()` | Real gap (G3) | Pure given `unit_suffix`; no test. |
| 13 | 146 | `hotspot_ssid` -> `"xyzzy".into()` | Real gap (G3) | same |
| 14 | 147 | `&&` -> `\|\|` in `hotspot_ssid` | Real gap (G3) | same |
| 15 | 146 | `==` -> `!=` in `hotspot_ssid` | Real gap (G3) | same |
| 16 | 159 | `join` -> `()` | Device-only | Sleeps 1.5 s, `netmgr::connect`, `tailscale::status`, up to 60 s of waits. |
| 17 | 164 | delete field `ssid` in `Provisioning {..}` | Device-only | Inside `join`; the ssid shown on the setup page. Seam G6. |
| 18 | 227 | `stay_online` -> `()` | Real gap, needs a seam (G4) | Pure state writes on `App.net`; needs a test `App` (`web.rs::tests::test_app` exists, private to web). |
| 19 | 241 | `go_online` -> `()` | Device-only | Same effects as `join`. |
| 20 | 256 | `&&` -> `\|\|` in `go_online` | Device-only | Tailscale status plus login `view()`. |
| 21 | 256 | delete second `!` (`!login.view().running`) | Device-only | same |
| 22 | 290 | `cancel_provisioning` -> `()` | Real gap, needs a seam (G4) | One line of state; needs a test `App`. |
| 23 | 298 | `wait_for` -> `true` | Real gap (G5) | Generic over a closure; pure. |
| 24 | 298 | `wait_for` -> `false` | Real gap (G5) | same |
| 25 | 303 | `>=` -> `<` in `wait_for` | Real gap (G5) | same |
| 26 | 315 | `wait_for_some` -> `None` | Real gap (G5) | Generic; pure. |
| 27 | 315 | `+` -> `-` in `wait_for_some` | Real gap (G5) | The deadline is built in the past; an immediate hit still passes, a hit on the 2nd poll does not. |
| 28 | 320 | `>=` -> `<` in `wait_for_some` | Real gap (G5) | same |
| 29 | 337 | `write_status` -> `()` | Real gap, needs a seam (G4) | Writes `app.cli.status_file`; `netmgr::hostname` failing is tolerated (`unwrap_or_default`), so it can run on the host with a test `App`. |
| 30 | 356 | `!=` -> `==` (rewrite only on change) | Real gap, needs a seam (G4) | same |
| 31 | 366 | `chrono_like_now` -> `String::new()` | Real gap (G7) | `/proc/uptime` exists on the host. |
| 32 | 366 | `chrono_like_now` -> `"xyzzy".into()` | Real gap (G7) | same |
| 33 | 377 | `run` -> `()` | Device-only | The endless supervisor loop; the function is cargo-mutants' "do nothing". |
| 34 | 392 | match guard `!no_led` -> `true` | Equivalent | The guard only chooses between `info!` log lines. |
| 35 | 392 | match guard `!no_led` -> `false` | Equivalent | same (falls into the `None => {}` arm: only a log line is lost) |
| 36 | 392 | delete `!` in the guard | Equivalent | same |
| 37 | 416 | `&&` -> `\|\|` (leftover hotspot restart) | Device-only (seam: G6) | Inline in `run`; restarts the hotspot through nmcli. |
| 38 | 443 | `&&` -> `\|\|` (first) | Device-only (seam: G6) | Scan-cache warm-up: triggers an nmcli scan. |
| 39 | 443 | `&&` -> `\|\|` (second) | Device-only (seam: G6) | same |
| 40 | 443 | delete first `!` (`!online`) | Device-only (seam: G6) | same |
| 41 | 443 | delete second `!` (`!hotspot_up`) | Device-only (seam: G6) | same |
| 42 | 452 | delete `!` in `if !ts.is_running()` | Device-only (seam: G6) | Decides whether the stored Tailscale auth key is applied (`up_with_key` shells out). |
| 43 | 489 | `+` -> `-` (`now + 60 s` deadline) | Device-only (seam: G6) | The saved-network retry loop in `run`: with the deadline in the past the loop never runs and the hotspot is raised at once. |
| 44 | 491 | `<` -> `==` in `while now < deadline` | Device-only (seam: G6) | same |
| 45 | 491 | `<` -> `>` | Device-only (seam: G6) | same |
| 46 | 491 | `<` -> `<=` | Equivalent | `Instant::now() <= deadline` differs from `<` only on the exact nanosecond tie. |

Count check: real gap on host = rows 1, 4-6, 12-15, 23-28, 31-32 (16); real gap with seam = rows 18, 22, 29, 30 (4); equivalent = rows 34-36, 46 (4); device-only = the other 22. Total 46.

Unviable (not compiled, not counted as missed): `rescan` -> `Ok(vec![Default::default()])`, `wait_for` `+` -> `*`, `wait_for_some` -> `Some(Default::default())`, `wait_for_some` `+` -> `*`, `run` `+` -> `*`, `grace_start` -> `Default::default()`, `offline_decision` -> `Default::default()`.

Not mutated, already well covered: `is_automatic_name`, `offline_decision`, `grace_start` (all their viable mutants were caught or unviable).

## Test sketches for the real gaps

All can go in `supervisor.rs`'s `mod tests`; they need no board and no network.

**G1: `set_error` (row 1).**
```rust
#[tokio::test]
async fn set_error_stores_the_text() {
    let n = NetState::default();
    n.set_error("boom").await;
    assert_eq!(n.last_error.lock().await.as_deref(), Some("boom"));
}
```

**G2: `unit_suffix` (rows 4-6).** The loopback interface has a 12-digit all-zero MAC, which is a valid fixed input on any Linux host.
```rust
#[test]
fn unit_suffix_is_the_last_four_mac_digits() {
    assert_eq!(unit_suffix("lo").as_deref(), Some("0000"));
    assert_eq!(unit_suffix("no-such-iface0"), None);
}
```
This kills `None`, `Some("")` and `Some("xyzzy")`. To pin the slice `[8..]` too (a different suffix), prefer a version that takes the MAC text, e.g. an extracted `suffix_of(mac: &str)` tested with `"AA:bb:cc:dd:91:0F"` -> `Some("910f")`. This also pins lower-casing and the 12-digit check (`"aa:bb"` -> `None`).

**G3: `hotspot_ssid` (rows 12-15).**
```rust
#[test]
fn hotspot_ssid_follows_the_hostname() {
    // The default name falls back to the MAC suffix; a chosen or per-unit name is used as is.
    assert_eq!(hotspot_ssid("tailvision", "lo"), "tailvision-0000-setup");
    assert_eq!(hotspot_ssid("tailvision", "no-such-iface0"), "tailvision-setup");
    assert_eq!(hotspot_ssid("tailvision-910f", "lo"), "tailvision-910f-setup");
    assert_eq!(hotspot_ssid("bench-cam", "lo"), "bench-cam-setup");
}
```
Case 1 kills the constants and `==` -> `!=`; case 2 kills `&&` -> `||`; cases 3 and 4 kill `&&` -> `||` and `==` -> `!=` from the other side.

**G4: state-only functions on `App` (rows 18, 22, 29, 30).** Needs an `App` in tests (`web.rs::tests::test_app` is the existing builder; it would have to become `pub(crate)` or move to a shared test helper, which is a code change for #536/web's owner).
```rust
#[tokio::test]
async fn cancel_provisioning_drops_the_result() {
    let app = test_app(...);
    *app.net.provisioning.lock().await = Some(Provisioning::default());
    cancel_provisioning(&app).await;
    assert!(app.net.provisioning.lock().await.is_none());
}
#[tokio::test]
async fn stay_online_marks_tailscale_running_and_releases_the_loop() {
    let app = test_app(...);
    app.net.switching.store(true, Ordering::SeqCst);
    *app.net.hotspot_since.lock().await = Some(Instant::now());
    stay_online(&app, Provisioning::default()).await;
    assert!(app.net.provisioning.lock().await.as_ref().unwrap().tailscale_running);
    assert!(app.net.hotspot_since.lock().await.is_none());
    assert!(!app.net.switching.load(Ordering::SeqCst));
}
#[tokio::test]
async fn write_status_rewrites_only_on_change() {
    // cli.status_file = tempdir/status.txt
    let (mut last, wifi, ts) = (String::new(), WifiStatus::default(), Status::default());
    write_status(&app, &mut last, &wifi, false, &ts).await;
    let first = std::fs::read_to_string(&path).unwrap();       // kills `-> ()`
    assert!(first.contains("online: false") && !last.is_empty());
    std::fs::remove_file(&path).unwrap();
    write_status(&app, &mut last, &wifi, false, &ts).await;
    assert!(!path.exists());                                    // unchanged text: no rewrite (kills `!=` -> `==`)
    write_status(&app, &mut last, &wifi, true, &ts).await;
    assert!(path.exists());
}
```
An empty `status_file` must also write nothing.

**G5: `wait_for` / `wait_for_some` (rows 23-28).** Use `#[tokio::test(start_paused = true)]` so the 3 s sleeps cost nothing. (`std::time::Instant` is not paused, so the deadline is real time; use a long limit when a hit is expected and `Duration::ZERO` for a miss.)
```rust
#[tokio::test(start_paused = true)]
async fn wait_for_polls_until_true_and_then_gives_up() {
    let n = AtomicUsize::new(0);
    // true on the 2nd poll, long limit: must return true (kills `-> false`, `>=` -> `<`)
    assert!(wait_for(Duration::from_secs(60), || async { n.fetch_add(1, SeqCst) >= 1 }).await);
    assert_eq!(n.load(SeqCst), 2);
    // never true, zero limit: must return false after one poll (kills `-> true`)
    assert!(!wait_for(Duration::ZERO, || async { false }).await);
}
#[tokio::test(start_paused = true)]
async fn wait_for_some_returns_the_first_hit_and_times_out() {
    let n = AtomicUsize::new(0);
    let got = wait_for_some(Duration::from_secs(60), || async {
        (n.fetch_add(1, SeqCst) >= 1).then_some(7)
    }).await;
    assert_eq!(got, Some(7));   // kills `-> None`, `+` -> `-` (deadline in the past), `>=` -> `<`
    assert_eq!(wait_for_some::<u8, _, _>(Duration::ZERO, || async { None }).await, None);
}
```

**G7: `chrono_like_now` (rows 31-32).**
```rust
#[test]
#[cfg(target_os = "linux")]
fn uptime_stamp_has_the_documented_shape() {
    let s = chrono_like_now();
    assert!(s.ends_with("s after boot"), "{s}");
    assert!(s.trim_end_matches("s after boot").parse::<f64>().is_ok());
}
```

### Device-only and equivalent rows

- **Rows 2-3, 7-11, 16-17, 19-21, 33, 37-45** all sit behind `netmgr::*` / `tailscale::*` calls (nmcli, hostnamectl, `tailscale`) or in the endless `run` loop. A host test cannot reach them without a seam. No sketch is given for each; **G6** is the single recommendation: pass the `netmgr`/`tailscale` operations in as a trait object or as closures (as `wait_for` already does with its `check` closure) and pull the pure decisions out of `run` and `ensure_unique_hostname`. The decisions that would become testable are:
  - the host-rename plan (`is_automatic_name` -> suffix -> `name == host` -> rename the Tailscale node only if `host != PRODUCT_NAME`; rows 8-11);
  - "apply the stored auth key?" (`online && !ts.is_running()`; row 42);
  - "leftover hotspot?" and "warm the scan cache?" (rows 37-41);
  - the retry-loop deadline (rows 43-45): pass the clock or the limit in.

  A failing test is then e.g. `assert_eq!(plan_rename("tailvision-0000", "0a3c"), Rename { to: "tailvision-0a3c", rename_tailscale: true })`, and `assert_eq!(plan_rename("tailvision", "0a3c").rename_tailscale, false)`.
- **Rows 34-36** are equivalent: the `Some(_)` / `None if !no_led` arms only emit `tracing::info!`, so the match guard has no observable effect other than a log line. Row 46 is equivalent up to a one-nanosecond tie.
- Rows 38-41 and 37 do change behaviour (an extra nmcli scan or restart), but only against a real `netmgr`.

## Handoff

- **Owner: plan #536** (owns `src/supervisor.rs`). The cheap, no-seam wins are G1, G2, G3, G5 and G7: 16 mutants, tests only, about 40 lines in `mod tests`. They need nothing but the repo.
- G4 needs a reusable test `App` (today `web.rs::tests::test_app` is private) and G6 needs a small refactor (trait or closures for `netmgr`/`tailscale`, plus a pure `plan_rename` and a pure "what to do this tick" function). Both change code, so they belong to #536 and are not done here.
- `run` has no test at all. `offline_decision` and `grace_start` are well tested; the remaining risk is in what `run` does with their results.
- `netmgr.rs` is owned by #528 and `netmgr/wpa.rs` by #536; a fake `netmgr` introduced for G6 would be shared with them, so coordinate the seam with #528.
- Mutation runs for this file need a green baseline: the `screen::` fixtures (`tests/fixtures/*.jpg`) are missing from this clone and the integration tests that build images fail in the sandbox. Without `-- --bin tailvision -- --skip screen::` cargo-mutants stops with "cargo test failed in an unmutated tree". This is not a supervisor problem but it affects every Track B item.
