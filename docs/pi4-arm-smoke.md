# Pi 4 smoke run of the armhf release binary

Date: 2026-12-14. Read-only run on a Raspberry Pi 4 (not a tailvision unit).
Nothing was installed, no service was touched, no reboot, no sudo.

## What was built

- Commit: `b1dd22d7c4ca3db57b5fd9f1e571d8b7597e1e42` (tip of `main`)
- Command: `cargo build --release --target arm-unknown-linux-musleabihf` (4 min 3 s, rustup target was present)
- Binary: 6,996,416 bytes, sha256 `5cf32248300bb1431a4f585303ffdcfe0d372861467479873a0157c6b84ec5e3`
- `file`: ELF 32-bit LSB executable, ARM, EABI5, statically linked, stripped

## The Pi

- Login: `signal-slot` (uid 1000, not root)
- `uname -a`: `Linux elegance 6.12.62+rpt-rpi-v8 #1 SMP PREEMPT Debian 1:6.12.62-1+rpt1 (2025-12-18) aarch64 GNU/Linux`
- OS: Debian GNU/Linux 13 (trixie), dpkg arch arm64, `getconf LONG_BIT` = 64
- CPU: Cortex-A72 (implementer 0x41, part 0xd08, r0p3), 4 cores, features `fp asimd evtstrm crc32 cpuid`
- So the kernel is 64-bit. AArch32 compat works: the 32-bit static ARM binary ran without any 32-bit libraries installed.

## Commands

A temporary directory came from `mktemp -d` (`/tmp/tmp.4qTXwkmkbs`, on the Pi's own /tmp). The binary was copied there with scp and `chmod +x`.

`--help` printed the usage text (exit 0, all options listed, starts with
"tailvision: a camera-based KVM for AI agents, served over MCP"). `--version` printed `tailvision 0.1.0` (exit 0).

Start command (as run, one line):

```
RUST_LOG=debug PATH=$T/stubs nohup ./tailvision --state-dir $T/state --bind 127.0.0.1:18080 \
  --no-hotspot --no-led --no-gadget --status-file '' \
  --wifi-country-file /nonexistent --hotspot-password-file /nonexistent \
  --usb-ethernet-file /nonexistent --usb-console-file /nonexistent \
  --device /dev/nonexistent-video --camera uvc
```

### The network was kept out of reach

`--no-hotspot` stops the hotspot, but the supervisor still runs `rfkill unblock wifi`
and `nmcli radio wifi on` at start (`netmgr::set_country` / `radio_on`), and polls
`nmcli dev status` every 10 s. No flag turns that off. So the process ran with
`PATH` set to a directory in the temp dir that held only logging no-op stubs
(`rfkill`, `nmcli`, `iw`, `raspi-config`, `wpa_cli`, `ip`, `iptables`, `systemctl` and so on, each just
appends its arguments to a file and exits 1). The calls it made were exactly:

```
rfkill unblock wifi
nmcli radio wifi on
nmcli -t -f DEVICE,TYPE,STATE,CONNECTION dev status
```

None reached the real tools, so Wi-Fi and the network were not touched. This also means
the supervisor's real behaviour with NetworkManager was not exercised. The `--no-hotspot`/`--no-gadget`
flags themselves were used. Worth knowing for the planner: a "no network management" flag does not exist today.

### Startup log (RUST_LOG=debug, colours and timestamps trimmed)

```
INFO  tailvision: generated a new access key; read it on the setup page
INFO  tailvision: camera backend=V4l2
INFO  tailvision: listening bind=127.0.0.1:18080 device=/dev/nonexistent-video state=<tmp>/state
DEBUG tailvision::supervisor: nmcli unavailable error=nmcli -t failed:
INFO  rmcp::...::session::local: create new session session_id="065b4c48-..."
INFO  serve_inner: rmcp::service: Service initialized as server peer_info=... client_info: smoke
WARN  tailvision: HTTP request failed error=open /dev/nonexistent-video: No such file or directory (os error 2)
INFO  tailvision: shutting down        (after SIGTERM)
```

The `?key=` of the /shot.jpg request does not appear anywhere in the log.
`state/config.json` held one field, `mcp_key` (48 characters; not reproduced here).

## Loopback probes (curl -sS -i)

| Probe | Status | Notes |
|---|---|---|
| `GET /` | 403 Forbidden | `content-type: text/plain`; body "The setup page is reachable from the setup hotspot and from the tailnet only." Expected from loopback. |
| `GET /api/state` | 403 Forbidden | same body |
| `POST /mcp` initialize, no bearer | 401 Unauthorized | `www-authenticate: Bearer`; body "unauthorized: set Authorization: Bearer <access key>" |
| `POST /mcp` initialize, with bearer | 200 OK | `content-type: text/event-stream`, `mcp-session-id: <uuid>`; first SSE event, then `data: {"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-03-26","capabilities":{"tools":{}},"serverInfo":{"name":"tailvision","version":"0.1.0",...` followed by the instructions text |
| `GET /shot.jpg?key=<key>` | 500 Internal Server Error | `text/plain`; body "open /dev/nonexistent-video: No such file or directory (os error 2)" (the camera error path) |
| `GET /shot.jpg`, no key | 401 Unauthorized | `www-authenticate: Bearer` |

None of these responses carried `x-frame-options` or `referrer-policy` headers; that
is the open finding F3 in docs/host-audit.md (being fixed in another item).

## Resources and crashes

After the probes: `VmRSS` 6244 kB, `VmHWM` 6244 kB, `VmPeak` 17616 kB, 6 threads, state `Sl`.

SIGILL: **no**. The process stayed up through all probes, no crash, no `undefined instruction`
or SIGILL line in `dmesg` (readable without root; no matches). SIGTERM made it log
"shutting down" and exit within 2 s (clean; `ps` showed it gone).

## Cleanup evidence

After SIGTERM and `rm -rf` of the temp directory:

```
$ ls -d /tmp/tmp.4qTXwkmkbs
ls: cannot access '/tmp/tmp.4qTXwkmkbs': No such file or directory
$ ps -eo pid,comm | grep -i tailvis
no tailvision process
$ ss -ltn | grep 18080
port 18080 free
```

`/var/lib/tailvision` never existed on this Pi and still does not. `systemctl is-active tailvision` was `inactive` before the run.

## What this does and does not prove

- It proves the armhf static musl binary starts, serves HTTP and MCP, and shuts down on a 64-bit Cortex-A72 in AArch32 mode.
- **It does not prove ARMv6 (Pi Zero W, ARM1176) compatibility.** A Cortex-A72 running AArch32 executes ARMv7/ARMv8 AArch32 instructions that an ARMv6 core would raise SIGILL on. An absence of SIGILL here says nothing about the Zero.
- Nothing ran on a Pi Zero or on a tailvision unit.
- Camera (UVC and CSI), the USB gadget, Wi-Fi and the hotspot were not exercised. The network tools were stubbed as described above.
- Track A (the host-audit fixes) is not covered: this binary is the tip at the start, without those fixes.

---

*Note: the following report is from a second, independent read-only smoke
session on the same Pi on 2026-12-14 (18:40–18:42 UTC), running the same
binary (identical sha256). The two reports are separate runs with different
temp dirs (login home instead of /tmp), ports (18089 instead of 18080) and
memory figures; no PATH stubs were used in this one. Both are kept as
recorded.*

## Smoke run: armhf release binary on a Raspberry Pi 4 (resource pi4-elegance)

- Date: 2026-12-14, 18:40–18:42 UTC
- Commit built: `b1dd22d7c4ca3db57b5fd9f1e571d8b7597e1e42`
- Build: `cargo build --release --target arm-unknown-linux-musleabihf` (rustup
  target was installed; finished in 5m34s)
- Binary: 6 996 416 bytes, sha256
  `5cf32248300bb1431a4f585303ffdcfe0d372861467479873a0157c6b84ec5e3`
  (the sha256 on the Pi matched after the copy)

**Outcome in one line:** the armhf binary ran on the Pi 4 under AArch32 compat,
all five loopback probes gave the expected answers, no SIGILL, no crash,
VmRSS 6.3 MB, clean exit on SIGTERM, and nothing was left on the unit.

**Scope.** Nothing ran on a Pi Zero or on any tailvision unit. The camera, the
USB gadget, Wi-Fi and the setup hotspot were **not** exercised. This is a
generic Pi 4 that is not a tailvision unit; it was only used read-only.

### Caveat: this does not prove ARMv6 compatibility

A Cortex-A72 running the AArch32 binary shows that the binary starts and its
code paths work on an ARMv8 core in AArch32 state. It does **not** show that the
binary is safe on an ARMv6 core (Pi Zero W, ARM1176): the A72 executes ARMv7 and
ARMv8 AArch32 instructions that an ARMv6 core would SIGILL on. Only a run on a
real Pi Zero (see `docs/pi-board-check.md`) can show that.

### Host

| Item | Result |
|---|---|
| Login | `signal-slot` (uid 1000, not root; sudo group member, sudo not used) |
| uname | `Linux elegance 6.12.62+rpt-rpi-v8 #1 SMP PREEMPT Debian 1:6.12.62-1+rpt1 (2025-12-18) aarch64 GNU/Linux` |
| OS | Debian GNU/Linux 13 (trixie) |
| Kernel | 64-bit (`getconf LONG_BIT` = 64) |
| CPU | `CPU implementer 0x41`, `CPU part 0xd08` (Cortex-A72), `CPU architecture: 8`, features `fp asimd evtstrm crc32 cpuid` |
| AArch32 compat | yes: the 32-bit musl binary executed |
| tailvision processes before | none |

### Steps and output

Temp dir made with `mktemp -d -p "$HOME" tvsmoke.XXXXXX` (`/home/signal-slot/tvsmoke.hj1SqO`),
binary copied with `scp`, `chmod +x`.

```
$ ./tailvision --version
tailvision 0.1.0
exit=0
$ ./tailvision --help
tailvision: a camera-based KVM for AI agents, served over MCP
Usage: tailvision [OPTIONS]
  ... (35 options: --bind, --device, --state-dir, --no-hotspot, --no-led,
       --no-gadget, --camera, --status-file, --usb-ethernet, ...)
exit=0
```

Start command (flags chosen so it does not touch the unit's network, camera,
gadget or LED):

```
RUST_LOG=debug ./tailvision --bind 127.0.0.1:18089 --state-dir $D/state \
  --no-hotspot --no-led --no-gadget --status-file '' --camera uvc \
  --device $D/nonexistent > $D/log.txt 2>&1
```

Port 18089 was free beforehand. `--usb-ethernet` and `--usb-console` were not
used (they manage networking and the console). Startup log (ANSI colours
stripped):

```
INFO tailvision: generated a new access key; read it on the setup page
INFO tailvision: camera backend=V4l2
WARN tailvision::netmgr: local DNS config error=Permission denied (os error 13) path="/etc/NetworkManager/dnsmasq-shared.d/tailvision.conf"
INFO tailvision: listening bind=127.0.0.1:18089 device=<tmp>/nonexistent state=<tmp>/state
```

Note: even with `--no-hotspot` the program tries to write a NetworkManager
dnsmasq snippet in `/etc`. As a non-root user that write was refused (and only
logged as a warning), so nothing on the unit changed. Run as root it would have
written that file; that is why this smoke run must not use root.

`<state-dir>/config.json` was created with a 48-character `mcp_key`
(the key is not recorded here).

#### Loopback probes (`curl -sS -i`)

| # | Request | Status | Notes |
|---|---|---|---|
| 1 | `GET /` | `403 Forbidden` | `content-type: text/plain; charset=utf-8`; body "The setup page is reachable from the setup hotspot and from the tailnet only." Expected from loopback. |
| 2 | `GET /api/state` | `403 Forbidden` | same body and headers as `/` (expected) |
| 3 | `POST /mcp` initialize, no bearer | `401 Unauthorized` | `www-authenticate: Bearer`; body "unauthorized: set Authorization: Bearer <access key>" |
| 4 | `POST /mcp` initialize, `Authorization: Bearer <mcp_key>` | `200 OK` | `content-type: text/event-stream`, `mcp-session-id: 7740065c-...`; body starts `data: ` then `{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-03-26","capabilities":{"tools":{}},"serverInfo":{"name":"tailvision","version":"0.1.0",...` |
| 5a | `GET /shot.jpg` no key | `401 Unauthorized` | `www-authenticate: Bearer`, same body as probe 3 |
| 5b | `GET /shot.jpg?key=<mcp_key>` | `500 Internal Server Error` | camera error path; body `open <tmp>/nonexistent: No such file or directory (os error 2)`; log line `WARN tailvision: HTTP request failed error=open ...nonexistent: No such file or directory (os error 2)` |

No security headers beyond the above appeared in these responses (no
`x-frame-options`, no `referrer-policy`) at this commit; that is covered by the
separate F3 item. The debug log had no request line that printed the `?key=`.

#### Memory, crashes, shutdown

After the probes: `VmRSS: 6312 kB`, `VmHWM: 6312 kB`, 6 threads, state `Sl`.

- SIGILL: **no**. The process stayed alive through every probe; `dmesg` (readable
  without root) showed only unrelated docker veth lines and no SIGILL or
  undefined-instruction messages (grep count 0).
- SIGTERM: the process exited within one second; last log line
  `INFO tailvision: shutting down`.

#### Cleanup

`rm -rf /home/signal-slot/tvsmoke.hj1SqO` was run. Afterwards:

```
$ ls -d ~/tvsmoke.*
ls: cannot access '/home/signal-slot/tvsmoke.*': No such file or directory
$ ps -eo pid,args | grep [t]ailvision
(no output)
$ ss -ltn | grep -c 18089
0
```

No install, no service, no reboot, no package change, no sudo, no account
created; no files were written outside the temp directory (the only attempted
outside write, the `/etc/NetworkManager` snippet, was denied).
