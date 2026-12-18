# Mutation testing of `src/netmgr/wpa.rs`

Plan #545, item mut-wpa. Host only (x86_64 Linux), no code changed. `wpa.rs`
is the LicheeRV Nano backend: wpa_supplicant/hostapd/dnsmasq control, config
generation and status parsing. It is owned by open plan #536.

This is a clean re-run of the mutation report for this item (the first
run's pull request failed only on environment checks, not on its content).
The base commit is the same (`b1dd22d`), and the fresh run reproduces the
first one mutant for mutant except for `77:60 < -> >`, which hung in the
first run and is missed here (see the notes).

## Command

```sh
cargo install --locked cargo-mutants --root "$CONNECTED_DEPS_DIR/cargo-tools"   # cargo-mutants 27.1.0
export PATH="$TMPDIR/shim:$CONNECTED_DEPS_DIR/cargo-tools/bin:$PATH"
cargo mutants --file src/netmgr/wpa.rs --output "$TMPDIR/mout" -j3 -- --bin tailvision netmgr::
```

* cargo-mutants **27.1.0**, x86_64, 8 cores, unprivileged user, run
  2026-12-18 (UTC); wall time 38 min.
* Scope of the test run: the `tailvision` bin unit tests under `netmgr::` —
  22 tests (16 in `netmgr::wpa::tests`, 6 in `netmgr::tests`); the unmutated
  baseline passes all 22. Running the whole `cargo test` per mutant would add
  ~150 s of test time (the unit suite alone takes 141 s) and no detection:
  on a host without `nmcli` `nm()` is false, so `netmgr` really does dispatch
  to the wpa backend here, but no host test ever reaches it:
  * `tests/http_surface.rs` runs the real binary, but probes `/api/state`
    only unauthenticated (403 — loopback is refused) and its MCP checks stop
    at `initialize` / `tools/list`; the eight tools are all camera ones.
    The binary is started with `--wifi-iface tvtest-nonexistent0`.
  * The binary has no subcommands. `main()` reaches `netmgr` only through
    `supervisor::ensure_unique_hostname`, which calls `set_hostname` solely
    for an automatic (`tailvision…`) hostname — this host's is not — and even
    then `set_hostname` fails at its `/boot/hostname` write (not root) before
    any of the mutated code runs.
  * `tests/pi_cli.rs` only runs the binary for `--help`/usage errors (it
    fails in `Cli::parse`), `tests/lichee_init.rs` runs the init shell script
    under `/bin/sh` against its own stub programs, `tests/setup_page.rs`
    asserts on `src/setup.html` as text and the `image_lichee_*` tests run
    the image build with a **fake** tailvision binary; none links
    `src/netmgr/wpa.rs`.
* Safety: `$TMPDIR/shim` was first on `PATH` with stub `wpa_cli`,
  `wpa_supplicant`, `hostapd`, `dnsmasq`, `udhcpc`, `ip`, `iw`, `ifconfig`,
  `killall` and `hostname`, each printing a refusal and exiting 1, so no
  mutant could drive a real daemon. Not root, so `/etc`, `/boot` and
  `/run/tailvision` writes fail as well. The full `cargo test` gate was also
  run once with the shims on `PATH` and passes (every result line ok,
  231 unit tests plus all integration targets), so the shims break nothing a
  mutant could otherwise have walked into.

## Totals

| | count |
|---|---|
| mutants generated | 239 |
| caught | 118 |
| unviable (do not compile) | 12 |
| timeouts (infinite loop, counted as detected) | 2 |
| failed (test process signalled, see below) | 1 |
| **missed** | **106** |

Missed 106 = **39 real gaps** (14 distinct gaps G1–G14), **2 equivalent**,
**65 device-only**. Excluding unviable, 227 viable mutants: 121 detected
(caught + timeouts + failed), 53 % of them; of the 106 missed, 39 are
testable on a host today or after a pure extraction.

Detected but worth noting:

* `66:5 replace pid_of -> Option<libc::pid_t> with Some(Default::default())`
  ends as **FAILED**, not as a clean assertion failure: the mutant makes
  `pid_of` return pid 0, so the stale-file test
  `stop_pidfile_removes_a_stale_file_without_signalling` has `stop_pidfile`
  call `kill(0, SIGTERM)`, which signals the whole process group and kills
  the harness before it can print a summary — its log records
  `running_hotspot_is_found_from_its_pid_file ... FAILED` (the same mutant
  breaks that test's pid asserts) and then `*** result: Signalled(15)`. It
  counts as detected, but it shows `stop_pidfile` can signal a process group
  on a wrong pid; the G2 live-process test below also pins that
  `stop_pidfile` only ever signals the pid it read.
* Timeouts: `296:27` (`i += 4` mutated to `i -= 4`) and `312:15`
  (`i += 2` mutated to `i *= 2`) in `decode_cli` — the loop index never
  advances and the test hangs. Both sit on paths the `cli_escapes` test
  reaches, so the hang is itself the detection. (The sibling mutants of the
  same kind on the *invalid-escape* branch, `300:23`, are missed: no test
  reaches that branch at all — G7.)
* `77:60 < -> >` in `stop_pidfile` was **missed** in this run but **timed
  out** — hanging a whole test run — in the earlier run of the same tree.
  Either way it is only observable with a live process behind a pid file;
  see G2.

## Classification

* **real gap**: a test on the host can kill it today (or after pulling the
  pure part out of an async/I-O function, noted in the reason).
* **equivalent**: no test can tell the mutant from the original.
* **device-only**: reachable only by running the real commands or touching
  fixed device paths (`/etc/wpa_supplicant.conf`, `/run/tailvision`, `/sys`,
  `/proc`, `/boot`); needs a command/path seam (an injected runner or base
  directory) or a board. Not testable now without changing code.

## Missed mutants

All 106 missed mutants of the run, in line order.

| # | Line | Mutant | Class | Gap | Reason |
|---|---|---|---|---|---|
| 1 | 34:5 | replace run -> Result<String> with Ok("xyzzy".into()) | real gap | G1 | `run()` itself is hermetic with `true`/`false`/`echo`; no test calls it |
| 2 | 34:5 | replace run -> Result<String> with Ok(String::new()) | real gap | G1 | `run()` itself is hermetic with `true`/`false`/`echo`; no test calls it |
| 3 | 39:8 | delete ! in run | real gap | G1 | `run()` itself is hermetic with `true`/`false`/`echo`; no test calls it |
| 4 | 50:5 | replace wpa_cli -> Result<String> with Ok(String::new()) | device-only |  | wraps `wpa_cli`; runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |
| 5 | 50:5 | replace wpa_cli -> Result<String> with Ok("xyzzy".into()) | device-only |  | wraps `wpa_cli`; runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |
| 6 | 77:41 | replace && with \|\| in stop_pidfile | real gap | G2 | no test has a live process behind a pid file |
| 7 | 77:60 | replace < with > in stop_pidfile | real gap | G2 | no test has a live process behind a pid file; `>` skips the 2 s SIGTERM grace and SIGKILLs at once (it hung a whole test run in an earlier run of this same tree, so a live-pid test is needed either way) |
| 8 | 77:60 | replace < with <= in stop_pidfile | equivalent |  | elapsed time equals exactly 2 s only on a nanosecond boundary; no observable difference |
| 9 | 77:60 | replace < with == in stop_pidfile | real gap | G2 | `==` skips the 2 s SIGTERM grace and SIGKILLs at once; only a live process shows it |
| 10 | 89:5 | replace hotspot_running -> bool with true | device-only |  | `HOSTAPD_PID` is a fixed `/run/tailvision` path |
| 11 | 89:5 | replace hotspot_running -> bool with false | device-only |  | `HOSTAPD_PID` is a fixed `/run/tailvision` path |
| 12 | 94:5 | replace ipv4 -> Option<String> with Some("xyzzy".into()) | real gap | G3 | pure `ip -o addr` text parsing trapped inside an async fn that runs `ip`; extract and test |
| 13 | 94:5 | replace ipv4 -> Option<String> with Some(String::new()) | real gap | G3 | pure `ip -o addr` text parsing trapped inside an async fn that runs `ip`; extract and test |
| 14 | 94:5 | replace ipv4 -> Option<String> with None | real gap | G3 | pure `ip -o addr` text parsing trapped inside an async fn that runs `ip`; extract and test |
| 15 | 98:28 | replace != with == in ipv4 | real gap | G3 | pure `ip -o addr` text parsing trapped inside an async fn that runs `ip`; extract and test |
| 16 | 162:35 | replace \|\| with && in decode_conf_ssid | real gap | G4 | no test of an odd-length or empty SSID value |
| 17 | 176:43 | replace && with \|\| in conf_string | real gap | G5 | no test of a quote, backslash or control character in an SSID |
| 18 | 176:55 | replace && with \|\| in conf_string | real gap | G5 | no test of a quote, backslash or control character in an SSID |
| 19 | 188:25 | replace == with != in network_block | real gap | G6 | no test of a 64-hex key, a 64-char non-hex key, or a quote/non-ASCII passphrase |
| 20 | 188:31 | replace && with \|\| in network_block | real gap | G6 | no test of a 64-hex key, a 64-char non-hex key, or a quote/non-ASCII passphrase |
| 21 | 192:58 | replace && with \|\| in network_block | real gap | G6 | no test of a 64-hex key, a 64-char non-hex key, or a quote/non-ASCII passphrase |
| 22 | 221:5 | replace read_conf -> (Vec<String>, Vec<Network>) with (vec![], vec![]) | device-only |  | hard-coded device path/state (CONF, /run/tailvision, /sys, /proc) with no seam |
| 23 | 221:5 | replace read_conf -> (Vec<String>, Vec<Network>) with (vec!["xyzzy".into()], vec![]) | device-only |  | hard-coded device path/state (CONF, /run/tailvision, /sys, /proc) with no seam |
| 24 | 221:5 | replace read_conf -> (Vec<String>, Vec<Network>) with (vec![String::new()], vec![]) | device-only |  | hard-coded device path/state (CONF, /run/tailvision, /sys, /proc) with no seam |
| 25 | 225:5 | replace write_conf -> Result<()> with Ok(()) | device-only |  | hard-coded device path/state (CONF, /run/tailvision, /sys, /proc) with no seam |
| 26 | 234:5 | replace supplicant_running -> bool with true | device-only |  | runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |
| 27 | 234:5 | replace supplicant_running -> bool with false | device-only |  | runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |
| 28 | 236:33 | replace == with != in supplicant_running | device-only |  | runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |
| 29 | 241:5 | replace start_client -> Result<()> with Ok(()) | device-only |  | runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |
| 30 | 242:8 | delete ! in start_client | device-only |  | runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |
| 31 | 252:15 | delete ! in start_client | device-only |  | runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |
| 32 | 253:34 | replace > with == in start_client | device-only |  | runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |
| 33 | 253:34 | replace > with >= in start_client | device-only |  | runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |
| 34 | 253:34 | replace > with < in start_client | device-only |  | runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |
| 35 | 276:5 | replace stop_client with () | device-only |  | runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |
| 36 | 288:31 | replace + with * in decode_cli | real gap | G7 | `decode_cli` has no test of a trailing backslash or a truncated/invalid `\x` escape |
| 37 | 288:31 | replace + with - in decode_cli | real gap | G7 | `decode_cli` has no test of a trailing backslash or a truncated/invalid `\x` escape |
| 38 | 288:35 | replace < with <= in decode_cli | real gap | G7 | `decode_cli` has no test of a trailing backslash or a truncated/invalid `\x` escape |
| 39 | 290:25 | replace match guard i + 4 <= b.len() with true in decode_cli | real gap | G7 | `decode_cli` has no test of a trailing backslash or a truncated/invalid `\x` escape |
| 40 | 300:23 | replace += with -= in decode_cli | real gap | G7 | `decode_cli` has no test of a trailing backslash or a truncated/invalid `\x` escape |
| 41 | 300:23 | replace += with *= in decode_cli | real gap | G7 | `decode_cli` has no test of a trailing backslash or a truncated/invalid `\x` escape |
| 42 | 334:5 | replace wifi_status -> Result<WifiStatus> with Ok(Default::default()) | real gap | G8 | `wifi_status` for a missing interface is hermetic (`/sys/class/net/nonexist0` does not exist); untested |
| 43 | 334:8 | delete ! in wifi_status | real gap | G8 | `wifi_status` for a missing interface is hermetic (`/sys/class/net/nonexist0` does not exist); untested |
| 44 | 336:13 | delete field state from struct WifiStatus expression in wifi_status | real gap | G8 | `wifi_status` for a missing interface is hermetic (`/sys/class/net/nonexist0` does not exist); untested |
| 45 | 349:13 | delete field state from struct WifiStatus expression in wifi_status | device-only |  | runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |
| 46 | 357:28 | replace != with == in wifi_status | device-only |  | runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |
| 47 | 360:20 | replace == with != in wifi_status | device-only |  | runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |
| 48 | 382:5 | replace carrier -> bool with true | device-only |  | reads `/sys/class/net/<iface>/carrier`; no path seam |
| 49 | 382:5 | replace carrier -> bool with false | device-only |  | reads `/sys/class/net/<iface>/carrier`; no path seam |
| 50 | 383:33 | replace == with != in carrier | device-only |  | reads `/sys/class/net/<iface>/carrier`; no path seam |
| 51 | 387:5 | replace any_online -> Result<bool> with Ok(true) | device-only |  | reads `/proc/net/route` and the hostapd pid file; `default_route_out` is tested separately |
| 52 | 387:5 | replace any_online -> Result<bool> with Ok(false) | device-only |  | reads `/proc/net/route` and the hostapd pid file; `default_route_out` is tested separately |
| 53 | 388:8 | delete ! in any_online | device-only |  | reads `/proc/net/route` and the hostapd pid file; `default_route_out` is tested separately |
| 54 | 388:27 | replace && with \|\| in any_online | device-only |  | reads `/proc/net/route` and the hostapd pid file; `default_route_out` is tested separately |
| 55 | 428:31 | replace match guard existing.signal < ap.signal with false in parse_scan_results | real gap | G9 | no test with the same SSID twice at different (or equal) signal |
| 56 | 428:47 | replace < with == in parse_scan_results | real gap | G9 | no test with the same SSID twice at different (or equal) signal |
| 57 | 428:47 | replace < with <= in parse_scan_results | real gap | G9 | no test with the same SSID twice at different (or equal) signal |
| 58 | 438:5 | replace scan -> Result<Vec<AccessPoint>> with Ok(vec![]) | device-only |  | runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |
| 59 | 446:29 | replace < with == in scan | device-only |  | runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |
| 60 | 446:29 | replace < with <= in scan | device-only |  | runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |
| 61 | 446:29 | replace < with > in scan | device-only |  | runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |
| 62 | 451:52 | replace == with != in scan | device-only |  | runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |
| 63 | 453:12 | delete ! in scan | device-only |  | runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |
| 64 | 453:28 | replace && with \|\| in scan | device-only |  | runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |
| 65 | 453:31 | delete ! in scan | device-only |  | runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |
| 66 | 461:5 | replace saved_networks -> Result<Vec<String>> with Ok(vec![String::new()]) | device-only |  | hard-coded device path/state (CONF, /run/tailvision, /sys, /proc) with no seam |
| 67 | 461:5 | replace saved_networks -> Result<Vec<String>> with Ok(vec![]) | device-only |  | hard-coded device path/state (CONF, /run/tailvision, /sys, /proc) with no seam |
| 68 | 461:5 | replace saved_networks -> Result<Vec<String>> with Ok(vec!["xyzzy".into()]) | device-only |  | hard-coded device path/state (CONF, /run/tailvision, /sys, /proc) with no seam |
| 69 | 465:5 | replace reconfigure with () | device-only |  | runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |
| 70 | 476:5 | replace forget -> Result<()> with Ok(()) | device-only |  | runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |
| 71 | 477:32 | replace != with == in forget | device-only |  | runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |
| 72 | 485:5 | replace network_id -> Result<String> with Ok("xyzzy".into()) | device-only |  | runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |
| 73 | 485:5 | replace network_id -> Result<String> with Ok(String::new()) | device-only |  | runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |
| 74 | 490:22 | replace >= with < in network_id | real gap | G10 | `list_networks` parsing is pure but sits inside `network_id`; extract and test |
| 75 | 490:27 | replace && with \|\| in network_id | real gap | G10 | `list_networks` parsing is pure but sits inside `network_id`; extract and test |
| 76 | 490:47 | replace == with != in network_id | real gap | G10 | `list_networks` parsing is pure but sits inside `network_id`; extract and test |
| 77 | 497:5 | replace bring_up -> Result<()> with Ok(()) | device-only |  | runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |
| 78 | 507:21 | replace == with != in bring_up | device-only |  | runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |
| 79 | 507:36 | replace && with \|\| in bring_up | device-only |  | runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |
| 80 | 507:64 | replace == with != in bring_up | device-only |  | runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |
| 81 | 510:30 | replace > with == in bring_up | device-only |  | runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |
| 82 | 510:30 | replace > with >= in bring_up | device-only |  | runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |
| 83 | 510:30 | replace > with < in bring_up | device-only |  | runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |
| 84 | 529:5 | replace connect -> Result<()> with Ok(()) | real gap | G11 | `connect` fails on a bad password before any I/O; hermetic, untested |
| 85 | 531:32 | replace != with == in connect | device-only |  | hard-coded device path/state (CONF, /run/tailvision, /sys, /proc) with no seam |
| 86 | 541:5 | replace activate -> Result<()> with Ok(()) | device-only |  | runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |
| 87 | 587:5 | replace start_hotspot_dnsmasq -> Result<()> with Ok(()) | device-only |  | runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |
| 88 | 596:5 | replace hotspot_up -> Result<()> with Ok(()) | device-only |  | runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |
| 89 | 614:8 | delete ! in hotspot_up | device-only |  | runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |
| 90 | 614:30 | replace \|\| with && in hotspot_up | device-only |  | runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |
| 91 | 614:33 | delete ! in hotspot_up | device-only |  | runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |
| 92 | 635:5 | replace ensure_link_local with () | device-only |  | runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |
| 93 | 665:47 | replace \| with ^ in eui64_link_local | equivalent |  | `hi << 8` and `lo as u16` occupy disjoint bits, so ` |
| 94 | 676:5 | replace hotspot_down -> Result<()> with Ok(()) | device-only |  | runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |
| 95 | 681:26 | replace \|\| with && in hotspot_down | device-only |  | runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |
| 96 | 690:5 | replace write_local_dns with () | real gap | G12 | sets the `LOCAL_NAME` static; hermetic, untested |
| 97 | 712:5 | replace ensure_usb_ethernet with () | device-only |  | runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |
| 98 | 717:16 | delete ! in ensure_usb_ethernet | real gap | G13 | pure `ifname` filtering (empty / contains `(`) inside the 30-iteration device loop; extract and test |
| 99 | 717:33 | replace && with \|\| in ensure_usb_ethernet | real gap | G13 | pure `ifname` filtering (empty / contains `(`) inside the 30-iteration device loop; extract and test |
| 100 | 717:36 | delete ! in ensure_usb_ethernet | real gap | G13 | pure `ifname` filtering (empty / contains `(`) inside the 30-iteration device loop; extract and test |
| 101 | 775:5 | replace set_hostname -> Result<()> with Ok(()) | device-only |  | writes `/boot/hostname`, `/etc/hostname`, runs `hostname` |
| 102 | 779:8 | delete ! in set_hostname | real gap | G14 | the `/etc/hosts` rewrite is pure string work behind file writes; extract and test |
| 103 | 780:16 | replace != with == in set_hostname | real gap | G14 | the `/etc/hosts` rewrite is pure string work behind file writes; extract and test |
| 104 | 787:35 | replace == with != in set_hostname | real gap | G14 | the `/etc/hosts` rewrite is pure string work behind file writes; extract and test |
| 105 | 805:5 | replace set_country with () | device-only |  | runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |
| 106 | 805:42 | delete ! in set_country | device-only |  | runs wpa_cli/ip/hostapd/dnsmasq/iw/hostname on a live board; no command seam |

## Failing-test sketches for the real gaps

All are `#[cfg(test)]` unit tests in `src/netmgr/wpa.rs`; none runs a daemon.
"Pull out" means a small pure helper has to be extracted first (the test is
written against the helper).

* **G1 `run` (34, 39)**: `run("true", &[]).await` is `Ok("")`;
  `run("echo", &["hi"]).await == Ok("hi\n")` (kills the `Ok(String::new())`
  and `Ok("xyzzy")` mutants); `run("false", &[]).await.unwrap_err()` contains
  `"false"` and `failed` (kills `delete !`, which would turn a failure into
  `Ok`). Also `run("no-such-binary-xyz", &[])` is an error naming the program.
* **G2 `stop_pidfile` with a live process (77:41, 77:60)**: spawn
  `sh -c 'trap "exit 0" TERM; while :; do sleep 0.1; done'`, write its pid to
  a temp pid file, `stop_pidfile(&path).await`, assert the file is gone and
  the child exited with **status 0, not by signal** — `==` and `>` both skip
  the wait and SIGKILL the child before its TERM trap can exit it cleanly.
  Assert a *stale* file returns in well under 2 s (kills `&&`->`||`, which
  spins the full 2 s waiting on a dead pid). As a second case, spawn a child
  that ignores TERM (`trap "" TERM`) and assert `stop_pidfile` takes ~2 s
  (at least ~1.5 s) to return and the child then dies by SIGKILL — `==` and
  `>` both skip the wait and return at once (pins the grace period). The
  existing `running_hotspot_is_found_from_its_pid_file` already pins
  `pid_of`'s parsing (stale/empty/junk/zero/negative); this G2 test pins what
  `stop_pidfile` does with the pid it gets, which is where the `kill(0)`
  group-signal of the 66:5 mutant came from.
* **G3 `ipv4` parse (94, 98)**: pull out `parse_ipv4(out: &str)`; assert
  `"2: wlan0    inet 192.168.1.7/24 brd ..."` gives `Some("192.168.1.7")`,
  empty input gives `None`, and a line with only `inet6 fe80::1/64` gives
  `None` (kills `!=` -> `==` and the constant returns).
* **G4 `decode_conf_ssid` (162)**: `decode_conf_ssid("abc") == None` (odd
  length, `&&` would slice out of range) and `decode_conf_ssid("") == None`;
  `decode_conf_ssid("68656c6c6f") == Some("hello")`.
* **G5 `conf_string` (176)**: `conf_string("my\"net") == "6d79226e6574"`,
  `conf_string("a\\b")` is hex, `conf_string("tab\there")` is hex,
  `conf_string("plain net") == "\"plain net\""`.
* **G6 `network_block` (188, 192)**: a 64-hex-digit key produces `psk=<key>`
  unquoted; a 64-char key containing `g` is an error ("8 to 63"); a
  10-char passphrase containing `"` is an error ("cannot take"); a
  10-char passphrase with a non-ASCII char (`é`) is an error; a plain one
  is `psk="..."`.
* **G7 `decode_cli` (288, 290, 300)**: `decode_cli("ab\\") == "ab\\"`
  (trailing backslash, no panic); `decode_cli("a\\x4") == "a\\x4"` and
  `decode_cli("\\xZZ!") == "\\xZZ!"` (truncated / invalid escapes keep the
  backslash and advance one byte — these reach the `300:23` branch the
  timeouts never touch); `decode_cli("\\x41") == "A"` still holds.
* **G8 `wifi_status` missing interface (334, 336)**:
  `wifi_status("nonexist0").await` is `Ok` with `state == "missing"`,
  `connection == None`, `ip == None` (hermetic: `/sys/class/net/nonexist0`
  does not exist, returns before any command).
* **G9 `parse_scan_results` duplicates (428)**: two lines for the same SSID
  with dBm -80 then -50 yield one AP with the stronger signal; the reverse
  order yields the same; two equal-signal lines with different flags keep the
  first one's `security` (kills `<` -> `<=`, `==` and guard `false`).
* **G10 `network_id` parse (490)**: pull out
  `network_id_from(list: &str, ssid: &str)`; header + `0\tHome\tany\t[CURRENT]`
  + `1\tCafe\tany` gives `"1"` for `Cafe`; an unknown SSID is an error; a
  header-only list is an error; a row with one field is skipped; an escaped
  `\x20` SSID matches its decoded form.
* **G11 `connect` bad password (529)**: `connect("wlan0", "Home", "short")
  .await` is `Err` mentioning "8 to 63" (it fails in `network_block` before
  `read_conf`/`write_conf`/`bring_up`, so it is hermetic) and
  `connect("wlan0", "Home", "bad\"pass1")` is `Err` too.
* **G12 `write_local_dns` (690)**: call `write_local_dns("tv-test")` and
  assert `*LOCAL_NAME.lock() == Some("tv-test")`, then that
  `hotspot_dnsmasq_conf("wlan0", LOCAL_NAME...)` contains the name (do this
  in one test with a lock on the static so other tests are not disturbed).
* **G13 `ensure_usb_ethernet` ifname choice (717)**: pull out
  `usable_ifname(raw: &str) -> Option<String>`; `"usb1\n" -> Some("usb1")`,
  `"" -> None`, `"\n" -> None`,
  `"(unnamed net_device) (uninitialized)" -> None`.
* **G14 `set_hostname` hosts rewrite (779, 780, 787)**: pull out
  `rewrite_hosts(hosts: &str, old: &str, new: &str) -> String`;
  `"127.0.0.1\tlocalhost\n127.0.1.1\tboard\n"`, old `board`, new `tv-1`
  gives `127.0.1.1\ttv-1`; old empty or old == new returns the input
  unchanged (kills `delete !` and `!=` -> `==`); a word that only contains
  the old name (`board2`) is untouched (kills `==` -> `!=`).

## Handoff

* **Owner: open plan #536** (`src/netmgr/wpa.rs`). Nothing here was fixed;
  this report only lists the gaps. Do the tests once #536 has landed.
* Cheapest wins, all hermetic with no refactor: G1, G2, G4, G5, G6, G7, G8,
  G9, G11, G12 (26 of the 39 gap mutants).
* Needs a small pure extraction first: G3, G10, G13, G14 (13 mutants).
* The 65 device-only survivors need a seam for #536 to decide on: an
  injectable command runner (`run`/`wpa_cli`, fakes recording argv and
  returning canned `wpa_cli status` / `ip -o addr` text) and a base-directory
  argument for `CONF`, `RUN_DIR`, the pid files and `/sys`/`/proc` reads.
  With these the state machine of `wifi_status`, `start_client`, `bring_up`,
  `scan`, `hotspot_up`/`hotspot_down` and the config read/write round trip
  (`read_conf`, `write_conf`, `forget`, `saved_networks`) becomes testable
  on a host; without them they stay board checks.
* `stop_pidfile`/`pid_of` can send SIGTERM to pid 0 (the whole process
  group) if a pid file ever parses to 0 and the `pid > 0` guard is lost; the
  66:5 mutant showed exactly that crash. Keep `pid_of`'s guard pinned (the
  existing test pins the parsed values; G2 pins `stop_pidfile`'s use of the
  pid).
