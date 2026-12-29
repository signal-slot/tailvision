# Mutation testing: src/setup_console.rs

Plan #613, item setup-console-e2e. Everything here ran on an x86_64 Linux host. Nothing ran on
a board, and nothing here says how the console behaves on a LicheeRV Nano or a Pi Zero (see
*Not run* at the end).

Tool: cargo-mutants 27.1.0
(`cargo install --locked --root "$CONNECTED_DEPS_DIR/cargo-mutants" cargo-mutants@27.1.0`),
rustc/cargo 1.100.1.

Command, run on a copy of the tree (the same for both runs except `--timeout`, which only the
after run passes):

```sh
CARGO_PROFILE_DEV_DEBUG=0 "$CONNECTED_DEPS_DIR/cargo-mutants/bin/cargo-mutants" mutants \
  -f src/setup_console.rs -j 2 --no-shuffle [--timeout 90] -C --bin=tailvision \
  -- --bin tailvision setup_console::
```

The test run is limited to the `setup_console::` unit tests of the binary, as the other reports
do for their own modules. The file is called only from `main.rs` (`setup_console::run`), and no
test in `tests/` or any other module exercises it. A mutant caught only somewhere else would
show up as missed here, and none of the survivors below is of that kind.

## Totals

| | total | caught | missed | timeout | unviable | score |
|---|------:|-------:|-------:|--------:|---------:|------:|
| before (6f658f3, main) | 145 | 53 | 75 | 6 | 11 | 40 % (53/134; 44 %, 59/134, with the timeouts as detected) |
| after (this change) | 161 | 148 | 1 | 0 | 12 | 99.3 % (148/149) |

Wall time: 12 min before, 46 min after. Most of the after run's time is mutants that break the
console: every pty test then waits out its 3 s limit for output that never comes, one test at a
time (they share one lock).

Of the 16 extra mutants, 15 are in the new `unit` module (14 caught, plus
`unit::rescan` → `Ok(vec![Default::default()])`, which is unviable). The 16th is one more
`Port::read_line` mutant from the backspace fix, and it is caught.

A first after run, with the tests at 10 s per wait and the automatic 20 s test timeout, gave
161 / 60 caught / 8 missed / 81 timeouts / 12 unviable. The 81 timeouts were mutants the tests
did detect: the failing tests waited 10 s each, one after another, and the whole run went past
20 s. Shortening the tests' wait to 3 s and passing `--timeout 90` turned all of them into
`caught`. Seven of the 8 missed in that run are the second-round gaps below. The eighth is
`run`, which is still missed. The tables here are from the final run.

## What changed in src/setup_console.rs

* **The `unit` module, a seam for the tests.** Everything the console reads from or changes on
  the unit now goes through ten small functions: host name, Wi-Fi status, rescan, join,
  rename, Tailscale status, Tailscale rename, and the login's view, start and cancel. Under
  `cfg(test)` each one first asks `tests::fake()`. When a test installed a `FakeUnit`, that
  answers. Otherwise the call is the real one, unchanged. The fake is needed for three
  reasons. On a host, the real join and rename would write `/etc` and `/boot` and start
  `wpa_supplicant`. The real scan would bring a link up, and its 4.5 s settle would make every
  scan slow. And under `cfg(test)` the crate never runs `tailscale` from `PATH`
  (`tailscale::cli`), so without a fake no login link or `claude mcp add` command could ever be
  shown. Non-test builds compile only the real calls.
* **Two poll intervals as constants:** `LINK_POLL` (500 ms, 20 ms in tests) and `APPROVAL_POLL`
  (2 s, 50 ms in tests). `LINK_WAIT` stays at 60 s, so the unit test
  `the_link_is_waited_for_while_the_login_runs_and_no_longer_than_a_minute` still covers it.
* **Bug fixed: Backspace after a non-ASCII character.** `Port::read_line` used to pop the last
  byte and then only the continuation bytes before it. For a 2-byte character such as `é` it
  popped the continuation byte and left the lead byte (`0xC3`) in the line. Typing `tvé`,
  Backspace, `2` as the name gave `tv\xC3 2` → `tv�2`, an invalid name. In a password the same
  edit sent a wrong PSK, silently: the masked echo showed the character as erased. The fix
  pops continuation bytes and then the lead byte. Tests:
  `typing_is_echoed_with_backspace_and_control_bytes_dropped` (name and masked password). With
  the old code it fails with `got "tvé\u{8} \u{8}2\r\na name is 1 to 63 letters, ..."`.
* **Tests (22 new, 30 in the module, about 4 s in all).** A `Console` harness serves the console
  on a pty (`serve_path`, from item pty-seam) against a `FakeUnit`. It talks to the master end
  as the PC would, and it captures the console's `tracing` output at every level by putting a
  dispatcher on each runtime worker thread.
  * JSON-line protocol, as `web/index.html` uses it. Every command `handle_json` accepts is
    covered: `status`, `scan`, `wifi`, `hostname` and `login`. There is no separate
    `mcp add` command: the command is `state.mcp_add` in every answer. Ids are covered as a
    number, a string, an object, missing and `null`. So are malformed JSON, trailing
    characters, unknown commands, missing fields and extra fields, every `check_wifi`
    rejection, and the errors the fake tools return: scan, join, rename, Tailscale rename, a
    login that cannot start, and one that ends without a link, with or without an error. Also
    covered: a link that comes late, an approval while the console waits for the link, and
    `state` in full (the hotspot hides the SSID and IP, the IPv4 address is picked, a trailing
    dot is cut from the DNS name, `mcp_add` appears only once the unit is running, and a stale
    link is hidden).
  * The PSK is never echoed and never logged. JSON lines are not echoed. A `wifi` answer, an
    error answer and the masked prompt hold no trace of the password. The captured log holds
    none either, and it does hold `USB setup console ready`, which shows the capture works.
  * Guided flow (commit 4f26411): Enter → name → Wi-Fi (scan, list, number, masked password,
    join) → login link → approval → `Done.`, the status and the `claude mcp add` line. The
    order is checked from the output and from the order of the fake's calls. Also covered:
    keeping a network that works (`Y`/Enter/`yes`, `n`/`NO`/`No`), the hotspot or a network
    still connecting counting as offline, no name or login prompt once the unit is on the
    tailnet, and Ctrl-C at the name, the network list, the password, the keep question and the
    approval wait. A join without Internet ends the setup before the login. So does a failed
    login, and a login that ends without approval. The Wi-Fi step is covered too: scan
    failures, Enter to scan again, open networks without a password, typed names, numbers out
    of range (`0`, `21`), the 20-entry limit, and a retry after a failed join. So is the name
    step: a bad name asked again, a failed rename, the same name kept, and a JSON request
    answered while a prompt waits, with the prompt repeated.
  * Terminal handling: `status`, `wifi`, `name`, `login`, `help`, `?` and `setup` (trimmed),
    unknown commands (cut to 40 characters), and `{` only starting a JSON line at the start of
    a line. CR, LF and CR LF each end exactly one line: a CR LF never answers the next prompt,
    and a bare LF starts the setup. Backspace and DEL edit typed lines and nothing in JSON
    lines. Other control bytes are dropped and a tab is kept. The `MAX_LINE` cut is checked at
    exactly 1024 bytes and at 1025, for JSON and for typed lines, including the echo.
  * One test goes through the real network manager instead of the fake Wi-Fi status:
    `status_reads_the_wifi_through_wpa_cli` uses `--wifi-iface lo` and the fake `wpa_cli` of
    `write_fakes`, which can now also fail. It runs `wpa_cli ... status` and `ip -4 -o addr
    show dev lo` (read-only) and asserts that nothing else was run. It skips itself where
    `nmcli` is on `PATH`.
* **`serve_on_external_pty` with `TV_SETUP_FAKE=1`** serves the console against the
  `FakeUnit`, for the page-browser item. It offers networks to scan, joins that work, a login
  link, and an approval `TV_SETUP_FAKE_APPROVE` seconds (default 5) after the link was handed
  out. Checked from a Python pty: `scan` listed `home` and `cafe`, `login` gave the link, and
  2.5 s after the approval `status` carried
  `claude mcp add --transport http tailvision http://<host>/mcp`.

## Survivors after (this change)

| line | mutation | class | reason |
|---|---|---|---|
| 43:5 | `replace run with ()` | not testable on the host | `run` is `serve_path(app, TTY)` with `/dev/ttyGS0`. A host has no USB gadget port, and a test that served `/dev/ttyGS0` would wait for good. Everything `run` does is in `serve_path`, which every pty test serves. Only a board check can tell this mutant from the original (plan #613, items board-01 and board-getty-check). |

Unviable (12, they do not compile): `Port::open` → `Ok(Default::default())`, `Port::read_line` →
`Some(Default::default())`, `parse_command` → `Ok(Default::default())`, `networks` →
`vec![Default::default()]`, `scan` and `unit::rescan` → `Ok(vec![Default::default()])` (no
`Default` for those types), and six `+=` → `-=`/`*=` in `status_text` (no such operators on
`String`).

## Survivors before (6f658f3)

All 75 missed mutants of the before run, at 6f658f3's line numbers, with the test that catches
each one now. "Second round" marks the seven gaps that the first after run still missed. They
were closed by small additions to the tests. Every other one was caught by the first version
of the new tests.

| line | mutation | class | caught now by |
|---|---|---|---|
| 43:5 | `replace run with ()` | not testable on the host | `run` only calls `serve_path(app, TTY)` with `/dev/ttyGS0`, which no host has. `serve_path` itself is what every pty test serves (still missed after; see below) |
| 75:20 | `delete ! in serve_path` | real gap, closed | the tests now capture the console's log (every level), and `wifi_joins_checks_its_input_and_never_echoes_the_password` asserts the `USB setup console ready` line, which this mutant never writes |
| 185:68 | `replace == with != in Port::read_line` | real gap, closed | cr_lf_and_crlf_each_end_one_line |
| 187:26 | `replace match guard after_cr && line.is_empty() with false in Port::read_line` | real gap, closed | cr_lf_and_crlf_each_end_one_line (a CR LF would be two lines) |
| 195:25 | `replace match guard !json with true in Port::read_line` | real gap, closed | json_lines_are_not_echoed_and_control_bytes_in_them_are_dropped (0x03 inside a JSON line) |
| 195:25 | `replace match guard !json with false in Port::read_line` | real gap, closed | guided_setup_stops_where_it_is_told_to, single_word_commands |
| 199:32 | `replace match guard !json with true in Port::read_line` | real gap, closed | json_lines_are_not_echoed_and_control_bytes_in_them_are_dropped (DEL and Backspace inside a JSON line; added in the second round) |
| 199:32 | `replace match guard !json with false in Port::read_line` | real gap, closed | typing_is_echoed_with_backspace_and_control_bytes_dropped |
| 208:25 | `replace match guard line.is_empty() with true in Port::read_line` | real gap, closed | single_word_commands (`x{y` is a typed line, not JSON; added in the second round) |
| 212:22 | `replace match guard b < 0x20 && b != b'\t' with false in Port::read_line` | real gap, closed | typing_is_echoed_with_backspace_and_control_bytes_dropped, json_lines_are_not_echoed_and_control_bytes_in_them_are_dropped |
| 213:22 | `replace match guard line.len() >= MAX_LINE with false in Port::read_line` | real gap, closed | lines_are_cut_at_max_line |
| 187:35 | `replace && with \|\| in Port::read_line` | real gap, closed | cr_lf_and_crlf_each_end_one_line (a bare LF on an empty line starts the setup; added in the second round) |
| 195:25 | `delete ! in Port::read_line` | real gap, closed | json_lines_are_not_echoed_and_control_bytes_in_them_are_dropped, guided_setup_stops_where_it_is_told_to |
| 199:32 | `delete ! in Port::read_line` | real gap, closed | typing_is_echoed_with_backspace_and_control_bytes_dropped |
| 202:68 | `replace == with != in Port::read_line` | real gap, closed | typing_is_echoed_with_backspace_and_control_bytes_dropped (a UTF-8 character erased whole) |
| 202:61 | `replace & with \| in Port::read_line` | real gap, closed | typing_is_echoed_with_backspace_and_control_bytes_dropped |
| 202:61 | `replace & with ^ in Port::read_line` | real gap, closed | typing_is_echoed_with_backspace_and_control_bytes_dropped |
| 212:24 | `replace < with == in Port::read_line` | real gap, closed | typing_is_echoed_with_backspace_and_control_bytes_dropped (0x01 and ESC dropped) |
| 212:24 | `replace < with <= in Port::read_line` | real gap, closed | hostname_renames_the_unit_and_its_tailscale_node (`a b` must stay a bad name; a dropped space makes it `ab`) |
| 212:36 | `replace != with == in Port::read_line` | real gap, closed | json_lines_are_not_echoed_and_control_bytes_in_them_are_dropped (a tab is kept) |
| 217:28 | `delete ! in Port::read_line` | real gap, closed | guided_setup_asks_the_name_then_wifi_then_the_tailnet (the password echoed as stars) |
| 219:46 | `replace != with == in Port::read_line` | real gap, closed | guided_setup_asks_the_name_then_wifi_then_the_tailnet, typing_is_echoed_with_backspace_and_control_bytes_dropped (one star per character, `ä` included) |
| 219:38 | `replace & with \| in Port::read_line` | real gap, closed | guided_setup_asks_the_name_then_wifi_then_the_tailnet |
| 219:38 | `replace & with ^ in Port::read_line` | real gap, closed | guided_setup_asks_the_name_then_wifi_then_the_tailnet |
| 233:9 | `replace Port::ask -> Option<String> with None` | real gap, closed | guided_setup_asks_the_name_then_wifi_then_the_tailnet |
| 233:9 | `replace Port::ask -> Option<String> with Some(String::new())` | real gap, closed | guided_setup_asks_the_name_then_wifi_then_the_tailnet |
| 233:9 | `replace Port::ask -> Option<String> with Some("xyzzy".into())` | real gap, closed | guided_setup_asks_the_name_then_wifi_then_the_tailnet |
| 346:21 | `delete ! in state` | real gap, closed | status_reports_the_unit_and_the_mcp_add_command (a DNS name of `.` is none) |
| 358:46 | `delete ! in state` | real gap, closed | status_reports_the_unit_and_the_mcp_add_command (the hotspot hides the SSID) |
| 359:36 | `delete ! in state` | real gap, closed | status_reports_the_unit_and_the_mcp_add_command (the hotspot hides the IP) |
| 374:36 | `replace && with \|\| in state` | real gap, closed | status_reports_the_unit_and_the_mcp_add_command (`waiting`) |
| 366:40 | `delete ! in state` | real gap, closed | status_reports_the_unit_and_the_mcp_add_command (the IPv4 address, not the IPv6 one) |
| 374:39 | `delete ! in state` | real gap, closed | status_reports_the_unit_and_the_mcp_add_command |
| 375:48 | `delete ! in state` | real gap, closed | status_reports_the_unit_and_the_mcp_add_command (an empty error is none) |
| 385:66 | `replace == with != in mcp_add_command` | real gap, closed | mcp_add_uses_a_clean_server_name (`.` and space dropped, `-` and `_` kept; added in the second round) |
| 398:14 | `replace match guard st.wifi.hotspot with false in status_text` | real gap, closed | status_text_reads_well and guided_setup_scans_when_the_unit_is_not_on_a_network (`not connected (setup hotspot up)`; added in the second round) |
| 544:24 | `replace match guard n.signal >= ap.signal with false in networks` | real gap, closed | scan_lists_networks_once_strongest_first_and_reports_its_errors (the weaker `home` comes after the stronger one) |
| 561:5 | `replace scan -> anyhow::Result<Vec<Network>> with Ok(vec![])` | real gap, closed | scan_lists_networks_once_strongest_first_and_reports_its_errors |
| 567:38 | `replace > with >= in check_wifi` | real gap, closed | wifi_input_is_checked (a 32-byte SSID is fine; added in the second round) |
| 581:5 | `replace join -> Result<bool, String> with Ok(true)` | real gap, closed | wifi_joins_checks_its_input_and_never_echoes_the_password |
| 581:5 | `replace join -> Result<bool, String> with Ok(false)` | real gap, closed | wifi_joins_checks_its_input_and_never_echoes_the_password |
| 591:8 | `delete ! in rename` | real gap, closed | hostname_renames_the_unit_and_its_tailscale_node |
| 590:5 | `replace rename -> Result<(), String> with Ok(())` | real gap, closed | hostname_renames_the_unit_and_its_tailscale_node |
| 623:5 | `replace login -> Result<Option<String>, String> with Ok(None)` | real gap, closed | login_answers_with_the_link |
| 623:5 | `replace login -> Result<Option<String>, String> with Ok(Some(String::new()))` | real gap, closed | login_answers_with_the_link |
| 623:5 | `replace login -> Result<Option<String>, String> with Ok(Some("xyzzy".into()))` | real gap, closed | login_answers_with_the_link |
| 639:20 | `delete ! in login` | real gap, closed | login_waits_for_a_link_that_comes_late |
| 648:41 | `delete ! in login` | real gap, closed | login_reports_why_there_is_no_link (an empty error falls back to the message) |
| 659:5 | `replace guided with ()` | real gap, closed | guided_setup_asks_the_name_then_wifi_then_the_tailnet |
| 663:30 | `replace && with \|\| in guided` | real gap, closed | guided_setup_on_the_tailnet_skips_the_name_and_the_login |
| 663:8 | `delete ! in guided` | real gap, closed | guided_setup_stops_where_it_is_told_to |
| 663:33 | `delete ! in guided` | real gap, closed | guided_setup_asks_the_name_then_wifi_then_the_tailnet, guided_setup_on_the_tailnet_skips_the_name_and_the_login |
| 666:41 | `replace && with \|\| in guided` | real gap, closed | guided_setup_scans_when_the_unit_is_not_on_a_network (hotspot up, or still connecting; added in the second round) |
| 666:58 | `replace == with != in guided` | real gap, closed | guided_setup_keeps_a_working_network_unless_told_otherwise |
| 673:24 | `replace match guard a.eq_ignore_ascii_case("n") \|\| a.eq_ignore_ascii_case("no") with true in guided` | real gap, closed | guided_setup_keeps_a_working_network_unless_told_otherwise |
| 673:24 | `replace match guard a.eq_ignore_ascii_case("n") \|\| a.eq_ignore_ascii_case("no") with false in guided` | real gap, closed | guided_setup_keeps_a_working_network_unless_told_otherwise |
| 673:52 | `replace \|\| with && in guided` | real gap, closed | guided_setup_keeps_a_working_network_unless_told_otherwise |
| 674:20 | `delete ! in guided` | real gap, closed | guided_setup_keeps_a_working_network_unless_told_otherwise |
| 680:15 | `delete ! in guided` | real gap, closed | guided_setup_stops_where_it_is_told_to (joined without Internet: no login) |
| 688:5 | `replace step_wifi -> bool with true` | real gap, closed | guided_setup_stops_where_it_is_told_to |
| 688:5 | `replace step_wifi -> bool with false` | real gap, closed | guided_setup_asks_the_name_then_wifi_then_the_tailnet |
| 720:22 | `replace match guard i >= 1 && i <= nets.len().min(20) with true in step_wifi` | real gap, closed | the_wifi_step_lists_twenty_networks_at_most |
| 720:29 | `replace && with \|\| in step_wifi` | real gap, closed | the_wifi_step_lists_twenty_networks_at_most |
| 720:22 | `replace match guard i >= 1 && i <= nets.len().min(20) with false in step_wifi` | real gap, closed | guided_setup_asks_the_name_then_wifi_then_the_tailnet |
| 720:24 | `replace >= with < in step_wifi` | real gap, closed | the_wifi_step_lists_twenty_networks_at_most |
| 720:34 | `replace <= with > in step_wifi` | real gap, closed | the_wifi_step_lists_twenty_networks_at_most |
| 721:25 | `replace - with / in step_wifi` | real gap, closed | the_wifi_step_lists_twenty_networks_at_most |
| 721:25 | `replace - with + in step_wifi` | real gap, closed | guided_setup_asks_the_name_then_wifi_then_the_tailnet |
| 721:51 | `replace - with / in step_wifi` | real gap, closed | the_wifi_step_rescans_takes_typed_names_and_retries (`2` is the open `cafe`) |
| 721:51 | `replace - with + in step_wifi` | real gap, closed | the_wifi_step_rescans_takes_typed_names_and_retries |
| 756:5 | `replace step_name -> bool with false` | real gap, closed | guided_setup_asks_the_name_then_wifi_then_the_tailnet |
| 756:5 | `replace step_name -> bool with true` | real gap, closed | guided_setup_asks_the_name_then_wifi_then_the_tailnet |
| 765:28 | `replace \|\| with && in step_name` | real gap, closed | the_name_step_retries_a_bad_name_and_answers_the_page, guided_setup_keeps_a_working_network_unless_told_otherwise |
| 765:36 | `replace == with != in step_name` | real gap, closed | guided_setup_keeps_a_working_network_unless_told_otherwise (the same name again renames nothing) |
| 781:5 | `replace step_login with ()` | real gap, closed | guided_setup_asks_the_name_then_wifi_then_the_tailnet |

The 6 timeouts of the before run were detected hangs: `set_raw` `!=` → `==`, `Port::write` →
`()`, `Port::read_line` → `None`, deleting the `b'\r' | b'\n'` arm, the `after_cr &&
line.is_empty()` guard → `true`, and `serve` → `()`. All six are `caught` in the after run.

The 11 unviable mutants of the before run are the same as the 12 above, without
`unit::rescan`, which did not exist then.

## Not run

* **No board.** The console was never served on a real `/dev/ttyGS0`, and the host-only
  survivor (`run`) stays open for that reason. Nothing here covers a USB gadget's behaviour: a
  host that disconnects and reconnects, or `serve_path` reopening the port after an error. The
  tests never close the pty while it is served. Neither were the real `wpa_supplicant`, NetworkManager
  and Tailscale run behind the console. On the host they are the `FakeUnit`, except the
  read-only `wpa_cli status` path on `lo`. tailvision-01 is plan #613's board-01 item. There is
  no Pi Zero on the farm.
* **Only the `setup_console::` tests** ran per mutant. The full `cargo test` passed once on the
  final tree, outside cargo-mutants.
* **`supervisor::join_from_console`, `netmgr::set_hostname` and `tailscale::Login`** are not
  covered by these tests: the fake replaces them. Their own reports are
  [supervisor.md](supervisor.md), [netmgr.md](netmgr.md), [wpa.md](wpa.md) and
  [board-tailscale.md](board-tailscale.md). Their files belong to other plans.
