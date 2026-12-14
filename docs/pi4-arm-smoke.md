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
