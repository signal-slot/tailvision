# The USB setup page in headless Chromium over a fake `navigator.serial` (plan #613, item page-browser)

`web/index.html` is the WebSerial setup page (published at
<https://signal-slot.github.io/tailvision/>). It talks JSON lines to the
unit's USB setup console, `src/setup_console.rs`. This run drives the page in
headless Chromium. An init script replaces `navigator.serial`. The bytes of
the fake port go either to the **real setup console** of the host-built
binary over a pty (the "bridge" cases, B*) or to a **scripted rogue unit** (the
R* cases). R* covers what the bridge cannot produce on a host, plus the
hardening checks F6, F8 and F9.

Result: **46 of 46 cases pass** on the fixed page. On the page as it was at
1dad2ef, **6 cases fail**. They come from four bugs, all fixed in
`web/index.html` (§5).

## 1. Scope: what ran, and what did not

Ran (host only, 2026-12-29):

- Headless Chromium (Playwright's `chromium-headless-shell`) loaded the page
  from the working tree. Playwright served it under its real URL
  `https://signal-slot.github.io/tailvision/` through `context.route`. Nothing
  was fetched from GitHub Pages, and nothing was pushed or redeployed.
- The real setup console served the pty: `setup_console::serve_path`, reached
  through the ignored test `setup_console::tests::serve_on_external_pty` (the
  pty-seam). The fakes were first on `PATH`, and the state lived in `$TMPDIR`.
- Scripted units covered the cases the bridge cannot produce: the Tailscale
  login link, the tailnet "Running" state, the `mcp_add` command, rogue
  replies, bad JSON and timeouts.

Not run, and why:

- **The login link and the `mcp add` command never come from the real
  console on a host.** Under `cfg(test)`, `tailscale::cli()` runs a stub
  path, never `tailscale` from `PATH`. So the console reports Tailscale as
  `unavailable`, and `login` errors (B9). The real binary cannot serve the
  console on a host either. `main.rs` starts `setup_console::run` only when a
  USB gadget was set up (`gadget.is_some()`), and only on `/dev/ttyGS0`. The
  steps after the login are therefore covered by scripted units (R1–R5, R9).
  The real exchange is covered by item board-01 on the development board, which reads
  `login` and the mcp command from a unit that is already logged in.
- **Wi-Fi went through the NetworkManager backend, not wpa_supplicant.** A
  fake `nmcli` is on `PATH`, so `netmgr::nm()` picks the NM path. The wpa
  path reads `/sys/class/net/wlan0` before it ever calls `wpa_cli`, and the
  console's `test_app` has no `--wifi-iface` override. On a host without
  `wlan0`, Wi-Fi would only ever read `missing`. Fake `wpa_cli`,
  `wpa_supplicant` and `tailscale` are on `PATH` too, but they are never
  reached (each one logs and exits 1). The console's JSON replies are the
  same whichever backend runs. Join/scan errors differ only in their text.
- **The fake SerialPort only models Chrome's real port.** Its rules come
  from Chrome's WebSerial behaviour and the documented close recipe: `close()`
  rejects while a stream is locked, `open()` rejects on an open port, and a
  lost device errors the readable and fires `disconnect`. They were not
  checked against a real USB CDC ACM device in a browser with a display.
  Headless Chromium on this host does have a native `navigator.serial`
  (R21), but it has no port to open.
- The guided terminal flow and cargo-mutants belong to item
  setup-console-e2e. The Pi path is not part of this item.

## 2. Environment and commands

| | |
|---|---|
| Host | Ubuntu 24.04.5 LTS, x86_64 (connected task machine) |
| Playwright (Python) | **1.66.1** (`pip install playwright` in a venv) |
| Chromium | **161.0.8219.4**: Playwright's `chromium-headless-shell` v1260 (`browser.version`) |
| Python | 3.12.3 |
| tailvision | working tree at 1dad2ef plus this item's `web/index.html` changes; `cargo build` / `cargo test --no-run` (debug) |

The recipe of `docs/setup-page-browser-check.md` §2.2 (Chromium only):

```bash
mkdir -p "$CONNECTED_DEPS_DIR/playwright" && cd "$CONNECTED_DEPS_DIR/playwright"
python3 -m venv venv && ./venv/bin/pip install --quiet playwright
PLAYWRIGHT_BROWSERS_PATH="$CONNECTED_DEPS_DIR/playwright/browsers" ./venv/bin/playwright install chromium
# the image lacked libatk, libatk-bridge, libXcomposite, libXdamage, libXfixes,
# libXrandr, libgbm, libasound, libatspi (ldd on chrome-headless-shell):
sudo -n apt-get install -y libxcomposite1 libxdamage1 libxfixes3 libxrandr2 libasound2t64 \
  libatk1.0-0t64 libatk-bridge2.0-0t64 libatspi2.0-0t64 libgbm1 libxcb-shm0 libxcursor1 \
  libgtk-3-0t64 libpangocairo-1.0-0 libpango-1.0-0 libcairo-gobject2 libcairo2 libgdk-pixbuf-2.0-0
```

Build and run (the drivers are committed in `tests/setup-page-browser/`, see §6):

```bash
cd <repo> && cargo build && cargo test --no-run
# the unit-test binary of the tailvision bin target:
TV_TEST_BIN=$(cargo test --bin tailvision --no-run --message-format=json 2>/dev/null \
  | python3 -c 'import sys,json
for l in sys.stdin:
    m=json.loads(l)
    if m.get("reason")=="compiler-artifact" and m.get("executable") and m["target"]["kind"]==["bin"]: print(m["executable"])')
export TV_TEST_BIN PLAYWRIGHT_BROWSERS_PATH="$CONNECTED_DEPS_DIR/playwright/browsers"
"$CONNECTED_DEPS_DIR/playwright/venv/bin/python" -I tests/setup-page-browser/drive.py .        # the fixed page
"$CONNECTED_DEPS_DIR/playwright/venv/bin/python" -I tests/setup-page-browser/drive.py "$TMPDIR/before"
#   ^ $TMPDIR/before/web/index.html = `git show 1dad2ef:web/index.html`, the page before the fixes
```

`drive.py <repo> [filter]` serves `<repo>/web/index.html`. A filter runs
only the case groups whose function name contains it, for example
`rogue_f9`.

## 3. How the bridge works

```
 headless Chromium                         drive.py (asyncio)                 console.sh
 ┌──────────────────────────┐   binding   ┌────────────────────┐  pty master ┌────────────────────────────┐
 │ web/index.html           │ __fakeWrite │ per port id: unit  │────────────▶│ /dev/pts/N (slave, raw)    │
 │ navigator.serial = fake  │────────────▶│  Console → pty     │◀────────────│ tailvision unit-test bin   │
 │ (fake_serial.js, init    │◀────────────│  Rogue  → script   │ add_reader  │ serve_on_external_pty      │
 │  script)                 │ __fake.push │ queue → evaluate() │             │ PATH=fakes:…  TV_STATE=…   │
 └──────────────────────────┘  (base64)   └────────────────────┘             └────────────────────────────┘
```

- **Fake port** (`fake_serial.js`, added with `context.add_init_script`, so
  it runs before the page and outside its CSP). `navigator.serial` becomes an
  `EventTarget` whose `requestPort` records the filters and returns the port
  that `__fake.picker` names. `null` makes it throw `NotFoundError`, as a
  cancelled picker does. Each port has a real `ReadableStream` and
  `WritableStream`, so locking behaves as in the browser. A write goes to the
  Playwright binding `__fakeWrite(portId, base64)`. `__fake.push` enqueues the
  unit's bytes. `__fake.unplug`, `__fake.end` and `__fake.readError`
  simulate a lost device (NetworkError plus `disconnect` with `target` = the
  port), the port closing from the unit's side, and a non-fatal BreakError.
  The fake follows Chrome's rules for `close()` with locked streams and for
  `open()` on an open port. Bug P1 depends on these rules.
- **Bridge** (`drive.py` `Console`). Python opens a pty with `pty.openpty()`
  and keeps both ends open. `console.sh` starts the unit-test binary with
  `TV_SETUP_TTY=<slave>` and a clean environment: the fakes first on `PATH`,
  `TV_STATE` pointing at a fresh state directory in `$TMPDIR`, and
  `TAILVISION_NETMGR_SHIM_DNS_CONF` pointing into that directory, so that
  `write_local_dns` never touches `/etc`. Python waits until the slave is
  raw (ECHO and ICANON cleared), as the pty-seam notes ask. Then
  `loop.add_reader` relays the master's output, in order, through one queue
  to `page.evaluate('__fake.push(...)')`. The page's writes go back with
  `os.write(master, …)`. Every bridge case group gets a new console and a new
  state directory. The `nonet` mode (B13) runs the same console with
  `sudo -n unshare -n` in an empty network namespace, dropped back to this
  uid with `setpriv`. There `internet_reachable()` (a TCP connect to
  `login.tailscale.com:443`) fails, so a successful join answers
  `"internet": false`.
- **Fakes** (`fakes/`). `nmcli` serves scan, status and connection add/up
  from state files. A PSK of `wrong-password` makes `con up` fail the way NM
  does ("Secrets were required, but not provided"). A successful `con up`
  writes `wlan0:wifi:connected:<ssid>`. `hostname` and `hostnamectl` read and
  write `state/hostname`. Every call is appended to `state/argv.log`, which
  the cases check (rescan count, `hostnamectl set-hostname tv-desk`). No
  fixture has an IP address. The scan fixture includes `<script>…`,
  `Tom & Jerry <b>"x"</b>`, an escaped colon, a duplicate SSID and a hidden
  one.
- **Rogue units** (`drive.py` `Rogue`). The Python handler gets each request
  object and returns the raw lines to send back, or nothing (silence). Every
  request is recorded, so the cases can check ids and the `psk` sent.
- **Network.** `context.route('**/*')` answers the page URL with the file
  under test, answers `https://login.tailscale.com/*` with a stub, answers
  `https://evil.example/` with a framing page (R19), and **aborts everything
  else**. Every request is recorded. R22 shows that the page loads nothing
  but itself. Timeout cases install Playwright's fake clock
  (`page.clock.install()`) and step it with `run_for`, so 90 s timeouts take
  well under a second.
- **CSP.** The init script records every `securitypolicyviolation`. The
  harness also collects console messages that mention "Content Security
  Policy" or "Refused to". This covers the main page and every popup of
  every case (R23).

## 4. Results per step

The run on the fixed page (`run-after.log`, verbatim):

```text
chromium 161.0.8219.4
PASS  B1 connect (fake picker, real console)  status answered by the real console; picker filter 1d6b:0104, 115200 baud
PASS  B2 scan (auto on connect)  auto scan on connect: 6 networks deduped, strongest first; markup SSIDs shown as text; open net tagged
PASS  B3 rescan  Scan again runs one more nmcli dev wifi list
PASS  B4 masked PSK field  #psk is type=password, autocomplete=new-password; SSID row hidden for a listed net
PASS  B5 join: console rejects a 5-char password (error reply)  a Wi-Fi password is 8 to 63 characters
PASS  B6 join: wrong password (F8: #psk empty after)  could not join "HomeNet": nmcli con failed: simulation: Connection activation failed: Secrets were required, but not provided.
PASS  B7 join: success with Internet  joined (internet: true), step 4 enabled, #psk empty; Enter in #psk submits
PASS  B8 name: rename and invalid name (error reply)  invalid → "a name is 1 to 63 letters, digits and hyphens, not starting or ending with a hyphen"; valid → "Renamed to tv-desk.", hostnamectl ran
PASS  B9 login over the bridge (Tailscale unavailable under cfg(test))  console error shown ("spawn tailscale: No such file or directory (os error 2)"), blank tab closed
PASS  B10 join: Other network (typed SSID)  "Other network…" with a typed SSID joins it
PASS  B11 unplug (disconnect event) and replug  "The USB connection was lost. Plug the unit in again and press Connect."; replug + Connect → "Connected to tv-desk."
PASS  B12 scan fails (error reply)  nmcli -t failed: simulation: Wi-Fi scan failed
PASS  B13 join: no Internet (real console, empty netns)  open network joined in an empty netns → "Connected, but this network does not reach the Internet. Tailscale needs it: pick another network."
PASS  R1 login link opens, poll, Done shows the mcp add command  tab → https://login.tailscale.com/a/abc123 (opener null); poll → Running; mcp add shown; polling stopped
PASS  R2 Copy puts the mcp add command on the clipboard  clipboard = "claude mcp add --transport http tvrogue http://tvrogue/mcp"; label back to Copy after 1.5 s
PASS  R3 "Open the Tailscale page again"  reopen opens the same https link with noopener
PASS  R4 blank tab is written under the CSP, then gets the link  tab text "Getting the Tailscale page fro…", font '16px system-ui', then navigated to the link; no CSP error
PASS  R5 F6 rogue login link: javascript: URL  refused: "The unit sent a login link that is not a Tailscale page, so it was not opened."; blank tab closed; nothing loaded
PASS  R5 F6 rogue login link: another host  refused: "The unit sent a login link that is not a Tailscale page, so it was not opened."; blank tab closed; nothing loaded
PASS  R5 F6 rogue login link: http (not https)  refused: "The unit sent a login link that is not a Tailscale page, so it was not opened."; blank tab closed; nothing loaded
PASS  R5 F6 rogue login link: lookalike host  refused: "The unit sent a login link that is not a Tailscale page, so it was not opened."; blank tab closed; nothing loaded
PASS  R5 F6 rogue login link: credentials in URL  refused: "The unit sent a login link that is not a Tailscale page, so it was not opened."; blank tab closed; nothing loaded
PASS  R5 F6 rogue login link: data: URL  refused: "The unit sent a login link that is not a Tailscale page, so it was not opened."; blank tab closed; nothing loaded
PASS  R6 F8 #psk empty after a failed join  error reply → #psk empty
PASS  R7 F8 #psk empty after a join without Internet  "internet": false → #psk empty
PASS  R8 F8 #psk empty after a join that times out  no answer for 90 s → "The unit did not answer in time. Is it still plugged in?", #psk empty, Join enabled
PASS  R9 F9 rogue mcp_add: shell metacharacters  not shown ("The unit sent an unexpected command, so it is not shown."); Copy puts '' on the clipboard
PASS  R9 F9 rogue mcp_add: newline  not shown ("The unit sent an unexpected command, so it is not shown."); Copy puts '' on the clipboard
PASS  R9 F9 rogue mcp_add: command substitution  not shown ("The unit sent an unexpected command, so it is not shown."); Copy puts '' on the clipboard
PASS  R9 F9 rogue mcp_add: other program  not shown ("The unit sent an unexpected command, so it is not shown."); Copy puts '' on the clipboard
PASS  R9 F9 rogue mcp_add: https/other path  not shown ("The unit sent an unexpected command, so it is not shown."); Copy puts '' on the clipboard
PASS  R10 bad JSON / stray lines before the answer  bad JSON, a non-JSON line and an unknown id are skipped; the real answer is used
PASS  R11 only bad JSON → no answer (timeout)  5 status tries × 3 s, then "The unit does not answer. Is it still starting up? Wait a moment and press Connect again."
PASS  R12 timeout, then Connect again (same port)  "press Connect again" on the same port connects
PASS  R13 error replies (scan, hostname)  scan → "scan: wlan0 is busy"; hostname → "hostnamectl failed: denied"
PASS  R14 line over 64 KiB without newline (buffer cap)  a 70 000-byte line without newline is dropped ("overlong line"), next answer used
PASS  R15 port closed by the unit (stream ends), then Connect again  "The USB connection was lost. Plug the unit in again and press Connect."; Connect again (same port) → "Connected to tvrogue."
PASS  R16 non-fatal read error (BreakError), then Connect again  "The USB connection was lost. Plug the unit in again and press Connect."; Connect again (same port) → "Connected to tvrogue."
PASS  R17 cable pulled while a join waits  pending join ends at once: "The USB connection was lost. Plug the unit in again and press Connect.", Join enabled, #psk empty
PASS  R24 cable pulled while Connect waits for the first answer  message stays "The USB connection was lost. Plug the unit in again and press Connect." after the 15 s of status tries
PASS  R18 port picker cancelled / open fails  picker cancelled → no message; open fails → "Failed to open serial port."; then connects
PASS  R19 frame-buster  framed at another origin → body hidden (display none), no elements left, only the whitespace parsed after the script ('\n\n\n')
PASS  R20 Japanese locale  tvrogue に接続しました。
PASS  R21 no WebSerial (info)  headless shell without the fake: 'serial' in navigator = True; html class=''; unsupported note visible=False
PASS  R22 initial state, no subresource requests  only step 1 active; the page loads nothing but itself
PASS  R23 CSP: no violation or console CSP error in any case above  none seen
46 passed, 0 failed
```

The run on the page as it was at 1dad2ef, with the same drivers. Only the
failures are shown; the other 40 cases pass:

```text
chromium 161.0.8219.4
FAIL  R8 F8 #psk empty after a join that times out  AssertionError: #wifi-msg: 'timeout' !~ 'did not answer in time'
FAIL  R12 timeout, then Connect again (same port)  AssertionError: The port is already open.
FAIL  R15 port closed by the unit (stream ends), then Connect again  AssertionError: The port is already open.
FAIL  R16 non-fatal read error (BreakError), then Connect again  AssertionError: The port is already open.
FAIL  R17 cable pulled while a join waits  AssertionError: still "Joining HomeNet… (up to a minute)" spinning=True, Join disabled=True
FAIL  R24 cable pulled while Connect waits for the first answer  AssertionError: The unit does not answer. Is it still starting up? Wait a moment and press Connect again.
40 passed, 6 failed
```

The steps of the item, mapped to the cases:

| Step | Cases | Result |
|---|---|---|
| connect (port picker faked) | B1, R18 (picker cancelled / open fails), R22 (initial state) | PASS |
| name / rename (+ invalid name, error reply) | B8, R13 | PASS |
| scan, rescan, scan error | B2, B3, B12, R13 | PASS |
| join: success / wrong password / no Internet / Other network / bad password length | B7 / B6 / B13, R7 / B10 / B5 | PASS |
| masked PSK | B4 (`type=password`, `autocomplete=new-password`) | PASS |
| login link | R1, R3, R4 (blank tab under the CSP); B9 (real console: Tailscale unavailable, error shown, tab closed) | PASS |
| mcp add command shown and Copy | R1, R2 | PASS |
| port closed / unplugged | B11 (disconnect + replug), R15 (stream ends), R16 (read error), R17 (pending join), R24 (during Connect) | PASS after fix (R15–R17, R24 failed before) |
| timeout | R8 (join, 90 s), R11 (Connect: 5 × 3 s), R12 (Connect again after no answer) | PASS after fix (R12 failed; R8's message was the bare word "timeout") |
| bad JSON | R10 (stray lines before the answer), R11 (only bad JSON) | PASS |
| error replies | B5, B6, B8, B9, B12, R13 | PASS |
| F6: rogue login URL refused | R5 × 6 (`javascript:`, other host, `http:`, lookalike host, credentials, `data:`) | PASS |
| F8: `#psk` empty after a failed join | B6 (real console), R6 (error reply), R7 (no Internet), R8 (timeout), R17 (unplug) | PASS |
| F9: malicious `mcp_add` neither shown nor copied | R9 × 5 (`;`, newline, `$(…)`, another program, path traversal) | PASS |
| CSP blocks nothing the page needs | R23 (no violation, no console CSP error in any case or popup), R4 (CSSOM writes to the blank tab) | PASS |
| also: frame-buster, Japanese, no WebSerial, buffer cap | R19, R20, R21 (info), R14 | PASS |

## 5. Bugs found and their fixes (`web/index.html`)

**P1: "Connect again" on the same port failed with "The port is already
open." (R12, R15, R16).** After "The unit does not answer… press Connect
again", the page kept the old port open, with its reader locked by the read
loop. Connect called `port.close()`, which Chrome rejects while a stream is
locked (the rejection was swallowed), and then `p.open()` on the same port,
which rejects with `InvalidStateError`. So the retry that the page itself
suggests could never succeed. Unplugging was the only way out. `lost()`
(port closed by the unit, or a non-fatal read error such as a BreakError)
had the same problem: it dropped the references without closing the port, so
Connect on the same port failed the same way.
*Fix.* The page keeps its reader and the `pipeTo` promise. A new `release()`
follows Chrome's documented order: cancel the reader, wait for the pipe,
release the writer's lock, then close the port. Connect waits for any
release still running, releases the old port, and only then opens. The read
loop calls `lost()` only for the port that is still current (`p === port`).
This replaces the `closing` flag, which raced with the read loop's
asynchronous end.

**P2: a request that was waiting when the cable was pulled hung until its
timeout (R17).** `lost()` left `pending` alone. A join stayed at "Joining
HomeNet… (up to a minute)" with its spinner and a disabled Join button for up
to 90 s, and then said "timeout". A login waited for up to 90 s. A late timer
could also overwrite messages after a reconnect.
*Fix.* `release()` settles every pending request at once with the "USB
connection was lost" error. `call()` without a writer fails the same way,
instead of with a `TypeError` about `null`.

**P3: the cable pulled during Connect's first status tries showed "does not
answer" over "connection lost" (R24).** The five status tries ran to the end
against a lost port, and then wrote the misleading "Is it still starting
up?" message.
*Fix.* The tries stop when the port is no longer the one they started on, and
the "lost" message stays.

**P4: a timed-out request showed the bare word "timeout" (R8 before the
fix).** *Fix.* There is a localized message, "The unit did not answer in
time. Is it still plugged in?" (ja: 本体から時間内に応答がありませんでした。つながっているか確かめてください。).

Also in the fix: `lost()` resets `scanned` and `choosing`. After a replug
onto a unit without Wi-Fi, the page then scans again instead of showing the
old list.

Both edits to the inline script came with a new `script-src` hash in the CSP
meta tag (`cargo test --test web_page_csp`). The style is unchanged, and so
is its hash.

Observed, and **not** bugs (no change):

- *Framed page.* It keeps whitespace text nodes (`'\n\n\n'`): the parser adds
  the text after `</script>` once the frame-buster has run. The body is
  `hidden` (`display: none`) and has no elements (R19).
- *Error replies from the console are shown verbatim*, in English, for
  example `could not join "HomeNet": nmcli con failed: simulation: …`. This
  is by design: the page has no translation for the unit's own errors.
- *Under `cfg(test)`, the real console's `login` answers
  `spawn tailscale: No such file or directory (os error 2)`* (the stub path,
  see §1). On a unit, the text is `tailscale`'s own.
- *Headless Chromium has a native `navigator.serial`* (R21), so the "needs
  Chrome or Edge" note stays hidden there, as it should.

## 6. The drivers

Committed in [`tests/setup-page-browser/`](../tests/setup-page-browser/):
`drive.py`, `fake_serial.js`, `console.sh` and `fakes/` (`nmcli`, `hostname`,
`hostnamectl` and the 3-line stubs `wpa_cli`, `wpa_supplicant`, `tailscale`,
`busctl`, `rfkill`, `iw`, `raspi-config`, `udhcpc`). Their README gives the
install and run commands. They are not part of `cargo test`. The files are
the ones quoted in the earlier revision of this section, unchanged (they find
each other through their own directory, so the old `$TMPDIR/tv-page/` path is
now `tests/setup-page-browser/`).

### Rerun note, 2026-12-29 (item page-check-drivers)

Run from the committed files against the tip 6aa7186 (page unchanged since
this report): Playwright 1.66.1, Chromium 161.0.8219.4 (headless shell
v1260) under `$CONNECTED_DEPS_DIR/playwright`, Python 3.12.3, debug unit-test
binary. The image again lacked the libatk/libgbm/... libraries; they were
installed with apt as in §2. Result: **46 passed, 0 failed**, step by step:

| Step | Cases | Result |
|---|---|---|
| Connect | B1, R12, R15, R16, R18, R24 | pass |
| Scan | B2, B3, B12 | pass |
| Masked PSK / Join | B4, B5, B6, B7, B10, B13, R6, R7, R8, R17 | pass (B13 in an empty netns via `sudo -n unshare -n`) |
| Name | B8 | pass |
| Login link | B9, R1, R3, R4, R5 (6 rogue links) | pass (B9: the real console's `tailscale` is unavailable under `cfg(test)`, so the error path is shown, as before) |
| mcp add command | R2, R9 (5 rogue commands) | pass |
| Error states | B11, R10, R11, R13, R14 | pass |
| Page-level | R19 frame-buster, R20 Japanese, R21 no WebSerial (info), R22 no subresource requests, R23 no CSP violation | pass |


## 7. The lock cases (plan #625, item page-lock)

`cargo test --test setup_usb_page` runs `tests/setup_usb_page/driver.py` over
a scripted fake unit inside the page (unit "tailvision-test", code
ABCD-EFGH), headless Chromium, the page under its real URL, everything else
aborted. Python and browser come from `$TV_PLAYWRIGHT_PYTHON`, else from
`$CONNECTED_DEPS_DIR/playwright/venv` (recipe in §2). Without them the test
prints SKIPPED and passes; `TV_REQUIRE_BROWSER=1` makes that a failure.

Cases: L1 locked unit (masked code prompt, reduced Wi-Fi/Tailscale yes/no,
no login link, no scan sent, nothing in web storage or cookies); L2 wrong
code (wait shown, retry disabled for `retry_after_s`); L3 right code (sent
trimmed, status re-run, steps open, no CSP violation); L4 a `locked` reply to
a command shows the prompt; L5 `setup_code` in a status is shown with the
keep-it note. Decision: the code is not remembered in the browser, because
signal-slot.github.io's storage is shared by all the organisation's pages.
The page reads the status as `{"state":{...}}` (open) or as the flat reduced
object (locked), as the wire contract of plan #625 has it.
