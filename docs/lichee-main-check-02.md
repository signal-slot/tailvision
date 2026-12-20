# LicheeRV Nano main-tip board check (tailvision-02)

Date: 2026-12-20, 07:58–08:09 UTC. Unit: tailvision-02 (LicheeRV Nano W, SG2002, board
model `LicheeRv Nano`, Camera Module 3 Wide, tailvision SD image). Main tip checked: b1dd22d
(built from a detached checkout of b1dd22d; the workspace HEAD 3fb8537 contains it and is 212
commits ahead). Host: x86_64 Linux 6.8, rustc 1.100.1,
`cargo build --release --target riscv64gc-unknown-linux-musl` (rust-lld, 3m25s).
Same check as docs/lichee-main-check.md (tailvision-01); tailvision-01 was not used.

**The unit was never rebooted or power-cycled**: `uptime` at the start `07:58:14 up 4:58`,
at the end `08:09:16 up 5:09`.
**/usr/bin/cvi-still was left alone** (sha256 9894165d…c0e0819e before and after).
Touch and keyboard: **not run** (USB port holds the console adapter).
The setup hotspot was never forced and Wi-Fi was never dropped (`wifi: connected ORBI47`,
`online: true` in /boot/tailvision-status.txt at every reading).

Result in one line: 2 faults (83b70f3 clean-stop LED restore; 0cddbae rebuild hangs while the
console getty holds /dev/ttyGS0), 3 work (54d53cd, 0745005, fed7b02), 1 not run (27a036b).
The camera could not capture at any point, for a reason that was on the unit before this
check started (see "State the unit was found in").

## State the unit was found in (before anything was changed)

These were on the unit at 07:58, left by an earlier session and by the boot at about 03:00:

- /usr/bin/tailvision and both init scripts **already had main-tip (b1dd22d) content**
  (mtime Dec 15 06:50), and older backups lay beside them: `/usr/bin/tailvision.maincheck02.orig`
  (6484920 B, Dec 13 13:48, sha 173adb94…), `/etc/init.d/S95tailscaled.orig` (1250 B, sha
  8cb71f61…), `/etc/init.d/S96tailvision.orig` (1560 B, sha 9dc9aaeb…), plus the older
  `/usr/bin/tailvision.orig` (sha 8086f4f3…) and `/usr/bin/cvi-still.orig`. An earlier
  install was never restored. None of these files was touched by this check.
- **`/etc/init.d/rcS` runs every `/etc/init.d/S??*`, so the two `S9*.orig` backups ran at
  boot as init scripts.** `ps` showed two loops: `S96tailvision start` (pid 408, with
  tailvision pid 410) and `S96tailvision.orig start` (pid 413). The second loop started a
  second tailvision every 3 s for five hours; each one ran the camera probe
  (`cvi-still --list-cameras`), set the gadget up again and died with
  `Error: bind [::]:80 … Address in use (os error 98)`. /var/run/tailvision-loop.pid named
  413, not the real loop.
- The log (/var/log/messages, 200 kB + rotation) was rotated every few minutes by that loop,
  so nothing older than 07:55 was left, the boot included.
- **The camera was already dead**: the ION carveout heap listed 98 leaked
  `ISP_SHARED_BUFFER_0` buffers (294912 B each; docs/lichee-memory.md gives 2 as idle), the
  kernel logged `sys_ctx_mem_put() overflow`, `allocate mm put failed`, `_sys_ion_alloc failed`
  and `cvi-still[…]: unhandled signal 11` every 3 s, and the first `take_screenshot raw=true`
  at 07:59 (before any change) answered `cvi-still failed: ioctl SYS_ION_ALLOC failed`.
  Nothing short of a reboot (forbidden here) was found to free those buffers.
- LED `led-user`: trigger `[none]` while tailvision ran, state file
  `/run/tailvision/led-original` = `led-user / activity / 255`: this unit's original trigger
  is `activity` (tailvision-01 showed `none`). `mmc0::` `[mmc0]`, `mmc1::` `[mmc1]`.
- Gadget `tailvision` bound to `4340000.usb` with hid.touch, hid.keyboard, ecm.usb0, acm.gs0;
  `aicwf_dbg_level` 3; no /etc/default/tailvision; /boot/firmware absent; load average 4.4.

What was done about it: the stray loop was ended with `kill 413` at 08:00 (it would have
spoilt every check; it comes back at the next boot as long as the `S9*.orig` files stay in
/etc/init.d). Nothing else of the found state was changed. This check's own backups went to
`/root/maincheck02b/*.orig`, outside /etc/init.d, and were deleted at the end.

## Builds and shas

| File | sha256 |
|---|---|
| built `riscv64gc-unknown-linux-musl/release/tailvision` at b1dd22d (6580024 B) | `2b6632ee1395571d5b4158324f2641a12ba1d3b7ffc02bca0ad56bac3133cf25` |
| `deploy/lichee/S95tailscaled` at b1dd22d | `2aec4d35cd96b09b3e0060fc53b7cccf2b853ea40856c9ac49e89b9b40301642` |
| `deploy/lichee/S96tailvision` at b1dd22d | `e5fc791ca075fb7549814a4a6db15bd4e61def61c49c2e2d11cba69cebea04bc` |

The build is byte-identical to the binary the unit already ran, and both init scripts equal
b1dd22d's `deploy/lichee/`. The install was still done as written (`cp -p` backup, scp to a
temporary name, `chmod 755`, `mv`, sha check).

| Unit file | baseline (07:58, before anything) | installed (08:02) | post-restore (08:09) |
|---|---|---|---|
| /usr/bin/tailvision | `2b6632ee1395571d5b4158324f2641a12ba1d3b7ffc02bca0ad56bac3133cf25` | same | `2b6632ee1395571d5b4158324f2641a12ba1d3b7ffc02bca0ad56bac3133cf25` |
| /etc/init.d/S95tailscaled | `2aec4d35cd96b09b3e0060fc53b7cccf2b853ea40856c9ac49e89b9b40301642` | same | `2aec4d35cd96b09b3e0060fc53b7cccf2b853ea40856c9ac49e89b9b40301642` |
| /etc/init.d/S96tailvision | `e5fc791ca075fb7549814a4a6db15bd4e61def61c49c2e2d11cba69cebea04bc` | same | `e5fc791ca075fb7549814a4a6db15bd4e61def61c49c2e2d11cba69cebea04bc` |

Baseline and post-restore match for all three; modes 0755 root:root, and `cp -p` brought the
mtimes back (Dec 15 06:50). Backups: `/root/maincheck02b/{tailvision,S95tailscaled,S96tailvision}.orig`
(same shas), removed after the restore. **The baseline restored is the state found, which is
main-tip content.** Whether plans #472 and #495 expect that or the older files kept in the
pre-existing `*.orig` (see above) could not be told from the unit; those files are still there.

## Per-commit results

All commands ran on the unit (`ssh root@tailvision-02`) unless the console is named. S96 means
`/etc/init.d/S96tailvision`, S95 `/etc/init.d/S95tailscaled`.

| Commit / owning file | Commands run | Observed | Verdict |
|---|---|---|---|
| 83b70f3 `src/led.rs` (LED keeps the original trigger across unclean exits) | Read `/sys/class/leds/led-user/{trigger,brightness}` and `/run/tailvision/led-original` before; `S96 stop`; read; `S96 start`; `kill -9 $(pidof tailvision)`; read 1 s later and after the respawn; `S96 stop`; read. Later: `echo activity > trigger`, then cycles of `S96 start; sleep 5; cat led-original; S96 stop; read trigger`. | Before: `[none] b=1`, state `led-user/activity/255`. Clean stop: `[activity]`, state file removed. Start: state `activity/255`. After `kill -9`: trigger `[none]`, state file still `activity/255`; the respawned run (pid 1887) kept `activity/255` (not its own `none`); the clean stop gave `[activity] b=255` and removed the file. **But later the original was lost**: after the S96 restarts of the other checks the state file read `led-user/none/0` and a stop left `[none]`. Reproduced at once: with the trigger set back to `activity`, cycle 1 recorded `activity/0` (the `activity` LED happened to be off when sampled) and the clean stop left `[none]`. `mmc0::`/`mmc1::` unchanged. | **fault** for the clean-stop restore: when the recorded brightness is `0`, `Drop` writes the trigger and then brightness `0`, and this kernel drops the trigger on that write. Here the board's original is `activity`, so the image itself loses it after a few restarts. The unclean-exit persistence (the commit's subject) **works**. Same fault as docs/lichee-main-check.md found. |
| 0cddbae `src/gadget.rs` (half-built gadget rebuilt; a failed fresh build removed) | A (console function left in the tree, as a killed build leaves it): `S96 stop`; `echo "" > $G/UDC; rm $G/configs/c.1/hid.keyboard` (`G=/sys/kernel/config/usb_gadget/tailvision`); `S96 start`; poll `UDC`, `/proc/<pid>/stat`, `/proc/<pid>/wchan`; after 85 s `kill <getty on ttyGS0>`. B (as on tailvision-01, no acm function left): unbind, remove all four links, `rmdir functions/acm.gs0` (with the getty killed), `rmdir functions/{ecm.usb0,hid.keyboard}`, leaving only `functions/hid.touch`; `S96 start`; read `UDC`, links, `/dev/ttyGS0`, `/dev/hidg*`, `ip addr show usb0`, the log; Enter on the console adapter and `serial_expect "login: "`. | A: log `WARN tailvision::gadget: USB gadget left half built; rebuilding` at 08:03:19.44, then **nothing for 85 s**: tailvision (pid 1998) in state `D`, wchan `gserial_free_port`, `UDC` empty, no links, no HTTP/MCP listener; an `ls $G/functions` from another shell blocked too. The inittab getty (`/sbin/getty -L ttyGS0`, respawned by init after the unbind's hangup) held /dev/ttyGS0, and `teardown()`'s `rmdir functions/acm.gs0` waits for that tty to close. At 08:04:44 the getty was killed by hand and in the same second the log gave `USB gadget bound udc="4340000.usb" touch=/dev/hidg0 keyboard=/dev/hidg1` and `listening`. B: `left half built; rebuilding` at 08:05:09.230, `bound` at 08:05:09.260, `USB console on /dev/ttyGS0`, `USB Ethernet gadget link up (10.42.1.1/24)`; UDC `4340000.usb`, links acm.gs0 ecm.usb0 hid.keyboard hid.touch, serial `tailvision-02`, /dev/ttyGS0 and /dev/hidg0/1 present, getty respawned; the console adapter (TCP 35934) printed `Welcome to Linux / tailvision-02 login:`. | **fault**: with `--usb-console` (on in the image) a half-built gadget that still has `functions/acm.gs0` makes the rebuild block for ever in the kernel, before the web/MCP server is up; `kill -9` cannot end a `D` process, so only closing the tty frees it. The rebuild itself **works** when no console function is held (B), and the console adapter came back. Failed-fresh-build cleanup: **not run** (no way to make `build()` fail midway on real configfs without a code change; host test `failed_fresh_build_is_removed` covers it). |
| 27a036b `src/supervisor.rs` (no instant setup hotspot after an unwatched stretch) | Log and status only: `grep -iE "hotspot\|go online\|saved network\|offline" /var/log/messages*`; `cat /boot/tailvision-status.txt` at each step. | No hotspot, go-online or offline line in either log file (they reach back only to 07:55, see above). Status always `wifi: connected ORBI47 192.168.1.133`, `online: true`; `tailscale:` went `Running` → `unavailable` → `Starting` → `Running` across the S95 stop/start with no hotspot. Nine tailvision starts during the check, one of them 85 s late (the hang above); all came up online. No offline tick followed an unwatched stretch, so `grace_start` never had an `Offline` sample to judge. | **not run**: the unit never went offline and forcing that (dropping Wi-Fi, forcing the hotspot) is forbidden. Only observation: no spurious hotspot across the restarts and the tailscaled outage. |
| 54d53cd `src/board.rs` (boot_dir() falls back to /boot only on a LicheeRV Nano) | `cat /proc/device-tree/model`; `ls -d /boot/firmware`; `/usr/bin/tailvision --help \| grep /boot`; `ls -l --full-time /boot/tailvision-status.txt`; `ls /boot` | Model `LicheeRv Nano`; /boot/firmware absent; defaults `/boot/hotspot-password`, `/boot/wifi-country`, `/boot/tailvision-status.txt`, `/boot/usb-ethernet`, `/boot/usb-console`. /boot holds `usb-console` and `usb-ethernet` (both honoured: acm.gs0 and ecm.usb0 built), and `tailvision-status.txt` was rewritten at 08:05:18 by the installed binary. | **works**: boot_dir() resolves to `/boot`. |
| 0745005 `deploy/lichee/S96tailvision` (grace wait, single loop, cvi-still cleanup, AIC level retry) | `time S96 stop`; `echo 7 > /sys/module/aic8800_fdrv/parameters/aicwf_dbg_level; time S96 start; cat aicwf_dbg_level`; a second `S96 start` while running; `time S96 restart` three times; `ps w`, `pidof cvi-still`, `ls /var/run/tailvision*` after each. | Stop: 1.14 s (first, from the found state: the real loop pid 408 ended through the stop flag although the pid file named the stray 413) and 0.13 s. Start: 0.01 s; AIC level 7 → 3 at once, `tailvision-aic.pid` absent (the background retry was not needed). Second start: `already running (pid 1819)`, process list unchanged. Restart: 1.14 s, 1.14 s, 1.14 s; each time exactly one loop, one tailvision, one logger (e.g. 2438/2439/2440), `tailvision-loop.pid` = the loop. No cvi-still process after any stop or restart; `aicwf_dbg_level` 3 at every reading. After `kill -9` the same loop respawned tailvision in 3 s. | **works** for stop, start, restart, the single loop and the AIC level. **Not run**: a stop during a capture (the camera cannot capture on this unit now, so no cvi-still child ever existed to wait for or clean up) and the background AIC retry (the sysfs file was writable at once). |
| fed7b02 `deploy/lichee/S95tailscaled` (waits for tailscaled to exit) | On the console (tailvision-02-console, TCP 35934) only. The console ends in `login:` and root's password is not on the farm, so a root shell was attached to the console tty from ssh: `kill -STOP <getty>; setsid sh -c "exec sh -i </dev/ttyGS0 >/dev/ttyGS0 2>&1" &` (undone at the end with `exit` and `kill -CONT`). Then typed on the console: `P=$(cat /var/run/tailscaled.pid); time S95 stop; kill -0 $P; pidof tailscaled; ls /var/run/tailscaled.pid; netstat -lun \| grep -c 41641`; `time S95 start`; poll `tailscale status`; `time S95 restart`. From the task machine: `ssh root@tailvision-02 echo` while stopped and after. | Stop (08:06:40): `Stopping tailscaled: OK`, 1.03 s; right after it returned: pid 403 not alive, `pidof` empty, pid file gone, no UDP 41641 listener, socket gone. ssh from the task machine timed out while it was stopped; status file `tailscale: unavailable`, Wi-Fi still `connected ORBI47`. Start (08:06:53): 0.05 s, pid 2638 = `pidof`; `tailscale status` listed the tailnet after 12 polls (08:07:09). Restart (08:07:13): 2.06 s, one tailscaled (pid 2908), ssh over the tailnet answered at 08:07:23. Restart after the restore (08:07:43): 1.05 s, pid 3174, ssh back at 08:08:14, status `tailscale: Running`. | **works**: tailscaled had exited before the script returned every time, and the tailnet came back. The SIGKILL branch (a daemon ignoring TERM) was not exercised: the real tailscaled exits in about 1 s. |
| (touch / keyboard) | none | The USB port holds the console adapter, no device under test. | touch and keyboard: **not run** (USB port holds the console adapter) |

## take_screenshot, /shot.jpg and the screen regions after each step

The camera did not deliver a frame at any point, starting before the install. Regions are the
ones of the tailvision-02 resource description: FRDM-MCXA153 TFT `region=[830,440,1225,785]`,
M5Stack Core Basic `region=[860,170,1100,410]`.

| After step | `take_screenshot raw=true` (MCP, http://tailvision-02/mcp) | /shot.jpg | M5Stack region | FRDM-MCXA153 region |
|---|---|---|---|---|
| baseline, nothing changed (07:59) | error `cvi-still failed: ioctl SYS_ION_ALLOC failed` | from the task machine: `Could not resolve host: tailvision-02` (only ssh and MCP are forwarded); from the unit, `wget http://127.0.0.1/shot.jpg`: 401 (loopback is not a tailnet client) | not tried | not tried |
| stray loop ended (08:00) | same error | not fetched | not tried | not tried |
| install, LED and gadget checks (08:05, tailvision restarted by then) | error `open /dev/video0: No such file or directory (os error 2)` | not fetched | no crop, same error | no crop, same error |
| S96 stop/start/restart (08:06) | same `/dev/video0` error | not fetched | not tried | not tried |
| S95 stop/start (08:07) | same `/dev/video0` error; `capture_debug` the same | from the unit by its tailnet address, `wget http://100.118.151.87/shot.jpg`: 500 Internal Server Error; `/debug.jpg`: 500 | no crop, same error | no crop, same error |
| restore and final restart (08:09) | same `/dev/video0` error | not fetched again | not tried | not tried |

So neither region returns a crop now, and nothing can be said about what the M5Stack
(m5stack) or the FRDM-MCXA153 (mcxa153) screen shows; both boards are away in any case. Why
the error text changed: every tailvision start probes the camera with
`cvi-still --list-cameras`; with the ION table full the probe fails (run by hand at 08:07:
`ioctl SYS_ION_ALLOC failed`, then `Segmentation fault`), so a tailvision started in this state
logs `camera backend=V4l2` and looks for /dev/video0, which this board does not have. The
tailvision from the boot (pid 410) had probed successfully and still called cvi-still. The MCP
server itself answered every call, also after each restart and after the tailscaled restarts.

## Fault 83b70f3: the clean-stop restore clears a non-`none` original trigger

Owning file: `src/led.rs` (`impl Drop for Led`). `Drop` writes `original_trigger`, then, on
the soft-blink path, `original_brightness`. Linux removes an LED's trigger when `0` is written
to `brightness`. For a blinking original such as `activity` the recorded brightness is whatever
the LED showed at the moment of sampling, so about every other start records `0` and the next
clean stop leaves `[none]`; the following start then records `none` as "the original" for
good. Seen here: `recorded=led-user/activity/0`, `after-clean-stop=[none]`, against
`activity/255` → `[activity]`. On this unit the board's own trigger is `activity`, so the
shipped image loses it (tailvision-01's `none` was possibly lost the same way before it was
looked at). At the end of this check the trigger was put back by hand
(`echo activity > trigger` while the service was stopped).

Failing-test sketch (unit test in `src/led.rs`, same as docs/lichee-main-check.md proposes):
- Name: `soft_restore_does_not_clear_original_trigger`.
- Setup: `fake("none [activity] heartbeat", &["brightness"])` with `brightness` = `0`;
  `let mut led = find_t(&dir).unwrap(); led.set(Pattern::READY);` sleep 300 ms (the soft thread
  writes brightness `1`); `drop(led)`.
- Assert: `read(&dir, "trigger") == "activity"` and `read(&dir, "brightness") == "1"`, i.e. the
  restore writes no brightness when it hands the LED back to a trigger other than `none` (the
  fake sysfs does not drop the trigger by itself, so the test asserts that the write is
  absent). On b1dd22d it fails: brightness is `0`.

Not fixed (out of scope).

## Fault 0cddbae: the half-built rebuild blocks on `functions/acm.gs0` while a getty holds /dev/ttyGS0

Owning file: `src/gadget.rs` (`teardown()`, called from `configure()` on the
"left half built; rebuilding" path, and from `build_or_clean()`). `teardown()` removes every
function directory. For `acm.gs0` the kernel (`gserial_free_port`) waits, uninterruptibly,
until the tty is closed. On the LicheeRV image the inittab entry
`while [ ! -e /dev/ttyGS0 ]; do sleep 5; done; exec /sbin/getty -L ttyGS0 …` opens the tty as
soon as the function exists, bound or not, and init respawns the getty after every hangup.
So a build killed after `functions/acm.gs0` was made, but before both HID links were, leaves
a state from which the next start never returns: tailvision sits in `D` before it listens
(no web page, no MCP, no status file update), `S96 stop`'s `killall -9` cannot end it, and
configfs is locked for everybody else. Observed for 85 s, until the getty was killed by hand.
The same applies to `build_or_clean()` after a failure later than the acm function.

Failing-test sketch (unit test in `src/gadget.rs`, module `tests`, with the `Fake` tree):
- Name: `half_built_rebuild_does_not_wait_on_a_held_console_function`.
- Setup: `let f = Fake::new("held-acm"); f.run("s", ext(true, true)).unwrap();` then make it
  half built the way the board had it: write `"\n"` to `UDC`, remove the link
  `configs/c.1/hid.keyboard`. Model the held tty: the fake gets a hook (for example a
  `remove: &dyn Fn(&Path) -> io::Result<()>` passed down to `teardown`, or a marker file
  `functions/acm.gs0/.held`) that makes removing `functions/acm.gs0` block (park the thread)
  as the kernel does.
- Act: run `f.run("s", ext(true, true))` on a thread and `recv_timeout(2 s)` its result.
- Assert: the result arrives in time and is `Ok`; `f.read("UDC") == "fake.udc"`;
  `f.linked("hid.touch") && f.linked("hid.keyboard") && f.linked("acm.gs0")`; the hook was
  never asked to remove `functions/acm.gs0` (the rebuild keeps or reuses a console function
  that is in use, or completes the missing links in place, instead of removing it).
- On b1dd22d it fails: `teardown()` removes `functions/acm.gs0`, so the hook blocks and the
  receive times out.

Not fixed (out of scope).

## Other observations (not one of the six commits)

- **Backups named `S??*.orig` in /etc/init.d are run by rcS at boot.** This is how the second
  loop got there, and through it the log flood, the load and the dead camera. The procedure
  line "back each one up with `cp -p` to `*.orig`" produces exactly that if a session ends
  before its restore and the unit reboots. The two files are still on the unit
  (`/etc/init.d/S95tailscaled.orig`, `/etc/init.d/S96tailvision.orig`); until someone moves
  them, the next boot starts the second loop again. The old S95 backup did no harm at this
  boot (its `start-stop-daemon -S` found tailscaled running).
- **The camera needs a reboot.** 98 `ISP_SHARED_BUFFER_0` entries stay in the ION carveout heap
  (still 98 at the end; this check added none, the table was full). Whether one buffer leaks
  per `cvi-still --list-cameras` run in general, or only when two tailvision instances probe
  at once, could not be told here; with the first, about a hundred service restarts without a
  reboot would end the camera on any unit. Owning area: `lichee/cvi-still/` and the probe in
  `src/libcamera.rs`.
- A tailvision that cannot bind port 80 exits only after the camera probe and the gadget
  setup, so a second instance is not harmless.
- With the probe failing, `--camera auto` falls back to V4l2 on a board without /dev/video0 and
  reports `open /dev/video0: No such file or directory`, which hides the real cause
  (`SYS_ION_ALLOC failed`).
- The tailvision-started `dnsmasq -C /run/tailvision/dnsmasq-usb.conf` outlives `S96 stop` at
  b1dd22d (pid 1930 after a stop); the next start replaces it.
- Load average stayed near 4.3 with the CPU 80 % idle, also after the stray loop was gone.
- `tailvision --help` still says "The boot partition is /boot/firmware on a Pi, /boot
  elsewhere" (src/main.rs); since 54d53cd "elsewhere" is only a LicheeRV Nano.

## State the unit was left in (08:09)

- The three files as in the sha table (= the state found); /usr/bin/cvi-still unchanged; the
  pre-existing `*.orig` files untouched (shas as listed above); `/root/maincheck02b` removed.
- One loop (pid 3534), one tailvision (pid 3535), one logger; **the stray
  `S96tailvision.orig` loop is not running** (ended at 08:00, not started again).
- tailscaled pid 3174 (restarted three times through the console; it was pid 403 from boot),
  `tailscale: Running`, `wifi: connected ORBI47`, `online: true`.
- Gadget bound to `4340000.usb` with all four functions; the console adapter answers with
  `tailvision-02 login:`; the getty on ttyGS0 (pid 2224) continued, the temporary console shell
  exited.
- LED: trigger set back to `activity` before the last start; state file `led-user/activity/255`,
  `[none]` while tailvision runs. `aicwf_dbg_level` 3.
- Camera: still without frames (as found).
