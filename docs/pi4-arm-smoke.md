# Pi 4 smoke run of the armhf release binary

Date: 2026-12-20. Read-only run on a Raspberry Pi 4 (not a tailvision unit).
Nothing was installed, no service was touched, no reboot, no sudo, no account created.
Nothing was run on a Pi Zero or on a tailvision unit.

## What was built

- Commit: `d9e3bcd9678f8b0ba646daf547e641b84a30f566` (tip of `main`)
- Command: `cargo build --release --target arm-unknown-linux-musleabihf` (7 min 24 s, rustup target was present)
- Binary: 7,201,104 bytes, sha256 `b106a5fc403cb04c923c888c06f5120ba8b106ad54dd158f1b782d0ac2e001bb`
- `file`: ELF 32-bit LSB executable, ARM, EABI5, statically linked, stripped

## The Pi

- Login: `signal-slot` (uid 1000, not root)
- `uname -a`: `Linux elegance 6.12.62+rpt-rpi-v8 #1 SMP PREEMPT Debian 1:6.12.62-1+rpt1 (2025-12-18) aarch64 GNU/Linux`
- OS: Debian GNU/Linux 13 (trixie), dpkg arch arm64, `getconf LONG_BIT` = 64
- CPU: Cortex-A72 (implementer 0x41, part 0xd08, r0p3), 4 cores, features `fp asimd evtstrm crc32 cpuid`
- The kernel is 64-bit. AArch32 compat works: the 32-bit static ARM binary ran with no 32-bit libraries installed.
- `systemctl is-active tailvision` was `inactive`; `/var/lib/tailvision` does not exist.

## Commands

`mktemp -d` gave `/tmp/tmp.QaMmGquDxn` (the Pi's own /tmp). The binary was copied there with scp and `chmod +x`.

`./tailvision --help` printed the usage text (exit 0, starts with "tailvision: a camera-based KVM for
AI agents, served over MCP"). `./tailvision --version` printed `tailvision 0.1.0` (exit 0).
Both also print one log line first, on stderr: `INFO tailvision::board: board = RaspberryPi (model "Raspberry Pi 4 Model B Rev 1.4", from device tree)`.

Start command (as run):

```
RUST_LOG=debug PATH=$T/stubs /usr/bin/nohup ./tailvision --state-dir $T/state --bind 127.0.0.1:18080 \
  --no-hotspot --no-led --no-gadget --status-file '' \
  --wifi-country-file /nonexistent --hotspot-password-file /nonexistent \
  --usb-ethernet-file /nonexistent --usb-console-file /nonexistent \
  --device /dev/nonexistent-video --camera uvc
```

### The network was kept out of reach

`--no-hotspot` stops the hotspot, but the supervisor still runs `rfkill unblock wifi` and
`nmcli radio wifi on` at start and polls `nmcli dev status` every 10 s. No flag turns that off.
So the process ran with `PATH` set to a directory in the temp dir holding only logging stubs
(`rfkill`, `nmcli`, `iw`, `raspi-config`, `wpa_cli`, `ip`, `iptables`, `systemctl`, `hostnamectl`, `tailscale`;
each appends its arguments to a file and exits 1). Calls seen before shutdown: `rfkill unblock wifi`,
`nmcli radio wifi on` (the stub log lost the command names, only the arguments were kept).
None reached the real tools, so Wi-Fi and the network were not touched. A "no network management"
flag does not exist today.

### Startup log (RUST_LOG=debug, colours trimmed, lines cut)

```
INFO  tailvision::board: board = RaspberryPi (model "Raspberry Pi 4 Model B Rev 1.4", from device tree)
INFO  tailvision: generated a new access key; read it on the setup page
INFO  tailvision: camera backend=V4l2
INFO  tailvision: listening bind=127.0.0.1:18080 device=/dev/nonexistent-video state=/tmp/tmp.QaMmGquDxn/state
INFO  rmcp::...::session::local: create new session session_id="41fc29ec-..."
INFO  serve_inner: rmcp::service: Service initialized as server peer_info=... 
WARN  tailvision: HTTP request failed error=open /dev/nonexistent-video: No such file or directory (os error 2)
INFO  tailvision: shutting down        (after SIGTERM)
```

The `?key=` of the /shot.jpg request does not appear in the log (`grep -c 'key='` = 0).
`state/config.json` held the 48-character `mcp_key` (not reproduced here).

## Loopback probes (curl -sS -i)

Every response below carried `x-frame-options: DENY`, `content-security-policy: frame-ancestors 'none'`
and `referrer-policy: no-referrer`.

| Probe | Status | Notes |
|---|---|---|
| `GET /` | 403 Forbidden | `content-type: text/plain; charset=utf-8`; body "The setup page is reachable from the setup hotspot and from the tailnet only." Expected from loopback. |
| `GET /api/state` | 403 Forbidden | same body |
| `POST /mcp` initialize, no bearer | 401 Unauthorized | `www-authenticate: Bearer`; body "unauthorized: set Authorization: Bearer <access key>" |
| `POST /mcp` initialize, with bearer | 200 OK | `content-type: text/event-stream`, `mcp-session-id: <uuid>`; first SSE events, then `data: {"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-03-26","capabilities":{"tools":{}},"serverInfo":{"name":"tailvision","version":"0.1.0",...` then the instructions text |
| `GET /shot.jpg?key=<key>` | 500 Internal Server Error | `text/plain`; body "open /dev/nonexistent-video: No such file or directory (os error 2)" (the camera error path) |
| `GET /shot.jpg`, no key | 401 Unauthorized | `www-authenticate: Bearer` |

## Resources and crashes

After the probes: `VmRSS` 6340 kB, `VmHWM` 6340 kB, `VmPeak` 17816 kB, 6 threads, state `S`.

SIGILL: **no**. The process stayed up through all probes. `dmesg` is readable without root and
had no `sigill` / `undefined instr` / `tailvision` lines. SIGTERM made it log "shutting down" and
exit within 2 s (clean; `ps -p` showed it gone).

## Cleanup evidence

```
$ rm -rf /tmp/tmp.QaMmGquDxn
$ ls -d /tmp/tmp.QaMmGquDxn
ls: cannot access '/tmp/tmp.QaMmGquDxn': No such file or directory
$ ps -eo pid,comm | grep -i tailvis        # no output, exit 1
$ ss -ltn | grep 18080                      # no output, exit 1 (port free)
$ ls -d /var/lib/tailvision
ls: cannot access '/var/lib/tailvision': No such file or directory
$ systemctl is-active tailvision
inactive
```

## What this does and does not prove

- It proves the armhf static musl binary starts, serves HTTP and MCP, and shuts down on a 64-bit Cortex-A72 in AArch32 mode.
- **It does not prove ARMv6 (Pi Zero W, ARM1176) compatibility.** A Cortex-A72 running AArch32 executes ARMv7/ARMv8 AArch32 instructions that an ARMv6 core would raise SIGILL on. An absence of SIGILL here says nothing about the Zero.
- Nothing ran on a Pi Zero or on a tailvision unit.
- Camera (UVC and CSI), the USB gadget, Wi-Fi and the hotspot were not exercised. The network tools were stubbed as described above.
