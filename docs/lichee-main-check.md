# LicheeRV Nano main-tip board check (tailvision-01)

Date: 2026-12-15, 03:35–03:58 UTC. Unit: tailvision-01 (LicheeRV Nano W, SG2002, board
model `LicheeRv Nano`, Camera Module 3 Wide, tailvision SD image). Main tip: b1dd22d.
Host: x86_64 Linux 6.8, `cargo build --release --target riscv64gc-unknown-linux-musl`
(rust-lld, 5m45s).

**The unit was never rebooted or power-cycled** (`uptime`: up 14:29 at the start, up 14:51 at the end).
**/usr/bin/cvi-still was left alone** (sha256 9894165d…0e0819e before and after; the
existing /usr/bin/cvi-still.orig and /usr/bin/tailvision.orig from earlier plans were not touched).
Touch and keyboard: **not run** (console adapter on the USB port, no DUT).

## Builds and shas

| File | sha256 |
|---|---|
| built `target/riscv64gc-unknown-linux-musl/release/tailvision` (6580024 B) | `2b6632ee1395571d5b4158324f2641a12ba1d3b7ffc02bca0ad56bac3133cf25` |
| `deploy/lichee/S95tailscaled` | `2aec4d35cd96b09b3e0060fc53b7cccf2b853ea40856c9ac49e89b9b40301642` |
| `deploy/lichee/S96tailvision` | `e5fc791ca075fb7549814a4a6db15bd4e61def61c49c2e2d11cba69cebea04bc` |

The build is byte-identical to the binary the unit already ran, and both init scripts on
the unit already equal `deploy/lichee/`: the unit was already at main-tip content. The
install was still done as written (backup with `cp -p`, scp, `chmod 755`, `mv`, sha check),
so the files were in effect replaced by identical copies.

| Unit file | baseline (03:35, before anything) | installed (03:41) | post-restore (03:57) |
|---|---|---|---|
| /usr/bin/tailvision | `2b6632ee1395571d5b4158324f2641a12ba1d3b7ffc02bca0ad56bac3133cf25` | same | `2b6632ee1395571d5b4158324f2641a12ba1d3b7ffc02bca0ad56bac3133cf25` |
| /etc/init.d/S95tailscaled | `2aec4d35cd96b09b3e0060fc53b7cccf2b853ea40856c9ac49e89b9b40301642` | same | `2aec4d35cd96b09b3e0060fc53b7cccf2b853ea40856c9ac49e89b9b40301642` |
| /etc/init.d/S96tailvision | `e5fc791ca075fb7549814a4a6db15bd4e61def61c49c2e2d11cba69cebea04bc` | same | `e5fc791ca075fb7549814a4a6db15bd4e61def61c49c2e2d11cba69cebea04bc` |

Baseline and post-restore match. Modes 0755 root:root; `cp -p` also brought back the original
mtimes (Dec 14 01:37). The backup of the binary was named `/usr/bin/tailvision.maincheck.orig`,
because `/usr/bin/tailvision.orig` already existed (sha 8086f4f3…, another plan's) and must not
be overwritten. The init scripts were backed up as `S95tailscaled.orig` and `S96tailvision.orig`.
All three backups were deleted after the shas matched.

Baseline state: `led-user` trigger `[none]` (brightness 1 while tailvision ran, the state file
`/run/tailvision/led-original` = `led-user / none / 0`); `mmc0::` `[mmc0]`, `mmc1::` `[mmc1]`;
configfs gadget `tailvision` bound to `4340000.usb` with hid.touch, hid.keyboard, ecm.usb0
and acm.gs0; `aicwf_dbg_level` = 3; no cvi-still running; one S96 loop (pid 1285) and one
tailvision (pid 1286); no /etc/default/tailvision; /boot/firmware absent. tailvision logs to
syslog via `logger -t tailvision` and goes to /var/log/messages. The image has no `logread`.
A raw frame (`take_screenshot raw=true`, 2304x1296) came through before the install, after the
S96 restarts and after the restore. `http://tailvision-01/shot.jpg` could not be fetched from
the task machine (the host name does not resolve there; only ssh is forwarded). From the unit
itself, `wget http://127.0.0.1/shot.jpg` answers 401, so the MCP server's take_screenshot was used.

## Per-commit results

| Commit / owning file | Commands run (on the unit, `ssh root@tailvision-01`) | Observed | Verdict |
|---|---|---|---|
| 83b70f3 `src/led.rs` (LED keeps the original trigger across unclean exits) | A (the board's own state): `S96tailvision stop`, then read `/sys/class/leds/led-user/{trigger,brightness}`, `S96tailvision start`, `kill -9 $(pidof tailvision)`, wait for the respawn, `S96tailvision stop`, read again and `ls /run/tailvision/led-original`. B (a non-`none` original): `echo heartbeat > /sys/class/leds/led-user/trigger`, start, `kill -9`, respawn, clean stop, read trigger and state file, then `echo none > trigger; echo 0 > brightness` (back to the board's state). C (kernel cross-check): `echo heartbeat > trigger; echo 0 > brightness`, then read the trigger. | led-user has no `timer` trigger, so tailvision takes the soft-blink path (trigger `none`, toggles brightness). A: before `[none] b=0`; after `kill -9`, state file `led-user/none/0` survived and the respawn kept it; clean stop gave `[none] b=0` and removed the file. B: the state file recorded `heartbeat`, survived `kill -9`, and the respawned run kept `heartbeat` as the original (not its own `none`). **But after the clean stop the trigger was `[none]`, not `[heartbeat]`.** C shows why: on this kernel, writing brightness 0 removes the active trigger (`[heartbeat]` → `[none]`), and writing 1 keeps it. `Drop` writes the trigger first, then (soft path) the recorded brightness `0`. | **fault** for the clean-exit restore of a non-`none` trigger on the soft-blink path. The unclean-exit persistence works. On this image the original is `none`, so the fault does not show here. |
| 0cddbae `src/gadget.rs` (half-built gadget rebuilt; a failed fresh build removed) | `S96tailvision stop`; `echo "" > .../tailvision/UDC`; remove the links, `configs/c.1`, the functions and the strings, then `rmdir` the gadget. (`rmdir functions/acm.gs0` blocked until the getty on /dev/ttyGS0 was killed, `kill 1138`; inittab respawns it.) Then `mkdir` gadget, idVendor/idProduct, `strings/0x409` + serialnumber, `functions/hid.touch`, `configs/c.1/strings/0x409`, with no links and no UDC; `S96tailvision start`. Read `UDC`, `configs/c.1` links, `functions`, `/dev/ttyGS0`, `/dev/hidg*`, `ip addr show usb0` and the log; on the console adapter, send Enter and `serial_expect "login: "`. | Log: `WARN tailvision::gadget: USB gadget left half built; rebuilding`, then `INFO tailvision::gadget: USB gadget bound udc="4340000.usb" touch=/dev/hidg0 keyboard=/dev/hidg1`, `USB console on /dev/ttyGS0`, and `USB Ethernet gadget link up (10.42.1.1/24)`. UDC `4340000.usb`; links acm.gs0, ecm.usb0, hid.keyboard and hid.touch; serial `tailvision-01`, manufacturer `Signal Slot Inc.`; /dev/ttyGS0 and /dev/hidg0/1 present; getty on ttyGS0 respawned. The console adapter (TCP 35934) printed a fresh `Welcome to Linux / tailvision-01 login:`. | **works** (half-built rebuild). The failed-fresh-build cleanup is **not run**: making `build()` fail midway on real configfs needs a code change or a fault injection that configfs does not offer. Host test `failed_fresh_build_is_removed` covers it. |
| 27a036b `src/supervisor.rs` (no instant setup hotspot after an unwatched stretch) | Read the log only: `grep -iE "hotspot\|go online\|saved network\|offline" /var/log/messages*`; `cat /boot/tailvision-status.txt`. The unit went through 9 tailvision starts (S96 start/restart/respawns) during this check. | No hotspot, go-online or offline lines in either log file. Status: `wifi: connected ORBI47`, `online: true`, `tailscale: Running`. Each start came up online. No offline tick happened after a stretch the loop did not watch, so `grace_start` never got an `Offline` sample to judge. | **not run**: the unit never went offline, and forcing that (dropping Wi-Fi, forcing the hotspot) is forbidden. The only observation: no spurious hotspot across 9 starts while online. |
| 54d53cd `src/board.rs` (boot_dir() falls back to /boot only on a LicheeRV Nano) | `cat /proc/device-tree/model`; `ls -d /boot/firmware`; `/usr/bin/tailvision --help \| grep /boot`; `ls -l --full-time /boot/tailvision-status.txt` | Model `LicheeRv Nano`; /boot/firmware absent; defaults `/boot/hotspot-password`, `/boot/wifi-country`, `/boot/tailvision-status.txt`, `/boot/usb-ethernet`, `/boot/usb-console`. The status file was rewritten at 03:54:46 by the running main-tip binary. | **works**: boot_dir() resolves to `/boot`, as expected for a LicheeRV Nano without /boot/firmware. |
| 0745005 `deploy/lichee/S96tailvision` (grace wait, single loop, cvi-still cleanup, AIC level retry) | `time /etc/init.d/S96tailvision stop` (idle); `echo 7 > /sys/module/aic8800_fdrv/parameters/aicwf_dbg_level; time S96tailvision start; cat aicwf_dbg_level`; `time S96tailvision restart`; a second `start` while running; `ps w`; a stop fired as soon as `pidof cvi-still` saw a capture (started by `take_screenshot`); `ps w` after it. | Idle stop: 1.21 s, 0.15 s and 1.17 s. Start: 0.02 s, and AIC level 7 → 3 right after start (no background retry needed; `tailvision-aic.pid` absent). Restart: 1.18 s, then exactly one loop (`{S96tailvision}` pid 1362), one tailvision and one logger. Second start: `already running (pid 1362)`, process list unchanged. Stop during a capture (cvi-still pid 1579): 4.50 s, inside the 5 s grace (`shutting down` 03:54:50.59, capture finished 03:54:54, stop returned 03:54:55). Afterwards no cvi-still, no tailvision and no loop. The pid files were removed and `tailvision.stop` was present. | **works** |
| fed7b02 `deploy/lichee/S95tailscaled` (waits for tailscaled to exit) | Console: Enter on tailvision-01-console gave `tailvision-01 login:`. root has a password (`/etc/shadow` hash `$5$…`), not in the farm, so there is no console root shell, and stopping the real tailscaled over ssh is forbidden. Instead, the installed `/etc/init.d/S95tailscaled` was run on the unit against stand-in daemons, with its documented overrides: `DAEMON=/tmp/s95check/{slow,deaf}-daemon PIDFILE=… LOOPPIDFILE=… STATE_DIR=… RUN_DIR=… AUTHKEY=<absent> STOP_WAIT=4 sh /etc/init.d/S95tailscaled start\|stop`. `slow-daemon` sleeps 3 s on TERM; `deaf-daemon` ignores TERM. | slow: stop took 3 s and returned only after the daemon exited. deaf: stop took 5 s (4 s wait, then kill -9 and 1 s); the daemon was dead after stop. In both cases the pid file was removed and nothing was left. The real tailscaled (pid 399) was untouched, and ssh stayed up throughout. | **not run** against the real tailscaled (no console root shell; ssh stop forbidden). The wait/kill logic itself works on the unit's BusyBox `sh` and `start-stop-daemon` with stand-in daemons. |
| (touch / keyboard) | none | Console adapter on the USB port, no DUT. | **not run** (console adapter on the USB port, no DUT) |

## Fault: 83b70f3, soft-blink restore clears a non-`none` original trigger

Owning file: `src/led.rs` (`impl Drop for Led`). Linux removes an LED's trigger when 0 is
written to `brightness`. `Drop` restores `original_trigger` and then, on the soft path, writes
`original_brightness`. When that is `0` (always for an original `none`/off LED, and often for
a blinking trigger such as heartbeat, which was sampled while off), the restored trigger is
cleared again. It is a regression of 83b70f3, since before it `Drop` wrote only the trigger.
On the shipped LicheeRV image the board's original is `none`, so the image does not show it.
Any board, or a user setting, with a non-`none` trigger on an LED without `timer` loses it on
each clean stop.

Failing-test sketch (unit test in `src/led.rs`):
- Name: `soft_restore_does_not_clear_original_trigger`.
- Setup: `fake("none [heartbeat] activity", &["brightness"])` with `brightness` = `0`;
  `let mut led = find_t(&dir).unwrap(); led.set(Pattern::READY);` sleep 300 ms (the soft
  thread writes brightness `1`), then `drop(led)`.
- Assertion: `read(&dir, "trigger") == "heartbeat"` and `read(&dir, "brightness") == "1"`. The
  restore must not write brightness while handing the LED back to a trigger, because a real
  kernel would drop the trigger on that `0`. The fake sysfs does not model that, so the test
  asserts that the brightness write is absent. On b1dd22d it fails: brightness is `0`.

No fix was made (out of scope).

## Other observations (not one of the six commits)
- The tailvision-started `dnsmasq -C /run/tailvision/dnsmasq-usb.conf` outlives
  `S96tailvision stop` (pid 1332 still ran after the first stop). The next start SIGTERMs it
  and starts a new one, so nothing piles up.
- `tailvision --help` still says "The boot partition is /boot/firmware on a Pi, /boot
  elsewhere" (`--hotspot-password-file`, src/main.rs). Since 54d53cd, "elsewhere" is only a
  LicheeRV Nano; other boards use /boot/firmware. This is a doc-string nit.
- Tearing the gadget down by hand blocks in `rmdir functions/acm.gs0` while a getty holds
  /dev/ttyGS0. tailvision itself never removes a bound gadget, so this concerns manual
  teardown only.
- At the end: LED `[none] b=0` with state file `none/0` while tailvision ran, `aicwf_dbg_level`
  3, gadget bound to `4340000.usb`, one loop (pid 1945) and one tailvision (pid 1947), and
  tailscaled pid 399 unchanged.
