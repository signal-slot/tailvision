# Pi 4 smoke run of the armhf release binary

Date: 2026-12-20. Read-only run on a Raspberry Pi 4 (not a tailvision unit).
Nothing was installed, no service was touched, no reboot, no sudo, no account created.
Nothing was run on a Pi Zero or on a tailvision unit.

## What was built

- Commit: `24ac25acdcc9` (tip of `main`)
- Command: `cargo build --release --target arm-unknown-linux-musleabihf` (2 min 25 s, the rustup target was present)
- Binary: 7,201,104 bytes, sha256 `856797b52361060a91c216f696d203797c885535206ae60dc76bdf5597d827f0`
- `file`: ELF 32-bit LSB executable, ARM, EABI5, statically linked, stripped

## The Pi

- Login: `signal-slot` (uid 1000, not root)
- `uname -a`: `Linux elegance 6.12.62+rpt-rpi-v8 #1 SMP PREEMPT Debian 1:6.12.62-1+rpt1 (2025-12-18) aarch64 GNU/Linux`
- OS: Debian GNU/Linux 13 (trixie), `getconf LONG_BIT` = 64
- CPU: Cortex-A72 (implementer 0x41, part 0xd08, r0p3), features `fp asimd evtstrm crc32 cpuid`
- The kernel is 64-bit. AArch32 compat works: the 32-bit static ARM binary ran with no 32-bit libraries installed.

## Commands

A temporary directory came from `mktemp -d` (`/tmp/tmp.LyHTysaspe`, on the Pi's own /tmp). The binary was copied there with scp and `chmod +x`.

`--help` printed the usage text (exit 0; it starts with "tailvision: a camera-based KVM for AI agents, served over MCP"
and lists all options). `--version` printed `tailvision 0.1.0` (exit 0). Both also print the new startup line
`INFO tailvision::board: board = RaspberryPi (model "Raspberry Pi 4 Model B Rev 1.4", from device tree)` on stderr.

Start command (as run):

```
RUST_LOG=debug PATH=$T/stubs /usr/bin/nohup ./tailvision --state-dir $T/state --bind 127.0.0.1:18080 \
  --no-hotspot --no-led --no-gadget --status-file '' \
  --wifi-country-file /nonexistent --hotspot-password-file /nonexistent \
  --usb-ethernet-file /nonexistent --usb-console-file /nonexistent \
  --device /dev/nonexistent-video --camera uvc
```

### The network was kept out of reach

`--no-hotspot` stops the hotspot, but the supervisor still runs `rfkill unblock wifi`
and `nmcli radio wifi on` at start, and polls `nmcli dev status` every 10 s. No flag turns that off.
So `PATH` pointed at a directory in the temp dir holding only logging no-op stubs
(`rfkill`, `nmcli`, `iw`, `raspi-config`, `wpa_cli`, `ip`, `iptables`, `systemctl`; each appends its
arguments to a file and exits 1). Calls recorded over the ~10 minute run:

```
      1 nmcli radio wifi on
     60 nmcli -t -f DEVICE,TYPE,STATE,CONNECTION dev status
      1 rfkill unblock wifi
```

None reached the real tools, so Wi-Fi and the network were not touched (and the supervisor's real
NetworkManager behaviour was not exercised). A "no network management" flag does not exist today.

### Startup log (RUST_LOG=debug, timestamps trimmed, repeated lines folded)

```
INFO  tailvision::board: board = RaspberryPi (model "Raspberry Pi 4 Model B Rev 1.4", from device tree)
INFO  tailvision: generated a new access key; read it on the setup page
INFO  tailvision: camera backend=V4l2
INFO  tailvision: listening bind=127.0.0.1:18080 device=/dev/nonexistent-video state=<tmp>/state
INFO  rmcp::...::session::local: create new session session_id="36b5c46c-..."
INFO  serve_inner: rmcp::service: Service initialized as server peer_info=... 
WARN  tailvision: HTTP request failed error=open /dev/nonexistent-video: No such file or directory (os error 2)
DEBUG tailvision::supervisor: nmcli unavailable error=nmcli -t failed:     (every 10 s, 60 times)
DEBUG rmcp::transport::worker: worker quit with reason: IdleTimeout(300s)
INFO  tailvision: shutting down        (after SIGTERM)
```

The `?key=` of the /shot.jpg request does not appear in the log (0 matches for the key).
`state/config.json` held `mcp_key` (48 characters; not reproduced here).

## Loopback probes (curl -sS -i)

| Probe | Status | Notes |
|---|---|---|
| `GET /` | 403 Forbidden | `content-type: text/plain`; body "The setup page is reachable from the setup hotspot and from the tailnet only." Expected from loopback. |
| `GET /api/state` | 403 Forbidden | same body |
| `POST /mcp` initialize, no bearer | 401 Unauthorized | `www-authenticate: Bearer`; body "unauthorized: set Authorization: Bearer <access key>" |
| `POST /mcp` initialize, with bearer | 200 OK | `content-type: text/event-stream`, `mcp-session-id: <uuid>`; body starts with an empty SSE event, then `data: {"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-03-26","capabilities":{"tools":{}},"serverInfo":{"name":"tailvision","version":"0.1.0",...` |
| `GET /shot.jpg?key=<key>` | 500 Internal Server Error | `text/plain`; body "open /dev/nonexistent-video: No such file or directory (os error 2)" (the camera error path) |
| `GET /shot.jpg`, no key | 401 Unauthorized | `www-authenticate: Bearer` |

Every response, including the 401/403/500 ones, carried `x-frame-options: DENY`,
`content-security-policy: frame-ancestors 'none'` and `referrer-policy: no-referrer`.

## Resources and crashes

After the probes: `VmRSS` 6336 kB, `VmHWM` 6336 kB, `VmPeak` 17816 kB, 6 threads, state `S`.
Just before SIGTERM, about 10 minutes later: `VmRSS` 6304 kB, `VmHWM` 6304 kB.

SIGILL: **no**. The process stayed up for the whole run, with no crash, and `dmesg` (readable without root)
had no `undefined instruction`, `sigill` or `tailvision` lines. SIGTERM made it log "shutting down" and exit
within 2 s (clean; `pgrep` found nothing afterwards).

## Cleanup evidence

After SIGTERM and `rm -rf` of the temp directory:

```
$ ls -d /tmp/tmp.LyHTysaspe
ls: cannot access '/tmp/tmp.LyHTysaspe': No such file or directory
$ ps -eo pid,comm | grep -i tailvis
no_tailvision_process
$ ss -ltn | grep 18080
port_free
$ ls /var/lib/tailvision
ls: cannot access '/var/lib/tailvision': No such file or directory
$ systemctl is-active tailvision
inactive
```

`/var/lib/tailvision` did not exist before and does not now; the unit was `inactive` before and after.

## What this does and does not prove

- It proves the armhf static musl binary starts, serves HTTP and MCP, and shuts down on a 64-bit Cortex-A72 in AArch32 mode.
- **It does not prove ARMv6 (Pi Zero W, ARM1176) compatibility.** A Cortex-A72 running AArch32 executes ARMv7/ARMv8 AArch32 instructions that an ARMv6 core would raise SIGILL on. An absence of SIGILL here says nothing about the Zero.
- Nothing ran on a Pi Zero or on a tailvision unit.
- Camera (UVC and CSI), the USB gadget, Wi-Fi and the hotspot were not exercised. The network tools were stubbed as described above.
- Nothing from Track A (the host-audit setup-server fixes) is claimed here beyond the headers observed above.
