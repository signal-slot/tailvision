# USB setup console on tailvision-01: login and read-only board check (2026-12-29)

One board session on the farm unit tailvision-01 (LicheeRV Nano W) and its
console adapter `tailvision-01-console` (a YD-ESP32-S3 on the unit's USB-C,
bridging the gadget's CDC ACM port `/dev/ttyGS0` over RFC 2217, 115200 8N1,
reached through connected's serial MCP server). Plan #613, track D.

The unit is in use by the farm, so only commands that change nothing were
sent. What was not run is listed in [section 7](#7-not-run).

This file holds two runs of the same check: the one of 2026-12-29 at
`3a7bf31` (sections 1 to 8 below) and, after it, the
[run of 2026-12-30 at `b469c79`](#usb-setup-console-on-tailvision-01-login-and-read-only-board-check-2026-12-30),
whose headings carry its date.

**Masking.** The transcripts are verbatim except for names and addresses of
the farm's own network, which this repository does not carry:
`<tailnet domain>` (the tailnet's MagicDNS domain), `<ts-ip>` (the unit's
Tailscale address), `<lan-ip>` (its Wi-Fi address), `<farm SSID>` (the network
it is on) and `<SSID n>` (the other networks in range). No password, key or
setup code was sent or printed.

## Verdicts

```
PASS  ttyGS0 login with /boot/usb-console present (after the USB link was re-enumerated; see 3)
PASS  status (JSON and typed)
PASS  scan (JSON; 8 networks)
PASS  login while logged in (JSON and typed; no link, state says Running)
PASS  mcp add (names tailvision-01 and http://tailvision-01.<tailnet>/mcp)
PASS  help
PASS  unknown command (typed and JSON) and bad JSON
PASS  restore (usb-console back, binary as found, ssh, /mcp, login prompt)
NOTE  restore: /usr/bin/tailvision is the binary found at the start, not tailvision.orig (see 1 and 6)
```

## 1. Build and the unit as found

| | |
|---|---|
| Commit built | `3a7bf311bb287ffd83b7596534db959e05909aaf` (tip of `main`) |
| Build | `cargo build --release --target riscv64gc-unknown-linux-musl`, 3 min 58 s |
| New binary | 6056896 bytes, md5 `378f32a014db8d6089e0f1c392c1fdd1` |
| `uname -a` | `Linux tailvision-01 5.10.4-tag-20261109 #19 PREEMPT Tue Nov 10 10:18:34 CST 2026 riscv64 GNU/Linux` |
| `/usr/bin/tailvision` as found | 6029056 bytes, dated 2026-12-27 02:06:34 UTC, md5 `bdbe35176e59c55484d74092d18fa1cf` |
| `/usr/bin/tailvision.orig` | 6482488 bytes, dated 1970-01-01 (the SD image's), md5 `9c9afa0a88e71cf17d54ac9cd89e4d4e` |
| `/etc/inittab` line 21 | `acm::respawn:/bin/sh -c "/etc/ttyGS0_wait.sh; exec /sbin/getty -L ttyGS0 0 vt100 -l /etc/ttyGS0_handler.sh"` |
| `/etc/ttyGS0_wait.sh` | present, 600 bytes, md5 `2107f0d6c88919300363008db8ea556b`, the same as `deploy/lichee/ttyGS0_wait.sh` |
| `/boot/usb-console` | present (0 bytes); `/boot/usb-ethernet` present too |
| S96tailvision arguments | none: no `/etc/default/tailvision`, the process is `/usr/bin/tailvision` |
| `/etc/init.d/S96tailvision` | md5 `f00207a384eaa4beb546dae5aa1be55d`, dated 2026-12-27 02:06:34; older than the tip's (`7c8d467400d0803454b163a55841fe85`): it has no `hand_over_usb_console` |

The inittab already had the merged fix of 549dba3 (the wait in
`/etc/ttyGS0_wait.sh`), so nothing was changed there.

**The binary as found is not `tailvision.orig`.** `.orig` is the binary the SD
image shipped: its `--help` still has `--hotspot-after` and no `--hotspot` or
`--no-usb-setup`, so it is the hotspot-first build. The binary as found was
installed on 2026-12-27 together with `cvi-still`, `S96tailvision` and the
ttyGS0 scripts (same time stamp), and has `--hotspot` and `--no-usb-setup`.
`.orig` was left untouched and the binary as found was kept as
`/usr/bin/tailvision.pre-613`; that copy is what the restore put back
([section 6](#6-restore)).

Install: the new binary was copied over ssh to `/usr/bin/tailvision.new`
(md5 checked on the unit), then `S96tailvision stop`, `mv`, `S96tailvision
start`. The log (`/var/log/messages`; this image has no `logread`) with
`/boot/usb-console` present:

```
INFO tailvision::board: board = LicheeRvNano (model "LicheeRv Nano", from device tree)
INFO tailvision::gadget: USB gadget bound udc="4340000.usb" touch=/dev/hidg0 keyboard=/dev/hidg1
INFO tailvision::setup_lock: setup lock: set up before this version (Tailscale is running); the setup console is locked
INFO tailvision::setup_lock: generated a setup code; read it on the setup page over the tailnet
INFO tailvision: debugging USB Ethernet link enabled
INFO tailvision: listening bind=[::]:80 device=/dev/video0 state=/var/lib/tailvision
INFO tailvision::gadget: USB console on /dev/ttyGS0 (login from inittab)
```

The tip wrote a new file, `/var/lib/tailvision/setup-lock.json` (57 bytes,
mode 0600). Its content was not read. At this commit `src/setup_console.rs`
does not consult the lock: every command below was answered without a code,
although the log says "the setup console is locked".

## 2. Method

Each request was sent with `serial_write` and the answer read with
`serial_expect` / `serial_read`. `>` marks what was sent, with the line
ending; the line below is what came back, with control bytes as the serial
server shows them.

## 3. ttyGS0 login with `/boot/usb-console` present

**PASS**, after the USB link was re-enumerated.

First try, right after the install: nothing passed through the adapter in
either direction.

```
> \r                                → 0 bytes in 15 s
> \r                                → 0 bytes in 8 s
> ^C                                → 0 bytes in 6 s; the getty kept its pid (2131), so the byte did not arrive
on the unit: echo probe-from-board > /dev/ttyGS0   → 0 bytes at the adapter
serial_pulse_line dtr 1000 ms, > \r → 0 bytes in 6 s
on the unit: kill 2131 (init respawned the getty as pid 3055) → 0 bytes in 8 s
tailvision-01-console given back and leased again, > \r → 0 bytes in 8 s
```

During this the unit showed a getty on `/dev/ttyGS0` (pid 2131, running since
2026-12-27 03:49 UTC, stdin, stdout and stderr on the tty), UDC state
`configured`, `full-speed`. tailvision does not re-bind a gadget that is
already bound with the right functions (the configuration's links dated from
boot), so the install had not touched the USB link. A fresh getty printing no
banner rules the getty out: the bytes were lost between the gadget's port and
the adapter.

Then the gadget was detached and bound again, which makes the adapter (the USB
host) enumerate the unit anew:

```
/etc/init.d/S96tailvision stop
echo "" > /sys/kernel/config/usb_gadget/tailvision/UDC     # state: not attached
/etc/init.d/S96tailvision start                            # tailvision binds it again
dmesg: dwc2 4340000.usb: bound driver configfs-gadget
       dwc2 4340000.usb: new device is full-speed
       dwc2 4340000.usb: new address 2
```

The getty (respawned by init as pid 3132) printed its banner by itself, and a
bare Enter gave it again:

```
\r\r\nWelcome to Linux\r\n\rtailvision-01 login: 
> \r
\r\r\nWelcome to Linux\r\n\rtailvision-01 login: 
```

No user name was typed. The log line was
`tailvision::gadget: USB console on /dev/ttyGS0 (login from inittab)`.

So the tip keeps the root login on ttyGS0 when `/boot/usb-console` exists. The
dead link before the re-enumeration is not explained: it was not checked
before the install, so whether it was already dead when the session started is
not known. See the handoff note in [section 8](#8-findings).

## 4. Setup console with `/boot/usb-console` moved aside

```
/etc/init.d/S96tailvision stop
mv /boot/usb-console /boot/usb-console.aside
kill 3132          # the getty whose stdin is /dev/ttyGS0; the unit's S96tailvision predates hand_over_usb_console
/etc/init.d/S96tailvision start
```

After the start: init had respawned the `acm` line, which sat in
`/etc/ttyGS0_wait.sh` (no getty), and only tailvision (pid 3248) had
`/dev/ttyGS0` open. Log:

```
INFO tailvision::gadget: USB gadget bound udc="4340000.usb" touch=/dev/hidg0 keyboard=/dev/hidg1
INFO tailvision::setup_console: USB setup console ready tty="/dev/ttyGS0"
INFO tailvision: listening bind=[::]:80 device=/dev/video0 state=/var/lib/tailvision
```

The port is quiet until something is typed: `serial_read` for 3 s gave 0 bytes.

### 4.1 JSON lines

**status — PASS**

```
> {"cmd":"status","id":1}\r
{"id":1,"ok":true,"state":{"hostname":"tailvision-01","login":{"error":null,"url":null,"waiting":false},"mcp_add":"claude mcp add --transport http tailvision-01 http://tailvision-01.<tailnet domain>/mcp","product":"tailvision","tailscale":{"dns_name":"tailvision-01.<tailnet domain>","ip":"<ts-ip>","running":true,"state":"Running"},"version":"0.1.0","wifi":{"hotspot":false,"ip":"<lan-ip>","ssid":"<farm SSID>","state":"connected"}}}\r\n
```

The request was not echoed; the id came back.

**scan — PASS** (8 networks, strongest first, the unit's own network first)

```
> {"cmd":"scan","id":2}\r
{"id":2,"networks":[{"secure":true,"signal":100,"ssid":"<farm SSID>"},{"secure":true,"signal":64,"ssid":"<SSID 2>"},{"secure":true,"signal":58,"ssid":"<SSID 3>"},{"secure":true,"signal":56,"ssid":"<SSID 4>"},{"secure":true,"signal":48,"ssid":"<SSID 5>"},{"secure":true,"signal":44,"ssid":"<SSID 6>"},{"secure":true,"signal":42,"ssid":"<SSID 7>"},{"secure":true,"signal":26,"ssid":"<SSID 8>"}],"ok":true}\r\n
```

The unit stayed on its network through the scan (the later commands and ssh
answered; `wpa_cli status` afterwards: `wpa_state=COMPLETED`, same SSID).

**login while logged in — PASS** (`"url":null`, state `Running`, no login started)

```
> {"cmd":"login","id":3}\r
{"id":3,"ok":true,"state":{"hostname":"tailvision-01","login":{"error":null,"url":null,"waiting":false},"mcp_add":"claude mcp add --transport http tailvision-01 http://tailvision-01.<tailnet domain>/mcp","product":"tailvision","tailscale":{"dns_name":"tailvision-01.<tailnet domain>","ip":"<ts-ip>","running":true,"state":"Running"},"version":"0.1.0","wifi":{"hotspot":false,"ip":"<lan-ip>","ssid":"<farm SSID>","state":"connected"}},"url":null}\r\n
```

**mcp add — PASS.** There is no command of its own for it: it is the `mcp_add`
field of the state (above) and the `Claude:` line of the typed `status`
(below). Both read
`claude mcp add --transport http tailvision-01 http://tailvision-01.<tailnet domain>/mcp`:
the server name is the unit's host name, and the URL is the unit's tailnet DNS
name (the same as `tailscale.dns_name`) with `/mcp`.

**unknown command — PASS**

```
> {"cmd":"reboot","id":4}\r
{"error":"bad command: unknown variant `reboot`, expected one of `status`, `scan`, `wifi`, `hostname`, `login`","id":4,"ok":false}\r\n
```

**bad JSON — PASS**

```
> {"cmd":"status"\r
{"error":"bad JSON: EOF while parsing an object at line 1 column 15","ok":false}\r\n
```

### 4.2 Typed words

Typed input is echoed, then answered.

**status — PASS**

```
> status\r
status\r\ntailvision tailvision-01 (0.1.0)\r\nWi-Fi:     <farm SSID> (<lan-ip>)\r\nTailscale: on your tailnet as tailvision-01.<tailnet domain>\r\nClaude:    claude mcp add --transport http tailvision-01 http://tailvision-01.<tailnet domain>/mcp\r\n
```

**login while logged in — PASS** (the status again, no link, no wait)

```
> login\r
login\r\n
\r\ntailvision tailvision-01 (0.1.0)\r\nWi-Fi:     <farm SSID> (<lan-ip>)\r\nTailscale: on your tailnet as tailvision-01.<tailnet domain>\r\nClaude:    claude mcp add --transport http tailvision-01 http://tailvision-01.<tailnet domain>/mcp\r\n
```

**help — PASS**

```
> help\r
help\r\nCommands:\r\n  (Enter)  guided setup: name, Wi-Fi, Tailscale\r\n  status   what the unit is connected to\r\n  wifi     join a Wi-Fi network\r\n  name     rename the unit\r\n  login    add the unit to your tailnet\r\n  help     this list\r\nCtrl-C stops a step.\r\n
```

**unknown command — PASS**

```
> bogus\r
bogus\r\nunknown command "bogus"; type help, or press Enter to set up\r\n
```

**Ctrl-C at the idle console** (no step running):

```
> ^C
^C\r\n
```

No empty line was sent, so the guided setup never started.

## 5. The unit after the commands

Before the restore: `hostname` and `/boot/hostname` both `tailvision-01`;
`tailscale status` showed the node as `tailvision-01`; `wpa_cli status`:
`wpa_state=COMPLETED` on `<farm SSID>`. Nothing was joined, renamed or logged
out.

## 6. Restore

**PASS**, with the binary as found (not `.orig`).

```
/etc/init.d/S96tailvision stop
mv /boot/usb-console.aside /boot/usb-console
cp -p /usr/bin/tailvision.pre-613 /usr/bin/tailvision
rm -f /var/lib/tailvision/setup-lock.json        # the file the tip had created
/etc/init.d/S96tailvision start
```

| Check | Result |
|---|---|
| `/boot/usb-console` | present; `/boot/usb-console.aside` gone |
| `md5sum /usr/bin/tailvision` | `bdbe35176e59c55484d74092d18fa1cf`, equal to the binary found at the start (`tailvision.pre-613`) |
| `md5sum /usr/bin/tailvision.orig` | `9c9afa0a88e71cf17d54ac9cd89e4d4e`, untouched; **not** equal to `/usr/bin/tailvision` |
| Log | `tailvision::gadget: USB console on /dev/ttyGS0 (login from inittab)` |
| getty | `/sbin/getty -L ttyGS0 0 vt100 -l /etc/ttyGS0_handler.sh` back by itself (the wait script saw the marker within 5 s) |
| ttyGS0 login prompt on the adapter | banner by itself, and again after a bare Enter: `\r\r\nWelcome to Linux\r\n\rtailvision-01 login: ` |
| `ssh root@tailvision-01 true` | exit status 0 |
| `/mcp` through connected's MCP path to `http://tailvision-01/mcp` | `list_formats` answered: `0 : imx708_wide [2304x1296 10-bit RGGB] (cvi i2c-4 0x1a)` |
| `/mcp` on the unit (`curl` to `http://127.0.0.1/mcp` with the unit's key, not printed) | `initialize`: HTTP 200, `"protocolVersion":"2025-06-18"`, `"serverInfo":{"name":"tailvision","version":"0.1.0",…}`; `notifications/initialized`: 202; `tools/list`: `calibrate_camera capture_debug list_formats press_key record swipe take_screenshot tap type_text` |
| `/mcp` without a key | `401 unauthorized: set Authorization: Bearer <access key>` |

The task machine does not resolve `tailvision-01` for plain HTTP, so `/mcp`
was checked through connected's MCP path and on the unit itself.

Why not `.orig`: the plan says to put `tailvision.orig` back, on the reading
that `.orig` is what the unit ran before this check. On this unit it is the SD
image's hotspot-first binary ([section 1](#1-build-and-the-unit-as-found)).
Putting it on the farm unit would have replaced a newer build with one that
raises the setup hotspot after 60 s without a network. The unit was left
exactly as found instead.

Left on the unit by this check: `/usr/bin/tailvision.pre-613` (a copy of the
binary as found, same md5 as `/usr/bin/tailvision`). Nothing else was added;
`/etc/inittab`, `/etc/ttyGS0_wait.sh` and `/etc/init.d/S96tailvision` were not
changed.

## 7. Not run

- **`wifi` / join and `hostname` / `name` / rename**, as JSON or typed, and
  the guided setup (Enter): each would take the farm unit off its Wi-Fi or its
  tailnet name. The owner ran them on another unit (commit 422c918).
- **The typed `wifi` step up to its prompt** (it scans and lists before it
  asks): not sent, since the next line typed there is a join. The scan was
  checked with the JSON `scan` only; there is no typed `scan` word.
- **A login that produces a link**: the unit is on the tailnet, so only the
  already-logged-in answer was seen. No logout.
- **The setup page in a browser against the board** (WebSerial over the real
  cable): the adapter is the USB host here, not a PC.
- **Any Pi path**: there is no Pi Zero on the farm.
- **The tip's `S96tailvision`** (`hand_over_usb_console`, 3a7bf31): the unit
  kept its installed script, and the getty was ended by hand in section 4.
- **A reboot** of the unit, and the tip's behaviour across one.
- **tailvision-02**: not touched (plan #472).

## 8. Findings

1. With `/boot/usb-console` present the tip leaves ttyGS0 to the inittab
   login; without it the tip serves the setup console there, quiet until
   typed to. Both hold on the board.
2. All read-only commands answer as `src/setup_console.rs` says, as JSON and
   typed. The `claude mcp add` command names `tailvision-01` and the unit's
   tailnet URL.
3. At the start of the session no byte passed between `/dev/ttyGS0` and the
   console adapter in either direction, with the UDC `configured` and a getty
   on the port. Detaching and binding the gadget again (a new enumeration by
   the adapter) brought it back, and it stayed up through two more tailvision
   restarts. Cause not found; it may be the adapter's USB host side. Whoever
   next finds this console silent can try the same before suspecting the
   unit's getty.
4. The tip logs "the setup console is locked" on a unit that is already on a
   tailnet, while the console at this commit answers everything without a
   code (the lock core of 75c78bb is not wired into `setup_console.rs` yet).
   Expected at this commit, but the log line is ahead of the behaviour.
5. `/usr/bin/tailvision.orig` on tailvision-01 is the SD image's binary, not
   "the binary before the last install". A plan that says "put `.orig` back"
   downgrades the unit to the hotspot-first build.

---

# USB setup console on tailvision-01: login and read-only board check (2026-12-30)

One board session on the farm unit tailvision-01 (LicheeRV Nano W) and its
console adapter `tailvision-01-console` (a YD-ESP32-S3 on the unit's USB-C,
bridging the gadget's CDC ACM port `/dev/ttyGS0` on TCP 35934, RFC 2217,
115200 8N1, reached through connected's serial MCP server). Plan #613,
track D, item board-01.

The unit is in use by the farm, so only commands that change nothing were
sent. What was not run is listed in [section 7](#7-not-run-2026-12-30).

**Masking.** The transcripts are verbatim except for names and addresses of
the farm's own network, which this repository does not carry:
`<tailnet domain>` (the tailnet's MagicDNS domain), `<ts-ip>` (the unit's
Tailscale address), `<lan-ip>` (its Wi-Fi address), `<farm SSID>` (the network
it is on) and `<SSID n>` (the other networks in range). No password, key or
setup code was sent or printed.

## Verdicts (2026-12-30)

```
PASS  ttyGS0 login with /boot/usb-console present (tip binary; banner and login prompt on TCP 35934)
PASS  status (JSON and typed)
PASS  scan (JSON; 6 networks)
PASS  login while logged in (JSON and typed; no link, state Running)
PASS  mcp add (names tailvision-01 and http://tailvision-01.<tailnet domain>/mcp)
PASS  help
PASS  unknown command (typed and JSON) and bad JSON
PASS  restore (/boot/usb-console back, binary as found, ssh, /mcp, ttyGS0 login prompt)
NOTE  restore: /usr/bin/tailvision is the binary found at the start, which is not tailvision.orig (see 1 and 6)
```

## 1. Build and the unit as found (2026-12-30)

| | |
|---|---|
| Commit built | `b469c7923ab9ccc83734eeb55ca56a5baf5fabdb` (tip of `main`) |
| Build | `cargo build --release --target riscv64gc-unknown-linux-musl`, 2 min 33 s |
| New binary | 6113064 bytes, md5 `3f6103a442724f65243dd57ed0446f56`, sha256 `b0474715db1ec26407c00b4384a53b44c8d771cc50162ed90d5facc40426edd0` |
| `uname -a` | `Linux tailvision-01 5.10.4-tag-20261109 #19 PREEMPT Tue Nov 10 10:18:34 CST 2026 riscv64 GNU/Linux` |
| `/usr/bin/tailvision` as found | 6072632 bytes, dated 2026-12-29 09:24:01 UTC, md5 `b424c971fb37ea97ff129b8029e7f3a8` |
| `/usr/bin/tailvision.orig` | 6482488 bytes, dated 1970-01-01 (the SD image's), md5 `9c9afa0a88e71cf17d54ac9cd89e4d4e`; existed, left untouched |
| `/etc/inittab` line 21 | `acm::respawn:/bin/sh -c "/etc/ttyGS0_wait.sh; exec /sbin/getty -L ttyGS0 0 vt100 -l /etc/ttyGS0_handler.sh"` (110 characters) |
| `/etc/ttyGS0_wait.sh` | present, 600 bytes, md5 `2107f0d6c88919300363008db8ea556b` (the tip's `deploy/lichee/ttyGS0_wait.sh` is `027a2ed87793b9262d43fc39bfe5f980`) |
| `/boot/usb-console` | present (0 bytes); `/boot/usb-ethernet` present too |
| S96tailvision arguments | none: no `/etc/default/tailvision`, the process is `/usr/bin/tailvision` |
| `/etc/init.d/S96tailvision` | md5 `f00207a384eaa4beb546dae5aa1be55d`; older than the tip's (`cce5875faaaf18b1a997f66a4efa1953`): it has no `hand_over_usb_console` |
| `/var/lib/tailvision/setup-lock.json` | present (57 bytes, mode 0600, dated 2026-12-29 06:02); not read |

**The inittab line.** The unit has the wait script of 549dba3 (the line is
short enough for sysvinit and the login appears, see section 3), so nothing
was changed. It is the form before getty-marker-recheck: there is no
`test -e /boot/usb-console &&` between the wait script and the getty.
`deploy/install-lichee.sh` at this commit rewrites exactly such a line, but
the install script was not run here: only the binary was replaced.

**The binary as found is not `tailvision.orig`.** `.orig` is the binary the SD
image shipped: its `--help` has `--hotspot-after` but neither `--hotspot` nor
`--no-usb-setup`, so it is the hotspot-first build. The binary as found was
installed on 2026-12-29 and has both flags. Beside it the unit carries 14
other `tailvision.pre*` / `.prev*` copies left by earlier work; none equals
the binary as found. `.orig` was left untouched; the binary as found was kept
as `/usr/bin/tailvision.pre-board01` for the session and put back at the end
([section 6](#6-restore-2026-12-30)).

Before anything was installed, a bare Enter on the adapter gave the getty's
banner (`\r\r\nWelcome to Linux\r\n\rtailvision-01 login: `), so the console
link was alive at the start of the session.

Install: the new binary was copied over ssh to `/usr/bin/tailvision.new`
(md5 checked on the unit: `3f6103a442724f65243dd57ed0446f56`), then
`/etc/init.d/S96tailvision stop`, `mv` to `/usr/bin/tailvision`,
`/etc/init.d/S96tailvision start`. The log (`/var/log/messages`), time stamps
cut, with `/boot/usb-console` present:

```
WARN tailvision: RUST_LOG="info,rmcp=warn" has per-target directives, which this build cannot apply; using the most verbose level, info, for everything
INFO tailvision::board: board = LicheeRvNano (model "LicheeRv Nano", from device tree)
INFO tailvision: CSI camera model=0 : imx708_wide [2304x1296 10-bit RGGB] (cvi i2c-4 0x1a) autofocus=true program="cvi-still"
INFO tailvision::gadget: USB gadget bound udc="4340000.usb" touch=/dev/hidg0 keyboard=/dev/hidg1
INFO tailvision: debugging USB Ethernet link enabled
INFO tailvision: listening bind=[::]:80 device=/dev/video0 state=/var/lib/tailvision
INFO tailvision::gadget: USB console on /dev/ttyGS0 (login from inittab)
INFO tailvision::supervisor: status LED enabled
```

The getty on ttyGS0 (pid 4027, stdin, stdout and stderr on `/dev/ttyGS0`)
kept its pid through the restart, and tailvision did not have the port open.

## 2. Method (2026-12-30)

Each request was sent with `serial_write` and the answer read with
`serial_expect` / `serial_read`. `>` marks what was sent, with the line
ending; the lines below it are what came back, with control bytes as the
serial server shows them.

## 3. ttyGS0 login with `/boot/usb-console` present (2026-12-30)

**PASS.** With the tip running and the marker present:

```
> \r
\r\r\nWelcome to Linux\r\n\rtailvision-01 login: 
```

No user name was typed (root's password is not on the farm; the prompt is the
proof). The log line was
`tailvision::gadget: USB console on /dev/ttyGS0 (login from inittab)`. No
inittab fix was needed and none was applied.

## 4. Setup console with `/boot/usb-console` moved aside (2026-12-30)

```
/etc/init.d/S96tailvision stop
mv /boot/usb-console /boot/usb-console.aside
/etc/init.d/S96tailvision start
```

Nothing else was done by hand. The tip stopped the getty itself
(`stop_ttygs0_getty` in `src/main.rs`); the unit's older `S96tailvision` has
no part in it. Log:

```
INFO tailvision::gadget: USB gadget bound udc="4340000.usb" touch=/dev/hidg0 keyboard=/dev/hidg1
INFO tailvision: debugging USB Ethernet link enabled
INFO tailvision: listening bind=[::]:80 device=/dev/video0 state=/var/lib/tailvision
INFO tailvision: stopped a login holding the USB serial port pid=4027
INFO tailvision::supervisor: status LED enabled
INFO tailvision::setup_console: USB setup console ready tty="/dev/ttyGS0"
```

Twelve seconds after the start: init had respawned the `acm` line, which sat
in `/etc/ttyGS0_wait.sh` (`/bin/sh -c /etc/ttyGS0_wait.sh; exec /sbin/getty …`
and its `ttyGS0_wait.sh` child, no getty), and a walk over every
`/proc/<pid>/fd` found `/dev/ttyGS0` open only in tailvision (two
descriptors). The UDC state was `configured`.

The port is quiet until something is sent: `serial_read` for 3 s gave 0 bytes.
No banner, no prompt.

### 4.1 JSON lines (2026-12-30)

**status — PASS**

```
> {"cmd":"status","id":1}\r
{"id":1,"ok":true,"state":{"hostname":"tailvision-01","login":{"error":null,"url":null,"waiting":false},"mcp_add":"claude mcp add --transport http tailvision-01 http://tailvision-01.<tailnet domain>/mcp","product":"tailvision","tailscale":{"dns_name":"tailvision-01.<tailnet domain>","ip":"<ts-ip>","running":true,"state":"Running"},"version":"0.1.0","wifi":{"hotspot":false,"ip":"<lan-ip>","ssid":"<farm SSID>","state":"connected"}}}\r\n
```

The request was not echoed; the id came back.

**scan — PASS** (6 networks, strongest first, the unit's own network first)

```
> {"cmd":"scan","id":2}\r
{"id":2,"networks":[{"secure":true,"signal":100,"ssid":"<farm SSID>"},{"secure":true,"signal":66,"ssid":"<SSID 2>"},{"secure":true,"signal":64,"ssid":"<SSID 3>"},{"secure":true,"signal":52,"ssid":"<SSID 4>"},{"secure":true,"signal":28,"ssid":"<SSID 5>"},{"secure":true,"signal":24,"ssid":"<SSID 6>"}],"ok":true}\r\n
```

The unit stayed on its network through the scan: the later commands and ssh
answered, and `wpa_cli -i wlan0 status` afterwards said `wpa_state=COMPLETED`.

**login while logged in — PASS** (`"url":null`, state `Running`, no login started)

```
> {"cmd":"login","id":3}\r
{"id":3,"ok":true,"state":{"hostname":"tailvision-01","login":{"error":null,"url":null,"waiting":false},"mcp_add":"claude mcp add --transport http tailvision-01 http://tailvision-01.<tailnet domain>/mcp","product":"tailvision","tailscale":{"dns_name":"tailvision-01.<tailnet domain>","ip":"<ts-ip>","running":true,"state":"Running"},"version":"0.1.0","wifi":{"hotspot":false,"ip":"<lan-ip>","ssid":"<farm SSID>","state":"connected"}},"url":null}\r\n
```

**mcp add — PASS.** It has no command of its own: it is the `mcp_add` field of
the state (above) and the `Claude:` line of the typed `status` and `login`
(below). All four read
`claude mcp add --transport http tailvision-01 http://tailvision-01.<tailnet domain>/mcp`:
the server name is the unit's host name, and the URL is `http://`, the unit's
tailnet DNS name (the same string as `tailscale.dns_name`, no trailing dot)
and `/mcp`.

**unknown command — PASS**

```
> {"cmd":"reboot","id":4}\r
{"error":"bad command: unknown variant `reboot`, expected one of `status`, `scan`, `wifi`, `hostname`, `login`","id":4,"ok":false}\r\n
```

**bad JSON — PASS** (no id to give back)

```
> {"cmd":"status"\r
{"error":"bad JSON: EOF while parsing an object at line 1 column 15","ok":false}\r\n
```

### 4.2 Typed words (2026-12-30)

Typed input is echoed, then answered.

**status — PASS**

```
> status\r
status\r\ntailvision tailvision-01 (0.1.0)\r\nWi-Fi:     <farm SSID> (<lan-ip>)\r\nTailscale: on your tailnet as tailvision-01.<tailnet domain>\r\nClaude:    claude mcp add --transport http tailvision-01 http://tailvision-01.<tailnet domain>/mcp\r\n
```

**login while logged in — PASS** (the status again; no link, no wait)

```
> login\r
login\r\n\r\ntailvision tailvision-01 (0.1.0)\r\nWi-Fi:     <farm SSID> (<lan-ip>)\r\nTailscale: on your tailnet as tailvision-01.<tailnet domain>\r\nClaude:    claude mcp add --transport http tailvision-01 http://tailvision-01.<tailnet domain>/mcp\r\n
```

**help — PASS**

```
> help\r
help\r\nCommands:\r\n  (Enter)  guided setup: name, Wi-Fi, Tailscale\r\n  status   what the unit is connected to\r\n  wifi     join a Wi-Fi network\r\n  name     rename the unit\r\n  login    add the unit to your tailnet\r\n  help     this list\r\nCtrl-C stops a step.\r\n
```

**unknown command — PASS**

```
> bogus\r
bogus\r\nunknown command "bogus"; type help, or press Enter to set up\r\n
```

After it the port was quiet again (0 bytes in 3 s). No empty line was sent, so
the guided setup never started, and no Ctrl-C was needed.

## 5. The unit after the commands (2026-12-30)

Before the restore: `hostname` and `/boot/hostname` both `tailvision-01`;
`tailscale status --self` showed the node as `tailvision-01`;
`wpa_cli -i wlan0 status`: `wpa_state=COMPLETED`. Nothing was joined, renamed
or logged out. `/var/lib/tailvision/setup-lock.json` was byte-for-byte the
copy taken before the install (`cmp`), so the tip did not rewrite it.

## 6. Restore (2026-12-30)

**PASS**, with the binary as found (not `.orig`).

```
/etc/init.d/S96tailvision stop
mv /boot/usb-console.aside /boot/usb-console
cp -p /usr/bin/tailvision.pre-board01 /usr/bin/tailvision
/etc/init.d/S96tailvision start
```

| Check | Result |
|---|---|
| `/boot/usb-console` | present; `/boot/usb-console.aside` gone |
| `md5sum /usr/bin/tailvision` | `b424c971fb37ea97ff129b8029e7f3a8`, equal to the binary found at the start |
| `md5sum /usr/bin/tailvision.orig` | `9c9afa0a88e71cf17d54ac9cd89e4d4e`, untouched; **not** equal to `/usr/bin/tailvision`, as at the start |
| Log | `tailvision::gadget: USB console on /dev/ttyGS0 (login from inittab)` |
| getty | `/sbin/getty -L ttyGS0 0 vt100 -l /etc/ttyGS0_handler.sh` (pid 3979) back by itself: the waiting `acm` line saw the marker |
| ttyGS0 login prompt on TCP 35934 | the banner by itself, and again after a bare Enter: `\r\r\nWelcome to Linux\r\n\rtailvision-01 login: ` |
| `ssh root@tailvision-01 true` | exit status 0 |
| `/mcp` through connected's MCP path to `http://tailvision-01/mcp` | `list_formats` answered: `0 : imx708_wide [2304x1296 10-bit RGGB] (cvi i2c-4 0x1a)` |
| `/mcp` on the unit (`curl` to its own port 80 with the unit's key, not printed) | `initialize`: `HTTP/1.1 200 OK`, `"protocolVersion":"2025-06-18"`, `"serverInfo":{"name":"tailvision"`, `"version":"0.1.0"`; `notifications/initialized`: 202; `tools/list`: `calibrate_camera capture_debug list_formats press_key record swipe take_screenshot tap type_text` |
| `/mcp` without a key | 401 |
| `/etc/inittab`, `/etc/ttyGS0_wait.sh`, `/etc/init.d/S96tailvision` | unchanged (same line, same md5 as in section 1) |

The task machine does not resolve `tailvision-01` for plain HTTP (`curl` from
it got no connection), so `/mcp` was checked through connected's MCP path and
on the unit itself.

Why not `.orig`: the plan says to put `tailvision.orig` back, on the reading
that `.orig` is what the unit ran before this check. On this unit it is the SD
image's hotspot-first binary ([section 1](#1-build-and-the-unit-as-found-2026-12-30)),
several builds older than what the farm runs on it. Putting it there would
have downgraded the farm unit; the unit was left exactly as found instead.

Left on the unit by this check: nothing. The session's copies
(`/usr/bin/tailvision.pre-board01`, `setup-lock.json.pre-board01`) were
removed after the md5 check, and `/usr/bin/tailvision.new` became the
installed file and was then overwritten by the restore.

## 7. Not run (2026-12-30)

- **`wifi` / join and `hostname` / `name` / rename**, as JSON or typed, and
  the guided setup (Enter, `setup`): each would take the farm unit off its
  Wi-Fi or its tailnet name. The owner ran them on tailvision-3e4f (commit
  422c918).
- **The typed `wifi` step up to its prompt** (it scans and lists before it
  asks): not sent, since the next line typed there is a join. The scan was
  checked with the JSON `scan` only; there is no typed `scan` word.
- **A login that produces a link**, and logout: the unit is on the tailnet, so
  only the already-logged-in answer was seen.
- **The setup page in a browser against the board** (WebSerial over the real
  cable): the adapter is the USB host here, not a PC with a browser.
- **Any Pi path**: there is no Pi Zero on the farm.
- **`deploy/install-lichee.sh` and the tip's init scripts** (`S96tailvision`
  with `hand_over_usb_console`, the inittab line with the marker re-check):
  only the binary was installed.
- **The setup lock** (`src/setup_lock.rs`): no code was typed and the lock
  file was not read.
- **A reboot** of the unit, an unplug of its cable, and the tip's behaviour
  across either.
- **tailvision-02**: not touched (plan #472).

## 8. Findings (2026-12-30)

1. With `/boot/usb-console` present the tip leaves ttyGS0 to the inittab
   login; without it the tip serves the setup console there, quiet until
   something is sent. Both hold on the board.
2. All read-only commands answer as `src/setup_console.rs` says, as JSON and
   typed. The `claude mcp add` command names `tailvision-01` and the unit's
   tailnet URL.
3. The tip alone takes the port from a running getty: with the unit's older
   `S96tailvision` (no `hand_over_usb_console`) and the older inittab line,
   the binary logged `stopped a login holding the USB serial port pid=4027`,
   and afterwards only tailvision held `/dev/ttyGS0`. Putting the marker back
   and restarting brought the getty back without touching init.
4. The unit has a setup lock file and Tailscale is `Running`, yet every
   command above was answered without a code: at this commit
   `src/setup_console.rs` does not consult `src/setup_lock.rs`.
5. `/usr/bin/tailvision.orig` on tailvision-01 is the SD image's binary, not
   "the binary before this install". A plan step that says "put `.orig` back"
   would downgrade the unit to the hotspot-first build.
6. The installed `/etc/inittab` line is the 549dba3 form without the marker
   re-check of getty-marker-recheck.
