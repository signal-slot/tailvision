# USB setup path: security findings and their status (plan #613, item security-doc)

Status of the findings of the security review of tailvision's USB setup path
(the setup page `web/index.html`, the setup console `src/setup_console.rs`,
the NetworkManager join, and the sharing of `ttyGS0`), as of the tip of
`main` on 2026-12-29.

The review's own text is not in the repository. Each finding is described
here **from the code as it is now**. Where the review's wording could not be
recovered, the ids and the meaning below are the item's reading, and the
entry says so. Nothing in this file ran on a board unless a row says it did.

Threat model, short: whoever is on the USB cable is next to the unit, so the
console asks for no password (`src/setup_console.rs:11`). The two things to
protect are (1) the PC's browser and shell, from a rogue USB device or a bad
page (the page's findings), and (2) the unit's own state (the Wi-Fi
profiles, the tailnet name, the login on `ttyGS0`).

Status words: **fixed** (a test or a recorded run on the tip pins it),
**mitigated** (a change exists, not yet verified where it matters),
**open** (no change on the tip).

## 1. The setup page (`web/index.html`)

Fixed by items page-hardening and page-browser. Run record:
`docs/setup-usb-page-check.md` (46 of 46 cases, headless Chromium, §4).

| id | description | status | evidence |
|----|-------------|--------|----------|
| F6 | The login link comes from the unit; a rogue USB device could send `javascript:`, `data:`, another host or an `http:` URL. Only `https://login.tailscale.com/…` without credentials is opened; anything else closes the blank tab and shows an error. | fixed | `safeLoginUrl` `web/index.html:336`, used at `:433-437`; `docs/setup-usb-page-check.md` §4 "F6", cases R5 × 6 (PASS in real Chromium) |
| F8 | The Wi-Fi password stayed in `#psk` after a failed, timed-out or no-Internet join. It is now cleared after every join attempt, on every path. | fixed | `web/index.html:396`, `:402`; `docs/setup-usb-page-check.md` §4 "F8", cases B6, R6, R7, R8, R17 (PASS) |
| F9 | The `claude mcp add …` command from the unit is pasted into a shell. It is shown and copied only if it matches `MCP_ADD` exactly; otherwise it is not shown and an error appears. | fixed | `MCP_ADD` `web/index.html:334`, check `:322-330`; `docs/setup-usb-page-check.md` §4 "F9", cases R9 × 5 (`;`, newline, `$(…)`, other program, other path) |
| F10 | A Content-Security-Policy: `default-src 'none'`, `connect-src 'none'`, `base-uri 'none'`, `form-action 'none'`, script and style pinned by sha256, no `unsafe-inline`/`unsafe-eval`. (Reading: "F10 locked by a test" is taken to be the CSP; see the note below.) | fixed | `web/index.html:6`; `tests/web_page_csp.rs` `csp_hashes_match_the_inline_script_and_style`, `csp_is_locked_down`; no CSP violation in any Chromium case (R23) |
| F11a | New tabs opened by the page (the Tailscale login page, "open again") could reach the page through `window.opener`. The blank tab gets `opener = null`; the later opens use `noopener`. | fixed | `web/index.html:424`, `:439`, `:441`; R1 "opener null", R3 "noopener" (`window.opener === null` in the popup) |
| F11b | Clickjacking: the page must not run inside another site's frame. A frame-buster hides and empties the body and stops the script. A `<meta>` CSP cannot carry `frame-ancestors`, so the buster is the only guard on GitHub Pages (which sets no framing header). | fixed (script guard only) | `web/index.html:101`; R19 (framed at another origin: body hidden, no elements, no script ran) |
| F11c | A unit that sends more than 64 KiB without a newline could grow the page's read buffer without limit. The buffer is dropped and "too long" shown; the next answer is used. | fixed | `MAX_LINE` `web/index.html:208`, check `:214`; R14 (a 70 000-byte line is dropped, the next answer used) |

Notes:

- **F10, F11a to F11c: the ids' meaning is the item's reading.** The brief
  names F10 as "locked by a test" and F11 as split into three parts, without
  the review's text. The CSP is the one thing on the page with a test
  (`tests/web_page_csp.rs`), and noopener, the frame-buster and the line cap
  are the three remaining hardening items in the page's code. If the review
  numbered them differently, re-map the ids; the evidence column is correct
  either way.
- No R-case asserts that `window.open('about:blank')` is not itself
  `noopener` (it cannot be: the page fills the tab in afterwards, so it sets
  `w.opener = null` instead). R1 checks the result (`opener === null`).
- The page has no `Referrer-Policy` or framing header: GitHub Pages controls
  the headers, and the page is served over `https` from a third-party host.
  Not a finding of the review as far as known; reported only.

## 2. The NetworkManager join (`src/netmgr.rs`, `src/supervisor.rs`)

Fixed by item nm-profile-guard.

| id | description | status | evidence |
|----|-------------|--------|----------|
| F3 | A join from the console (or the page) with an SSID equal to one of tailvision's own profiles (`tailvision-hotspot`, `tailvision-usb`), or equal to a non-Wi-Fi profile (`Wired connection 1`, a VPN), could replace it, and a failed join then **deleted** it by name. Now: those names are refused (`reserved_connection`, case-insensitive), and `connect`/`forget` act only on Wi-Fi profiles, by UUID. | fixed | `reserved_connection` `src/netmgr.rs:188`, `wifi_uuids_in` `:197`; tests `wifi_uuids_refuse_reserved_and_non_wifi_names` (`src/netmgr.rs:1237`), `shim_connect_and_forget_refuse_reserved_and_non_wifi_names` (`:1843`), `shim_forget_deletes_only_wifi_profiles_by_uuid` (`:1974`) |
| F3 (part 2) | A failed join forgot the network even when it had been saved before, so a wrong password typed for a saved network deleted it. `attempt_join` now forgets only a network that was not saved before the attempt, and forgets nothing if the saved list cannot be read. Used by both the page's join and the console's join (`join_from_console`). | fixed | `attempt_join` `src/supervisor.rs:488`; callers `:260`, `:525`; tests `fault9_a_failed_join_keeps_the_saved_network` (`:1302`), `a_failed_join_of_a_new_network_leaves_nothing_saved` (`:1325`), `an_unreadable_saved_list_forgets_nothing` (`:1342`) |
| F3 (wpa path) | The same on the wpa_supplicant path (the LicheeRV Nano): a failed connect leaves the saved block of the SSID untouched and tells the running supplicant to reload. | fixed | `src/netmgr/wpa.rs` test `fault9_a_failed_join_keeps_the_saved_network` (`:2637`) |

Not run: a real NetworkManager. The tests use shims for `nmcli` and the
supervisor's `JoinNet` seam. Item supervisor-join-tests (running) adds tests
around `src/supervisor.rs`; this file does not cover its outcome.

## 3. The ttyGS0 getty

| id | description | status | evidence |
|----|-------------|--------|----------|
| G1 | On the LicheeRV Nano, `inittab` runs `getty -L ttyGS0` after `ttyGS0_wait.sh`, gated **only** by the `/boot/usb-console` marker. Nothing stops a second opener of the same tty: with the marker present the getty and the setup console would both read `ttyGS0`, and a password typed to the login could reach the console, which echoes text lines. | mitigated on the host, not checked on a board | `deploy/lichee/ttyGS0_wait.sh`, `deploy/install-lichee.sh:138-144`, `deploy/build-image-lichee.sh:252`; see G2 and G3 |
| G2 | `main.rs` chooses one owner for the port: login (marker present) or setup console (otherwise), or none (`--no-usb-setup`, no gadget). When the setup console starts, `stop_ttygs0_getty` stops a login still holding `ttyGS0` (`systemctl stop serial-getty@ttyGS0.service` on systemd, SIGTERM to the login holding the tty on BusyBox init) and logs `stopped a login holding the USB serial port` with the pid. | mitigated; **checked on the LicheeRV Nano (tailvision-01), BusyBox path only**: PASS, see Evidence below. The systemd path (Pi) was **not run**: no Pi Zero on the farm | `usb_serial_role` `src/main.rs:1913`, `stop_ttygs0_getty` `:1972`, log line `:2006`; tests `usb_serial_role_covers_every_combination`, `usb_serial_role_named_cases`, `login_pids_holding_picks_only_logins_on_the_port` (`src/main.rs` `usb_serial_role_tests`, `:3842-3943`). Board record: `docs/usb-setup-board-check.md`, section "Getty hand-over (board-getty-check)" (G.2, G.3, G.4, G.5) |
| G3 | Before every start, `S96tailvision` ends whatever reads `ttyGS0` once `/boot/usb-console` is gone (TERM, then up to 5 rounds of KILL, so a forking getty cannot keep the port). | fixed on the host (real script, temp dir, stand-in getty); the earlier board run is recorded | `hand_over_usb_console` `deploy/lichee/S96tailvision:78`; tests in `tests/lichee_ttygs0_handover.rs` (`marker_present_leaves_the_getty_alone`, `marker_absent_ends_the_getty`, `marker_absent_ends_a_getty_that_ignores_term`, `marker_absent_leaves_no_holder_even_when_the_getty_keeps_forking`, `wait_script_blocks_without_the_marker`); board run of that script (commit 3a7bf31): `docs/ttygs0-handover-check.md` |

Notes:

- `tests/lichee_usb_console.rs` does not exist on the tip (item
  lichee-usb-console-tests, in review, is to add host tests of the marker
  gate). Not cited.
- G2 board evidence (`docs/usb-setup-board-check.md`, section "Getty hand-over
  (board-getty-check)", 2026-12-30, tailvision-01, tip of `main` at `0b8afbc`):
  - Marker present (G.2): the getty (pid 3979) alone held `/dev/ttyGS0`;
    root login prompt on the console adapter.
  - Marker moved aside, tailvision restarted (G.3): the log had
    `stopped a login holding the USB serial port pid=3979` (the getty's pid),
    then `USB setup console ready tty="/dev/ttyGS0"`, and no
    `still holds` warning. `fuser` and `lsof` showed only tailvision holding
    the port. The one other process near it, `ttyGS0_wait.sh` (inittab
    respawn), only waited: it read its own script file, not the port, and
    after 40 s no new getty had started. A read-only `status` answered.
  - Restore (G.4): marker back and tailvision restarted; the waiting shell
    exec'd the getty, login prompt back, unit as found (binary, `.orig`,
    inittab unchanged; ssh and MCP answered).
  - Not run (G.5): the Pi / systemd path (`systemctl stop
    serial-getty@ttyGS0.service`), as there is no Pi Zero on the farm; taking
    over a logged-in root shell (only an idle getty); the new inittab line
    (the unit has the old one, no marker re-check) and the newer
    `S96tailvision`; a reboot. Restore order with the old line: restart
    tailvision right after putting the marker back; the overlap was not
    measured.
  - G3 (the init script's hand-over) is a different code path, covered by
    `docs/ttygs0-handover-check.md`.
- With the marker present the login keeps `ttyGS0` and the setup console does
  not start (`UsbSerialRole::Login`); the farm's console on tailvision-01
  depends on that.

## 4. The setup console (`src/setup_console.rs`)

Findings in the console's own code. **All open on the tip; being fixed by item
console-hardening.** Item security-doc-console fills in the final status after
that. The descriptions are from the code as it is today; the ids F1, F2, F4,
F7 and F12 are the review's, mapped by the item's reading of the brief (see
the note).

| id | description | status | evidence |
|----|-------------|--------|----------|
| F1 | Unbounded output: the writer channel is `unbounded_channel` and every answer is queued without a limit. A host that stops reading the port, or a flood of commands, makes the queue (memory) grow; a scan answer or a status line is never cut. Input is bounded (4096-byte channel, 1024-byte lines), output is not. | open, pending console-hardening | `Port::open` `src/setup_console.rs:128-165` (`mpsc::unbounded_channel`), `Port::write` `:172` |
| F2 | Echo loop: a peer that echoes what it receives (a loopback, a modem-like device, a second console on the other end) turns each answer into the next input. The console's own JSON answer starts with `{`, so it is read as a command and answered with `bad command`, forever; a text reply such as `unknown command …` is read as a text line and answered again. Nothing rate-limits or detects it. | open, pending console-hardening | `serve` `src/setup_console.rs:247-283`, `read_line` `:180-230`, `answer` `:483` |
| F4 | Terminal escapes: SSIDs from a scan (any bytes up to 32), a typed network name, and the unit's hostname are written to the person's terminal as they are (`  1) <ssid>`, `Joining <ssid>...`, status text). An access point named with ESC sequences can change the title, move the cursor or fake prompt text in the terminal of the person setting the unit up. Only input is filtered (`check_wifi` rejects control characters in an SSID to join; scan results are not). | open, pending console-hardening | `networks` `:536` (no filter), `step_wifi` `:687-733`, `status_text` `:395`, `check_wifi` `:566` |
| F7 | A password that starts with `{`: `read_line` turns any line whose first byte is `{` into a JSON line, even at the masked password prompt. It is not echoed as `*`, it is run as a command (answered with a JSON error line) and the prompt repeats, so the user cannot enter such a password in the guided flow. The page's `wifi` command is not affected. | open, pending console-hardening | `read_line` `src/setup_console.rs:180`, `b'{' if line.is_empty()` `:204`, `ask` `:232` |
| F12 | Not recoverable from the brief. Candidate reading: input over 1024 bytes is **silently dropped** (`line.len() >= MAX_LINE` arm), so an over-long password or a long JSON line is truncated without an error, and a truncated password is joined (or fails) with no hint. | open, pending console-hardening (id and wording unconfirmed) | `src/setup_console.rs:213` |
| (new) N1 | No authentication on the port, by design: anyone on the cable can rename the unit, join a network or start the Tailscale login. Documented in the module header; the unit's physical presence is the assumption. Reported, not a defect to fix here. | accepted by design | `src/setup_console.rs:11` |
| (new) N2 | Text lines are echoed byte for byte as typed, and the guided password prompt echoes `*`; but the JSON `wifi` command's password is not echoed and not logged. The `hostname` command's error and a failed join put the SSID, and in the join error text whatever `nmcli`/`wpa_cli` report, into the answer. If a tool echoes the password in its error text, it would reach the port. Not verified. | open, unverified | `join` `src/setup_console.rs:580-585` |

Note: the review's text for F1, F2, F4, F7 and F12 was not available. F1, F2,
F4 and F7 match the brief's short list (unbounded output, an echo loop,
terminal escapes in names or SSIDs, passwords starting with `{`) in that
order; F12 is the one the brief names without a description. Rows N1 and N2
are found while reading, not numbered by the review.

## What was not run

- No board and no Pi: sections 1 and 2 rest on host runs and tests; section 3
  has one board record (G3, an earlier commit) and none for G2.
- No new test or code was written for this file. `cargo test` was not changed
  by it.
