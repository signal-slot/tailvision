# arm-unknown-linux-musleabihf release build on a real ARM CPU (reTerminal CM4)

**What this is: a smoke run of the Pi Zero build on a real Cortex-A72
(ARMv8) CPU running AArch32 user code. It is a CM4 real-CPU run, not a
Pi Zero board result.** It says nothing about Wi-Fi, the hotspot, the USB
gadget, the camera, the Zero's ARMv6 core, its 512 MB of RAM or its
single-core speed. Those stay open. Section 5 of `host-audit.md` is the
qemu-user figure this is compared against.

Date of the run: 2026-12-15. Source: `main` at b1dd22d.

## Unit and build

| Item | Value |
| --- | --- |
| Unit | Seeed reTerminal, Raspberry Pi Compute Module 4 Rev 1.0, 4 GB RAM (3790 MB seen), 4 cores |
| OS / kernel | Raspberry Pi OS arm64 (trixie), `Linux 6.12.47+rpt-rpi-v8 aarch64`, userland is 64-bit (`getconf LONG_BIT` = 64), no `/lib/ld-linux-armhf.so.3` |
| CPU | `CPU architecture: 8`, Features `fp asimd evtstrm crc32 cpuid` (Cortex-A72) |
| 32-bit execution | Works. The binary is static musl, so it needs no 32-bit loader or libc on the unit. |
| Build | `cargo build --release --target arm-unknown-linux-musleabihf` on the host (4m38s) |
| Binary | `target/arm-unknown-linux-musleabihf/release/tailvision`, **6,996,416 bytes** (6.67 MiB) |
| sha256 | `5cf32248300bb1431a4f585303ffdcfe0d372861467479873a0157c6b84ec5e3` |

`tailvision --help` ran straight after the `scp`; there was no
exec-format error, so the kernel has AArch32 EL0 (compat) support. The
rpi5 retry is not needed.

## Safety reading before the run

The unit is a working machine on the tailnet (NetworkManager and
tailscaled are active, the hostname is `reterminal`). The code was read to
see what `--no-hotspot` still does:

- `ensure_unique_hostname` (`src/supervisor.rs`) runs regardless of
  `--no-hotspot`. It only renames a host whose name is `tailvision` or
  `tailvision-xxxx`. `reterminal` is not, so nothing is renamed.
- `netmgr::write_local_dns` runs at start and tries to write
  `/etc/NetworkManager/dnsmasq-shared.d/tailvision.conf` when NM is the
  manager. Run as `pi` (not root) it fails with a logged warning. Run as
  root it would have created a file under `/etc`, so the run was kept
  unprivileged on purpose.
- The supervisor loop reads `nmcli`/`tailscale status` (read only). It
  calls `rescan` only when offline with no hotspot; the unit was online
  over `eth0`, and `--no-hotspot` makes the offline decision `Wait`.
- Flags chosen to keep the run away from hardware: `--no-led` (the ACT
  LED), `--no-gadget`, `--status-file ""` (default is under
  `/boot/firmware`), `--camera uvc --device /dev/video0` (the unit has
  `/dev/video10..31` ISP/codec nodes but no `/dev/video0`, so there is no
  camera, nothing is opened read or write, and libcamera is not probed).

## Command

Run as user `pi`, in a `mktemp -d` directory under `/tmp` on the unit,
foreground process (started by a script in the same directory, nohup, no
tty), nothing installed:

```
./tailvision --no-hotspot --bind 127.0.0.1:18080 --state-dir $D/state \
  --no-led --no-gadget --camera uvc --device /dev/video0 --status-file ""
```

Polling used `curl` against `127.0.0.1:18080`: `GET /api/state` and
`POST /mcp tools/list` (Bearer key from `state/config.json`, session id
from `initialize`) every ~3 s for 600 s.

## Results

| Check | Result (CM4 real CPU, not Pi Zero) |
| --- | --- |
| Startup | Listening 100-200 ms after exec (`ready after ~2 x100ms` polls). Log: `generated a new access key`, `camera backend=V4l2`, `WARN local DNS config ... Permission denied` (expected, see above), `listening bind=127.0.0.1:18080`. No panic. |
| State dir | `config.json`, mode 0600, 67 bytes; holds the 48-character access key. |
| `initialize` | 200 as SSE, `mcp-session-id` header, `serverInfo` tailvision 0.1.0, protocol 2025-03-26. |
| `tools/list` | 200, the tool list including `calibrate_camera`, `capture_debug`, `list_formats`, `press_key`, `swipe`, `take_screenshot` (all tool schemas returned, about 6 kB read). |
| `list_formats` call | JSON-RPC error `-32603` `open /dev/video0: No such file or directory (os error 2)`. Clean error, no hang. |
| `take_screenshot` call | Same `-32603` error and message. |
| `GET /shot.jpg` (Bearer), `/shot.jpg?key=`, `/screen.jpg` (Bearer) | `500`, body `open /dev/video0: No such file or directory (os error 2)`. Each logged one `WARN HTTP request failed`. |
| `/mcp`, `/shot.jpg` without a key | `401`, `WWW-Authenticate: Bearer`. |
| `GET /` and `GET /api/state` from loopback | **`403`** `The setup page is reachable from the setup hotspot and from the tailnet only.`, with and without a Bearer key. Loopback counts as "other" in `web::require_key`/`classify`, and only `/mcp` and `*.jpg` accept the key. |
| Setup page content, `/api/state` JSON | **Not observed.** Both need a hotspot or tailnet peer address, and the run was bound to loopback only, as instructed. Binding to the unit's tailnet address would have exposed the access key (in `/api/state`, see host-audit handoffs F1/F2) to the tailnet, so that was not done. |
| Network side effects | None seen: hostname unchanged, no `nmcli` change, no file written outside the temp dir. |
| SIGTERM | Log `INFO shutting down`, exit status **0**, **26 ms** from `kill -TERM` to process gone. |
| After | No tailvision or helper process, nothing on :18080 (`ps`/`ss`), temp dir removed. |

Polling (a `/api/state` 403, and an authenticated `tools/list`, every
~3 s) produced about 200 rounds with no log lines and no errors.

## RSS and CPU over 10 minutes

Idle apart from polling; process `/proc/<pid>/status` and `stat`
(CLK_TCK = 100). One sample every ~30 s. The first sample (t=0) was
taken after the functional checks above, about 1 s after start.

| t (s) | VmRSS kB | VmHWM kB | utime | stime | threads | fds |
| --- | --- | --- | --- | --- | --- | --- |
| 0 | 6664 | 6664 | 1 | 1 | 6 | 10 |
| 30 | 6764 | 6900 | 5 | 4 | 5 | 10 |
| 61 | 6776 | 6952 | 10 | 6 | 5 | 10 |
| 92 | 6776 | 7128 | 12 | 9 | 5 | 10 |
| 120 | 6776 | 7128 | 15 | 11 | 5 | 10 |
| 151 | 6796 | 7128 | 18 | 13 | 5 | 10 |
| 181 | 6800 | 7128 | 22 | 15 | 5 | 10 |
| 212 | 6800 | 7128 | 27 | 17 | 5 | 10 |
| 240 | 6800 | 7128 | 29 | 20 | 5 | 10 |
| 271 | 6780 | 7128 | 33 | 22 | 5 | 10 |
| 302 | 6800 | 7128 | 35 | 25 | 5 | 10 |
| 332 | 6800 | 7128 | 39 | 27 | 5 | 10 |
| 360 | 6800 | 7128 | 42 | 29 | 5 | 10 |
| 391 | 6800 | 7128 | 44 | 33 | 5 | 10 |
| 422 | 6800 | 7128 | 49 | 34 | 5 | 10 |
| 452 | 6800 | 7128 | 52 | 36 | 5 | 10 |
| 480 | 6780 | 7128 | 55 | 38 | 5 | 10 |
| 511 | 6800 | 7128 | 58 | 41 | 5 | 10 |
| 542 | 6800 | 7128 | 61 | 44 | 5 | 10 |
| 572 | 6800 | 7128 | 65 | 45 | 5 | 10 |
| 600 | 6800 | 7128 | 69 | 46 | 5 | 10 |

- RSS is flat at about 6.8 MB (peak 7.1 MB) and does not climb: no leak
  seen with this polling load. File descriptors stay at 10.
- CPU: 115 ticks = 1.15 s in 600 s, about 0.19% of one core. Almost all
  of it is `curl` request handling plus the supervisor tick, and the
  polling itself costs most of it. This is a Cortex-A72 at its CM4 clock,
  many times faster than a Zero's ARM1176/A53; it does not predict the
  Zero.
- `VmSize` (read at about 100 s) was 17,792 kB, `VmData` 10,992 kB.
- A separate earlier launch (killed by my script bug, same binary)
  showed the same picture: 5,536 kB RSS right after start and 3 `HTTP
  request failed` warnings from the camera-missing `.jpg` requests.
  Nothing there changes the figures above.

## Comparison with `docs/host-audit.md` section 5 (qemu-user)

| Figure | qemu-user (host-audit) | CM4 real CPU (this run) | Why they differ |
| --- | --- | --- | --- |
| arm binary size | 6,897,248 bytes | 6,996,416 bytes (+99,168, +1.4%) | A different commit: this is b1dd22d, which has the rmcp 3.9.0 bump and later code. The host-audit figure predates it. Same target and profile. |
| arm VmRSS at start | 15.7 MB at 8 s | 6.7 MB at ~1 s, 6.8 MB later | The qemu number is qemu's own process RSS, which includes the emulator, the translation cache and the guest memory. The real figure is the process alone. |
| arm VmHWM | 15.7 MB | 7.1 MB | Same reason. |
| arm VmSize | 4.9 GB | 17.8 MB | qemu reserves a large guest address space; the 4.9 GB was a mapping figure. |
| Startup | Not timed | Ready within 200 ms | Not comparable. |

Host-audit called the qemu RSS an upper bound for the board; that holds
(about 2.3x too high here). The real figure is still a CM4 AArch32-on-A72
figure: a 32-bit musl build has the same pointer width as on the Zero, so
the heap should look similar there, but allocator behaviour on the ARMv6
core, and the camera path's buffers, are not measured. The loaded case
(capture, JPEG encode, setup page) was not run: with no camera, none of
it executes.

## Differences and faults found

No fault in the binary. Behaviour matched the code and the tests
(loopback 403, key-gated `/mcp` and `.jpg`, camera errors as clean 500 and
`-32603`, graceful SIGTERM). Observations for the planner, none a change
made here:

1. **Handoff (low severity, `src/netmgr.rs`, `write_local_dns`, and
   `src/supervisor.rs`, `ensure_unique_hostname`): `--no-hotspot` is
   documented as "Never raise the setup hotspot (for development
   machines)", but a development machine still gets its hostname renamed
   (if it is called `tailvision*`) and, as root with NetworkManager, a
   file written under `/etc/NetworkManager/dnsmasq-shared.d/`.** It was
   harmless here only because the run was unprivileged. Failing-test
   sketch: with `cli.no_hotspot = true` and a fake root directory for
   `LOCAL_DNS_CONF`, call the start-up sequence and assert that the file is
   not created and `set_hostname` is not called. This needs the paths to
   be injectable, which is a `src/` change and is left to the owners of
   those files.
2. The setup page and `/api/state` cannot be smoke-tested from loopback.
   A `--bind` loopback run plus a `curl` can only prove the 403. Test
   idea for whoever owns `web.rs`: a documented dev switch (or a test
   using the existing `classify` seam) that treats loopback as the setup
   client, so CI and board smoke runs can read `/api/state`.
3. `--camera auto` was not used on purpose; the CSI probe path on a CM4
   (libcamera, `rpicam-still`) is untested here.

## Not done

Capture, JPEG encode, screen detection, lens correction, the setup page
body, `/api/state` body, Wi-Fi/hotspot/NetworkManager control, Tailscale,
the USB gadget, the status LED, and anything on a Pi Zero or Zero 2 W.
