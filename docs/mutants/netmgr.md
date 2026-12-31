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

Full report for the plan: [docs/mutation-4.md](../mutation-4.md) (written by a later item of plan #604).
Nothing ran on a board; this is a host-only measurement. `src/netmgr/wpa.rs` was not mutated
(it belongs to plan #591).

Where and how: measured by this item (docs-mjpeg-netmgr) at `dec4768` (main), x86_64 host,
no `nmcli` installed, run as a non-root user, cargo-mutants 27.1.0. Command:

```sh
CARGO_PROFILE_DEV_DEBUG=0 CARGO_TARGET_DIR="$TMPDIR/tgt-netmgr" \
  cargo mutants -f src/netmgr.rs -j 1 -C --bin=tailvision -- --bin tailvision netmgr::
```

(with `$CONNECTED_DEPS_DIR/cm/bin` on `PATH`). The test scope is the `netmgr::` unit tests of
the binary. Wall time 50 min, auto timeout 25 s. Nothing is excluded this time. `set_hostname`
and `write_local_dns` are now safe to mutate: the hostname check is the pure `valid_hostname`,
the unit tests run the NM path in a child process with a PATH shim for `nmcli` and the other
commands, and the DNS file path comes from the shim's environment variable (`local_dns_conf()`),
not `/etc`.

| | generated | tested | caught | missed | timeout | unviable | score |
|---|------:|------:|-------:|-------:|--------:|---------:|------:|
| before (b1dd22d, above; `set_hostname`, `write_local_dns` excluded) | 89 | 89 | 59 | 29 | 0 | 1 | 59 / 88 = 67 % |
| after (dec4768, nothing excluded) | 181 | 181 | 170 | 4 | 0 | 7 | 170 / 174 = 97.7 % |

The plan's earlier `measure-mjpeg-netmgr` item reported 144 mutants (140 caught, 2 missed,
2 unviable) at an older tip. `src/netmgr.rs` has changed since then (b8a19cc, f59eaa1, 422c918,
71b482c: profile UUIDs, the hotspot interface, `set_country`), so the numbers above replace
those numbers.

What changed:

* All 29 old missed mutants are caught. Their functions now call pure parsers and builders
  (`parse_wifi_status`, `parse_ip4`, `parse_any_online`, `parse_scan`, `parse_saved`,
  `parse_profiles`, `connect_args`, `hotspot_args`, `needs_psk_pin`, `has_connection`,
  `valid_hostname`, `local_dns_text`), and these have unit tests. The `nm()` dispatch and the
  command-running bodies (`delete !` on `if !nm()`, `ensure_usb_ethernet`, `pin_psk_only`, ...)
  are caught by the child-process tests with the PATH shim (sketch D above).
* C1: `internet_reachable` now calls `internet_reachable_at(addr, timeout)` (renamed from `reachable`), and both of its mutants
  (`-> true`, `-> false`) are caught by tests against a local `TcpListener` and a closed port
  (`netmgr-reach` item, a94aaaa).
* The 7 unviable mutants are `-> vec![Default::default()]` / `Ok(vec![Default::default()])` in
  `parse_scan`, `parse_profiles` and `scan` (`AccessPoint` and `Profile` have no `Default`),
  and four `MutexGuard` constructions in `lock`. None of them compiles, so none is a finding.

Line numbers above are from b1dd22d; the survivors are matched by function (lines at dec4768
in brackets).

| function | mutation | verdict | reason |
|---|---|---|---|
| `format_uuid` | `\|` -> `^` in `b[6] = (b[6] & 0x0f) \| 0x40` (224:26) | equivalent | `b[6] & 0x0f` always has bit 6 (0x40) clear, so OR-ing and XOR-ing 0x40 give the same byte for every input. |
| `format_uuid` | `\|` -> `^` in `b[8] = (b[8] & 0x3f) \| 0x80` (225:26) | equivalent | `b[8] & 0x3f` always has bit 7 (0x80) clear, so OR and XOR with 0x80 agree for every input. |
| `internet_reachable` | replace body with `true` (632:5) | device/network-only | a one-line wrapper that passes the fixed target `("login.tailscale.com", 443)` and a 6 s timeout to `internet_reachable_at`, whose logic is covered (both its mutants are caught). A test of the wrapper itself would need DNS and outbound Internet access from the test host, so it is deliberately not called. It can be checked on a unit with and without an uplink. Closing it on the host would need a seam for the target address (see the handoff of the `netmgr-reach` item). |
| `internet_reachable` | replace body with `false` (632:5) | device/network-only | same wrapper and same reason as the row above. |

## Re-measured after nm-profile-guard (plan #613, netmgr-mutants)

Measured at `26ad393` (main, after the `nm-profile-guard` change), x86_64 host, no `nmcli`
installed, non-root user. Nothing ran on a device or against a real NetworkManager.
`src/netmgr/wpa.rs` was not mutated (held by plans #591 and #609): `--list` shows all 181
mutants in `src/netmgr.rs`.

### Commands

```sh
cargo install --locked cargo-mutants --root "$CONNECTED_DEPS_DIR/cargo-mutants"   # cargo-mutants 27.1.0
export PATH="$CONNECTED_DEPS_DIR/cargo-mutants/bin:$PATH"
export TMPDIR="$PWD/target/mutants-tmp"      # cargo-mutants' build copies stay under target/

# before: the whole file
CARGO_PROFILE_DEV_DEBUG=0 cargo mutants --file src/netmgr.rs -j 3 \
    --output target/mutants-before -- --bin tailvision -- netmgr::

# after: the changed function plus every mutant that was not a clean result before
CARGO_PROFILE_DEV_DEBUG=0 cargo mutants --file src/netmgr.rs \
    --re 'internet_reachable|nmcli_owned|wifi_uuids' -j 1 \
    --output target/mutants-after -- --bin tailvision -- netmgr::
```

* cargo-mutants **27.1.0**, cargo / rustc 1.100.1. Test scope: the `netmgr::` unit tests of the
  binary, which include the PATH-shim child-process tests for the NM path. Auto timeout 20 s.
* Before run: 39 min wall time at `-j 3`. After run: 13 mutants, 3 min at `-j 1`.
* **Two "unviable" results in the before run were false.** `nmcli_owned -> Ok("xyzzy".into())`
  and `wifi_uuids -> Ok(vec![String::new()])` did not fail to compile. Their build was
  OOM-killed (`signal: 9, SIGKILL` while compiling `tests/fuzz_regressions.rs`; the host has
  7 GB and `-j 3` runs three builds at once). The `-j 1` after run re-tested both, and both are
  **caught**. Run at `-j 1` or `-j 2` on a host this small, and check
  `mutants.out/log/*` for `SIGKILL` before you trust an "unviable" result.

### Counts

| | generated | caught | missed | unviable | timeout | score |
|---|------:|------:|------:|------:|------:|------:|
| before (26ad393, full run) | 181 | 168 | 4 | 9 (2 of them really OOM-killed) | 0 | 168 / 172 = 97.7 % |
| after (this change) | 181 | 172 | 2 | 7 | 0 | 172 / 174 = 98.9 % |

How the after row is made: the full before run, with the 13 mutants of the after run replaced
by their new results (13 / 13 caught). The 13 cover `internet_reachable`, which is the only
non-test code that changed, and the two OOM-killed mutants. The other non-test code is the
same, and tests were only added, so the 159 mutants outside the 13 keep their before results.
The whole file was not run a second time: the item was asked to wrap up.

### The profile guard

Every mutant in the functions behind the guard is caught: `wifi_uuids_in` 5/5, `wifi_uuids`
3/3 (one of them the false unviable above), `forget` 2/2, `connect` 2/2, `delete_uuid` 1/1,
`parse_profiles` 4/4 plus 1 truly unviable, `connect_args` 4/4, `new_uuid` 2/2.
`format_uuid` has 8/10 caught; its 2 survivors are equivalent (table below).
cargo-mutants does not mutate `connect`'s control flow (the `if let Err` arms and the loop
that deletes the old UUIDs). Those parts are pinned by the shim tests
`shim_connect_keeps_the_old_profile_until_the_new_one_is_up` (a failed `con up` deletes only
the new UUID and keeps the saved profile), `shim_forget_deletes_only_wifi_profiles_by_uuid`
and `shim_connect_and_forget_refuse_reserved_and_non_wifi_names`.
The "forget only a network that was not saved before" decision (`attempt_join`) is in
`src/supervisor.rs` and is not in this file's scope (item supervisor-console-mutants).

### Survivors

| function | mutation (line at 26ad393) | before | after | class | reason |
|---|---|---|---|---|---|
| `format_uuid` | `\|` -> `^` in `(b[6] & 0x0f) \| 0x40` (224:26) | missed | missed | equivalent | `b[6] & 0x0f` always has bit 0x40 clear, so OR and XOR with 0x40 give the same byte for every input. |
| `format_uuid` | `\|` -> `^` in `(b[8] & 0x3f) \| 0x80` (225:26) | missed | missed | equivalent | `b[8] & 0x3f` always has bit 0x80 clear, so OR and XOR agree for every input. |
| `internet_reachable` | replace body with `true` (632:5) | missed | **caught** | was a real gap | New test seam: under `cfg(test)` a thread-local `TEST_INTERNET_TARGET` points the wrapper at a local socket. `internet_reachable_follows_the_target_socket` expects `true` for a listening socket and `false` once the socket is closed. |
| `internet_reachable` | replace body with `false` (632:5) | missed | **caught** | was a real gap | Same test. `internet_target_is_the_tailscale_login_server` also pins the real target `("login.tailscale.com", 443)`, which is now the `INTERNET_TARGET` const. |

No survivor needs a real NetworkManager. The NM-dependent bodies are reached through the
PATH shim for `nmcli`, so their mutants are caught on the host.

The 7 true unviable mutants are `vec![Default::default()]` in `parse_scan`, `parse_profiles`
and `scan` (`AccessPoint` and `Profile` have no `Default`) and the four `MutexGuard`
constructions in `lock`. None of them compiles.

### Seam added (src/netmgr.rs only)

`internet_reachable` now connects to the `INTERNET_TARGET` const (same host, port and 6 s
timeout as before). In test builds only, it first checks a thread-local override
(`TEST_INTERNET_TARGET`). The override is compiled out of non-test builds, so release
behaviour does not change.
