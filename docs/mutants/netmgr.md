# Mutation testing: `src/netmgr.rs`

Owner of the file: open plan **#528** (`src/netmgr/wpa.rs` is #536 and is covered by its own report).
Measured on x86_64 Linux, no device, changing no code.

## Command

```
cargo install --locked cargo-mutants --root "$CONNECTED_DEPS_DIR/cargo-tools"   # cargo-mutants 27.1.0
cargo mutants --file src/netmgr.rs --exclude-re 'set_hostname|write_local_dns' \
    -d . -j4 --output "$TMPDIR/mut" -- -- --skip screen::
```

* cargo-mutants **27.1.0**, cargo 1.100.1, default per-mutant test timeout (auto, 162 s).
* The test command is the project's full `cargo test` (unit tests in the bin plus every
  `tests/*.rs`), except `--skip screen::`: those unit tests need over a minute each, never reach
  `netmgr.rs`, and only made the run 5x slower. Baseline: all green (231 unit tests + integration).
* **Excluded for safety (2 functions, not mutated):**
  * `set_hostname`: a mutant that weakens its validation lets the test (or the HTTP test) reach
    `hostnamectl set-hostname` / `wpa::set_hostname`, which rewrites the real hostname and `/etc`.
  * `write_local_dns`: writes `/etc/NetworkManager/dnsmasq-shared.d/tailvision.conf` (or the
    wpa path's `/etc` files) with no injectable path.
  They are classified by hand in "Not mutated" below.
* Real nmcli: `nmcli` is not installed on the run host, so `nm()` is `false` and no mutant could run
  real `nmcli`. The only mutants that flip that dispatch (`nm -> true`, `delete !` on `if !nm()`)
  would, on a host that does have NetworkManager, execute `nmcli`/`busctl`/`rfkill`
  against the real network, and only if a test called those functions. **None does**, which is the
  main finding below. `internet_reachable` opens a real TCP connection to `login.tailscale.com:443`
  and is also never called by a test.
* An earlier attempt with a shared `CARGO_TARGET_DIR` and `-j4` was discarded: parallel mutants share
  mtimes and cargo did not rebuild, giving false "missed" results. The numbers here use cargo-mutants'
  own per-job build directories.

## Totals

| generated | excluded (`set_hostname`, `write_local_dns`) | tested | caught | missed | unviable | timeout |
|---|---|---|---|---|---|---|
| 89 | 2 functions, not in the 89 | 89 | 59 | 29 | 1 | 0 |

(The 29 missed mutants are the rows of the table below; the caught ones are in `split_terse`, `WifiStatus::is_hotspot`, `nmcli`'s status/stderr handling and the other lines the 5 unit tests pin down.)

Result: score 59 / 88 viable = **67 %**, but the whole gap is one theme: every function that
talks to NetworkManager (`wifi_status`, `any_online`, `scan`, `saved_networks`, `connect`,
`hotspot_up`, `ensure_usb_ethernet`, ...) has **no test at all**. The parsing and decision logic
inside them is pure but is inlined in `async fn`s that call `nmcli()` directly, so it cannot be
reached without a fake `nmcli`. `split_terse` is thoroughly tested (every mutant in it was caught).

Classes: **GAP** = real test gap (pure logic a test could pin); **DEVICE** = needs NetworkManager,
`busctl`, rfkill or the network, only meaningful on a Pi (a PATH shim could also reach it, see
sketches); **EQUIV** = equivalent mutant.

## Missed mutants

| # | line | mutant | class | reason |
|---|---|---|---|---|
| 1 | 16 | `nm -> bool with true` | DEVICE | host without `nmcli` must take the wpa path; nothing calls a dispatching function, and `nm()` is a `OnceLock` so a shim needs a child process (sketch D) |
| 2 | 81 | `wifi_status -> Ok(Default::default())` | GAP | the nmcli status parsing (A1) |
| 3 | 91 | `>= with <` in `wifi_status` (`f.len() >= 4`) | GAP | A1: a short line must be ignored, a full line parsed |
| 4 | 110 | `any_online -> Ok(false)` | GAP | A2 |
| 5 | 117 | `!= with ==` in `any_online` (`f[1] != "loopback"`) | GAP | A2: a connected loopback/tun device must not count as online |
| 6 | 117 | `&& with \|\|` in `any_online` (loopback clause) | GAP | A2 |
| 7 | 118 | `&& with \|\|` in `any_online` (tun clause) | GAP | A2 |
| 8 | 127 | `scan -> Ok(vec![])` | GAP | A3 |
| 9 | 127 | `delete !` in `scan` (`if !nm()`) | DEVICE | dispatch to wpa vs nmcli (sketch D) |
| 10 | 146 | `\|\| with &&` in `scan` (`f.len() < 3 \|\| f[0].is_empty()`) | GAP | A3: hidden SSID and short lines skipped. The existing test only asserts on `split_terse`, not on `scan`'s own filter |
| 11 | 146 | `< with <=` in `scan` (`existing.signal < ap.signal`) | GAP | A3: with an equal signal the later duplicate would replace the first (security string may differ); low impact but unpinned |
| 12 | 154 | `== with !=` in `scan` (`a.ssid == ap.ssid`) | GAP | A3: duplicate SSIDs (several BSSIDs) must collapse to the strongest |
| 13 | 166 | `saved_networks -> Ok(vec![])` | GAP | A4 |
| 14 | 166 | `delete !` in `saved_networks` | DEVICE | dispatch (sketch D) |
| 15 | 173 | `&& with \|\|` in `saved_networks` filter | GAP | A4 |
| 16 | 173 | `== with !=` in `saved_networks` (`f[1] == "802-11-wireless"`) | GAP | A4: only wireless profiles listed |
| 17 | 179 | `delete !` in `forget` | DEVICE | dispatch; `nmcli con delete` on a real profile |
| 18 | 207 | `delete !` in `connect` (`if !psk.is_empty()`) | GAP | the argument list (open vs WPA-PSK) is built inline; needs a pure `connect_args()` or an nmcli shim recording argv (B1) |
| 19 | 276 | `delete !` in `hotspot_up` (`if !psk.is_empty()`: `pin_psk_only`) | GAP | same: hotspot must call `pin_psk_only` only with a password (B2) |
| 20 | 293 | `pin_psk_only -> ()` | DEVICE | drives `busctl` against wpa_supplicant's D-Bus; only checkable on a Pi (or with a busctl shim recording calls) |
| 21 | 395 | `delete !` in `activate` | DEVICE | dispatch |
| 22 | 405 | `internet_reachable -> false` | DEVICE | real TCP connect to `login.tailscale.com:443`; a test would need the host network, so deliberately not exercised (could be made injectable: address as a parameter, then test with a loopback listener, C1) |
| 23 | 414 | `delete !` in `hotspot_down` | DEVICE | dispatch |
| 24 | 424 | `delete !` in `set_country` | DEVICE | dispatch; the nmcli branch runs `raspi-config`/`iw reg set` |
| 25 | 462 | `ensure_usb_ethernet -> ()` | DEVICE | whole body is nmcli calls; with an nmcli shim it is testable (B3) |
| 26 | 462 | `delete !` in `ensure_usb_ethernet` | DEVICE | dispatch |
| 27 | 468 | `delete !` in `ensure_usb_ethernet` (`!existing...any`) | GAP | idempotence: the connection must be added only when absent (B3) |
| 28 | 468 | `== with !=` in `ensure_usb_ethernet` (`l == USB_CONNECTION`) | GAP | same (B3) |
| 29 | 506 | `hostname -> Ok(String::new())` | GAP | trivial: `hostname().await` must be non-empty on any host (C2) |

Unviable (does not compile, not a finding): line 127 `scan -> Ok(vec![Default::default()])`
(`AccessPoint` has no `Default`).

No equivalent mutants were found among the missed ones; #11 (`<` to `<=`) is the closest
(only differs when two entries share SSID *and* signal but differ in security), and is kept as a
low-priority gap because it is observable.

### Not mutated (excluded for safety) and what a test needs

* `set_hostname`: validation (`valid`) is only tested for *rejections* (8 bad names in
  `set_hostname_rejects_invalid_names`). **No test accepts a valid name** or checks the 63/64 boundary
  from the accepting side, so mutants such as `<= 63 -> < 63`, `&& -> ||` between clauses that only
  *widen* acceptance are probably caught only partly, and the ones that narrow it (e.g. `63 -> 62`,
  rejecting a good name) would survive. Fix: extract `fn valid_hostname(&str) -> bool` and test it
  directly (sketch C3); that also makes the function mutable without risk.
* `write_local_dns`: text generation (`interface-name=<name>,wlan0` for the own name,
  `<name>.local` and every `CAPTIVE_PROBE_HOSTS`) is untested; the path is a `const`. Fix: split
  `local_dns_text(hostname) -> String` and have the writer take the path (sketch C4).

## Failing-test sketches for the real gaps

The common cause is that logic sits in functions that shell out. Two ways to close it; the first
is preferred (and mutation-proof on any host):

**Preferred refactor (for #528):** pull the parsing out into pure functions on the `nmcli -t`
output string, e.g. `parse_wifi_status(out, iface, ip_out)`, `parse_scan(out)`,
`parse_saved(out)`, `any_online_from(out)`, `usb_exists(out)`, `connect_args(iface, ssid, psk)`,
`valid_hostname`, `local_dns_text`. Then each sketch is a plain `#[test]`:

**A1 (#2, #3) wifi_status parsing**
```rust
let out = "lo:loopback:unmanaged:\nwlan0:wifi:connected:Home\\:Net\nwlan0x:wifi:disconnected:Other\nshort:wifi:connected\n";
let st = parse_wifi_status(out, "wlan0");
assert_eq!(st.state, "connected");
assert_eq!(st.connection.as_deref(), Some("Home:Net"));
// a line with <4 fields never matches:
assert_eq!(parse_wifi_status("wlan0:wifi:connected\n", "wlan0").state, "missing");
// empty CONNECTION column -> None; unknown iface -> "missing"
```
and `ip`: `parse_ip("IP4.ADDRESS[1]:10.0.0.5/24\n") == Some("10.0.0.5")`.

**A2 (#4 to #7) any_online**
```rust
assert!(any_online_from("wlan0:wifi:connected:Home\n"));
assert!(!any_online_from("lo:loopback:connected:lo\n"));         // fails if the != "loopback" clause is flipped/||
assert!(!any_online_from("tun0:tun:connected:ts\n"));            // tun clause
assert!(!any_online_from("wlan0:wifi:connected:tailvision-hotspot\n"));
assert!(!any_online_from("usb0:ethernet:connected:tailvision-usb\n"));
assert!(!any_online_from("wlan0:wifi:disconnected:Home\n"));
```

**A3 (#8, #10 to #12) scan**
```rust
let out = "Home:40:WPA2\nHome:80:WPA2 WPA3\n:55:WPA2\nshort:1\nCafe:20:\nHome:80:WPA3\n";
let aps = parse_scan(out);
assert_eq!(aps.iter().map(|a| a.ssid.as_str()).collect::<Vec<_>>(), ["Home","Cafe"]);
assert_eq!(aps[0], AccessPoint{ssid:"Home".into(), signal:80, security:"WPA2 WPA3".into()}); // strongest wins; equal signal keeps first
```
(hidden SSID dropped kills #10; the duplicate collapse kills #12; the equal-signal line kills #11; non-empty result kills #8.)

**A4 (#13, #15, #16) saved_networks**
```rust
let out = "Home:802-11-wireless\ntailvision-hotspot:802-11-wireless\neth:802-3-ethernet\nBad\n";
assert_eq!(parse_saved(out), vec!["Home"]);
```

**B1 (#18) connect args**: `connect_args("wlan0","S","")` must not contain `wifi-sec.key-mgmt`;
with `"pw"` must contain `["wifi-sec.key-mgmt","wpa-psk","wifi-sec.psk","pw"]`. (Same for the hotspot
argument list, B2 #19: `hotspot_up` with an empty psk must not call `pin_psk_only`; test with a recording shim.)

**B3 (#25, #27, #28) ensure_usb_ethernet**: with `usb_exists("a\ntailvision-usb\n") == true` no `con add` is
issued; with `"a\nb\n"` it is. Without refactor: an executable `nmcli` shim script on a temp `PATH`
that appends argv to a file, run in a child process (because `nm()` is a `OnceLock`), then assert the recorded
calls (`con show`, then once `con add ... tailvision-usb`, then `con up id tailvision-usb`) and, on a second run
with the shim reporting the connection, no `con add`.

**C1 (#22) internet_reachable**: add a `internet_reachable_at(addr)` taking the target; test against a
`TcpListener::bind("127.0.0.1:0")` (true) and a closed port (false), with no external network.

**C2 (#29) hostname**: `assert!(!hostname().await.unwrap().is_empty());` (runs the harmless `hostname` command).

**C3 (not mutated: set_hostname) valid names**: `assert!(valid_hostname("tailvision-1"))`,
`assert!(valid_hostname(&"a".repeat(63)))`, `assert!(!valid_hostname(&"a".repeat(64)))`.

**C4 (not mutated: write_local_dns)**: `local_dns_text("cam")` contains `interface-name=cam,wlan0`,
`interface-name=cam.local,wlan0` and one line per `crate::web::CAPTIVE_PROBE_HOSTS` entry, in that order.

**D (#1, #9, #14, #17, #21, #23, #24, #26) dispatch `nm()` / `!nm()`**: device-only as written. To cover on
a host: child-process test with a PATH shim named `nmcli` (so `nm()` is true) versus an empty PATH
(so it is false, the wpa path); assert that `scan("wlan0")` reads the shim's output in the first case and does not
spawn it in the second. Requires `crate::libcamera::on_path` to see the temp PATH (it does; it looks at `PATH`).

## Handoff

**Owner: #528 (`src/netmgr.rs`).** After #528 has landed, add the tests above in `src/netmgr.rs`' test
module. Priorities, highest first:

1. Extract and test the pure parsers (A1 to A4) and `connect_args` / `usb_exists` (B): 17 of the 29 missed mutants.
2. `valid_hostname` accept-side tests and `local_dns_text` (C3, C4), the two functions excluded here for safety:
   re-run `cargo mutants --file src/netmgr.rs` afterwards without `--exclude-re`, once those are pure.
3. `hostname()` non-empty (C2) and an injectable `internet_reachable_at` (C1).
4. The dispatch and `pin_psk_only` mutants stay DEVICE unless a PATH-shim child-process test (D) is written; verify on a Pi.

Caveats for whoever re-runs: use `-j` with cargo-mutants' own build dirs, not a shared `CARGO_TARGET_DIR`;
skip `screen::` tests to keep a run to about 20 minutes; never run it on a host where `nmcli` is installed
without the `set_hostname`/`write_local_dns` exclusions (dispatch mutants would run real nmcli, and the
exclusions guard `/etc` and the hostname). Nothing in this report was verified on a device.

## Re-measured (plan #604, cargo-mutants 27.1.0)

Measured by plan #604's `measure-mjpeg-netmgr` item on the integration tip after `netmgr-reach`
(`internet_reachable` now delegates to `reachable(addr, timeout)`, generic over `ToSocketAddrs`)
had merged; `src/netmgr.rs` is unchanged on this docs branch's base (4f26411). Command:
`cargo-mutants mutants -f src/netmgr.rs -j 1 -C --bin=tailvision -- --bin tailvision netmgr::`.
`src/netmgr/wpa.rs` was not mutated (plan #591). I did not re-run it for this docs item; the
numbers are that item's handoff. Survivors are matched by function, not by the b1dd22d line numbers.

Note the scope differs from the first run: it ran the full `cargo test` with `set_hostname` and
`write_local_dns` excluded, this one is scoped to `netmgr::` and mutates every function.

| | mutants | caught | missed | unviable | timeout |
|---|---|---|---|---|---|
| before (b1dd22d, table above) | 89 | 59 | 29 | 1 | 0 |
| after (plan #604 tip) | 144 | 140 | 2 | 2 | 0 |

| Survivor | Function | Verdict |
|---|---|---|
| `internet_reachable` body replaced (one of the pair) | `internet_reachable` | **device/network-only**: the wrapper hardcodes `login.tailscale.com:443` and a 6 s timeout, so a test would need the real Internet. The logic is in `reachable`, whose mutants are all caught against a local `TcpListener` and a closed port. |
| `internet_reachable` body replaced (the other of the pair) | `internet_reachable` | **device/network-only**, same reason. A seam for the address (parameter or environment variable) would catch both; not added, outside this plan's scope. |

Limit of the `reachable` timeout test: it guards against hangs, not the timeout value. In a sandbox
with no route the connect fails at once and the test still passes.

Result: **140 of 144 caught, 2 missed (device/network-only), 2 unviable.** Nothing ran
on a board. Totals and verdicts for the whole plan are in [docs/mutation-4.md](../mutation-4.md).
