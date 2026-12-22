# LicheeRV Nano: tailvision-02 compared with tailvision-01

## Purpose

Plan #726 measures how reliable the LicheeRV Nano build is on the second unit,
tailvision-02 (LicheeRV Nano W + Raspberry Pi Camera Module 3 Wide), and sets
the figures next to plan #714's tailvision-01 figures in
`docs/lichee-reliability.md` (not yet on `main` at this commit), so that a
defect can be called unit-specific or common to the build. This file is filled
in by three board sessions in a chain (baseline, soak, restarts); sections not
yet measured say `pending`.

## What ran on the board

- Unit: tailvision-02, `ssh root@tailvision-02`, image `2026-11-10-10-23-a4d862`,
  kernel `5.10.4-tag-20261109` riscv64.
- `/usr/bin/tailvision`: release riscv64 build (`riscv64gc-unknown-linux-musl`)
  of workspace commit `2df4f03`, a descendant of `e469f9d` (checked with
  `git merge-base --is-ancestor e469f9d HEAD`). Installed by the baseline
  session. The previous binary is `/usr/bin/tailvision.orig`.
- `/usr/bin/cvi-still`: the unit's own binary, not replaced (section 0).
- `/etc/init.d/S96tailvision`: identical to `deploy/lichee/S96tailvision` at this commit.
- `/boot/usb-console` was already present; nothing was created.
- Not run on the board by the baseline item: everything in sections 1-5 (done
  by the later items below).
- Soak item (sections 1 and 4): 204 captures through `/shot.jpg` and MCP
  `take_screenshot`, 14:00:52 to 14:50:42 unit time, run on the unit against
  127.0.0.1; log growth read 14:01-14:50 and in a 10 min idle stretch to 15:01;
  commands at the end of section 4. Nothing was restarted or changed. Sections
  2, 3 and 5 are still pending.

### Restarts item (sections 2, 3, 5), 2026-12-13 15:45-16:00 unit time

Ran on the board:

- Re-check of the shas of section 0 (all equal) and of the unit's state; the
  unit had been rebooted at about 15:26 by someone else before this item.
- 20 × `/etc/init.d/S96tailvision restart` over ssh, 28-37 s apart, each
  followed by MCP `tools/list` over the tailnet from this task machine, a
  read-only check script on the unit (copied to `/root/rs-check.sh`, deleted at
  the end) and a newline on `tailvision-02-console` waiting for `login:`
  (section 2). A `logger -t rsprobe` marker went into syslog before each.
- 1 × `reboot` over ssh with the console open (section 3).
- The console was only watched: newlines were sent to see the login prompt;
  no login and no credentials were typed.

Did not run:

- Touch and keyboard (`tap`, `swipe`, `type_text`, `press_key`): not tested;
  the console adapter holds the unit's USB port, so nothing reaches a screen.
- tailvision-01 and `tailvision-01-console`: not used (plan #714's).
- The comparison table with tailvision-01: `docs/lichee-reliability.md` was
  not available (section 5).
- No continuous console capture during the boot itself (rcS and the kernel
  write to ttyS0, which is not on the adapter); boot order taken from syslog and
  process start times.
- Nothing was installed, removed or reverted: `/boot/usb-console` was present
  before plan #726 (section 0), so there was nothing to remove; no defect was
  traced to `e469f9d`, so the owner's merged build stays installed. No network
  setting was touched.

**Final state of tailvision-02** (16:00 unit time, after the reboot, up 1 min):

| file | state |
|---|---|
| `/usr/bin/tailvision` | sha256 `173adb94cc757f0ee87a29f0ef1231b34f9cfa68cd9fdea8728dfe894d3f22c1` (release riscv64 build of `2df4f03`, contains `e469f9d`), running as PID 417 |
| `/usr/bin/tailvision.orig` | present, sha256 `8086f4f33418410d23082755cffc6de17d0d59ae38496c1a2a56dd5f17932149` (the unit's binary before plan #726) |
| `/usr/bin/cvi-still` | sha256 `9894165d71fed1b10e9bb682f87e8e68bf53d8a3e37a5961b43b14c9c0e0819e`, unchanged |
| `/usr/bin/cvi-still.orig` | present (from before this plan), sha256 `8f781761a6d25f2fd2d11e4f5b7571a7e0fd3e5ce54b8bacc63cc5228e7cf746` |
| `/etc/init.d/S96tailvision` | sha256 `9dc9aaeb6f1c3be897c84b6854f48db02e4b6e869ae42b4d6a9b6fdbe860ea11`, unchanged |
| `/boot/usb-console` | present, as before plan #726 |
| `/root/rs-check.sh` | removed |

ssh answered and MCP `tools/list` over the tailnet answered (8 tools, 0.25 s)
at the end.

## 0. Binaries on tailvision-02

Measured 2026-12-13 about 13:45 (before) and 13:49 (after), unit time.

| | before | after |
|---|---|---|
| `/usr/bin/tailvision` sha256 | `8086f4f33418410d23082755cffc6de17d0d59ae38496c1a2a56dd5f17932149` (6482488 bytes) | `173adb94cc757f0ee87a29f0ef1231b34f9cfa68cd9fdea8728dfe894d3f22c1` |
| `tailvision --version` | `tailvision 0.1.0` | `tailvision 0.1.0` (does not tell builds apart; use the sha) |
| `/usr/bin/tailvision.orig` | absent | created with `cp -p`; sha256 `8086f4f33418410d23082755cffc6de17d0d59ae38496c1a2a56dd5f17932149` (the previous binary) |
| `/usr/bin/cvi-still` sha256 | `9894165d71fed1b10e9bb682f87e8e68bf53d8a3e37a5961b43b14c9c0e0819e` (204848 bytes, dated Dec 13 03:46) | unchanged |
| `cvi-still --version` | not supported (`unrecognized option: version`, prints usage) | unchanged |
| `/usr/bin/cvi-still.orig` | already present before this plan; sha256 `8f781761a6d25f2fd2d11e4f5b7571a7e0fd3e5ce54b8bacc63cc5228e7cf746` (197464 bytes, dated 1970) | unchanged, kept |
| `/etc/init.d/S96tailvision` sha256 | `9dc9aaeb6f1c3be897c84b6854f48db02e4b6e869ae42b4d6a9b6fdbe860ea11` | unchanged |
| `/boot/usb-console` | present, empty (also `usb-ethernet`, `wifi.sta`, `gt9xx`) | unchanged |
| uptime | `up 9:50`, load 3.16 | `up 9:53` (no reboot) |
| free (kB) | total 130868, used 69676, free 3124, buff/cache 58068, available 55068, swap 0 | not re-taken |
| tailvision VmRSS | 4040 kB | 5188 kB right after the restart |

Local build sha256 of `target/riscv64gc-unknown-linux-musl/release/tailvision`:
`173adb94cc757f0ee87a29f0ef1231b34f9cfa68cd9fdea8728dfe894d3f22c1`, equal to
the unit's binary after the install.

### cvi-still

The unit's `cvi-still` already has the options of this commit's autofocus work
(`--autofocus-mode`, `--autofocus-on-capture`, `--lens-position`, `--metadata`,
`--hflip`), so it was not judged clearly older than `lichee/cvi-still` and was
left alone. The SOPHGO toolchain was not fetched or built. The source revision
that built it is not recorded on the unit.

### S96tailvision

Byte-identical to `deploy/lichee/S96tailvision` (`diff` empty). On start it sets
the AIC8800 `aicwf_dbg_level` to 3 and runs a loop that pipes `tailvision`
through `logger -t tailvision`. On stop it touches `/var/run/tailvision.stop`,
kills tailvision (up to 5 s of grace, then `-9`) and kills the loop. `ps` shows
the loop subshell with the command line `/bin/sh /etc/init.d/S96tailvision
restart` (the arguments of the invocation that started it); that is the
supervisor, not a hung restart. Full contents:

```sh
#!/bin/sh
# tailvision on the LicheeRV Nano: restarted whenever it exits; its log goes
# to syslog (logread, or /var/log/messages). Extra arguments can be put in
# /etc/default/tailvision as TAILVISION_ARGS="...".

LOOP_PID=/var/run/tailvision-loop.pid
STOP=/var/run/tailvision.stop
TAILVISION_ARGS=""
[ -f /etc/default/tailvision ] && . /etc/default/tailvision

# The AIC8800 Wi-Fi driver logs a debug line every few tens of milliseconds,
# which rotates everything else out of the small syslog within seconds.
AIC_DBG=/sys/module/aic8800_fdrv/parameters/aicwf_dbg_level

start() {
    [ -w "$AIC_DBG" ] && echo 3 > "$AIC_DBG"
    rm -f "$STOP"
    (
        while [ ! -e "$STOP" ]; do
            RUST_LOG="${RUST_LOG:-info}" NO_COLOR=1 \
                /usr/bin/tailvision $TAILVISION_ARGS 2>&1 | logger -t tailvision
            [ -e "$STOP" ] || sleep 3
        done
    ) </dev/null >/dev/null 2>&1 &
    echo $! > "$LOOP_PID"
}

stop() {
    touch "$STOP"
    killall tailvision 2>/dev/null
    # A capture in progress gets to stop its video pipeline (cvi-still).
    for _ in 1 2 3 4 5 6 7 8 9 10; do
        pidof tailvision >/dev/null || break
        usleep 500000
    done
    killall -9 tailvision 2>/dev/null
    if [ -f "$LOOP_PID" ]; then
        kill "$(cat "$LOOP_PID")" 2>/dev/null
        rm -f "$LOOP_PID"
    fi
}

case "$1" in
    start) printf "Starting tailvision: "; start; echo OK ;;
    stop) printf "Stopping tailvision: "; stop; echo OK ;;
    restart) stop; start ;;
    *) echo "Usage: $0 {start|stop|restart}"; exit 1 ;;
esac
```

### usb-console boot file

`board::boot_file("usb-console")` is `<boot_dir>/usb-console`; `boot_dir()` is
`/boot/firmware` if that directory exists, else `/boot`, which is `/boot` on
the LicheeRV Nano. `/boot/usb-console` exists, so the CDC ACM login on
`tailvision-02-console` needs nothing created, and nothing to remove at the end.

### Install result

After `S96tailvision restart`: MCP answered (`list_formats` through the unit's
MCP server returned `imx708_wide [2304x1296 10-bit RGGB]`; `take_screenshot`
returned a JPEG), and `/shot.jpg` returned HTTP 200 with a JPEG (`ff d8 ff`,
1894680 bytes, 4.1 s) when fetched on the unit itself with the access key.
wlan0 stayed up at 192.168.1.133, tailscale0 up, no hostapd.

What did not run: this task machine cannot resolve `tailvision-02`, so
`/shot.jpg` and a raw `tools/list` POST were not fetched over HTTP from it
(MCP was reached through the lease's MCP server, and `/shot.jpg` from the unit
via 127.0.0.1). A request from 127.0.0.1 counts as "other" for the gate in
`src/web.rs` and is refused (401) without the access key.

### Commands used

```sh
git merge-base --is-ancestor e469f9d HEAD
ssh root@tailvision-02 -- 'sha256sum /usr/bin/tailvision /usr/bin/cvi-still; ls -l /usr/bin/tailvision* /usr/bin/cvi-still*; /usr/bin/tailvision --version; uptime; free; grep VmRSS /proc/$(pidof tailvision)/status; ls -la /boot; sha256sum /usr/bin/*.orig'
ssh root@tailvision-02 -- cat /etc/init.d/S96tailvision | diff - deploy/lichee/S96tailvision
cargo build --release --target riscv64gc-unknown-linux-musl
ssh root@tailvision-02 -- 'cp -p /usr/bin/tailvision /usr/bin/tailvision.orig'
cat target/riscv64gc-unknown-linux-musl/release/tailvision | ssh root@tailvision-02 -- 'cat > /usr/bin/tailvision.new && chmod 755 /usr/bin/tailvision.new && mv /usr/bin/tailvision.new /usr/bin/tailvision'
ssh root@tailvision-02 -- /etc/init.d/S96tailvision restart
ssh root@tailvision-02 -- 'curl -H "Authorization: Bearer <key from /var/lib/tailvision/config.json>" http://127.0.0.1/shot.jpg'
```

## 1. Capture soak

Measured 2026-12-13 14:00:52 to 14:50:42 unit time (UTC), tailvision-02 running
the binary of section 0 (sha256 `173adb94…3f22c1`, re-checked at 14:00 before
the soak and equal to the "after" column; PID 3405 throughout, no restart).

**How.** This task machine cannot resolve `tailvision-02` over HTTP, so the
soak ran **on the unit**: a Python 3.11 script (kept outside the repository,
fed to `ssh root@tailvision-02 -- python3 - 204`) called `http://127.0.0.1/shot.jpg`
and `http://127.0.0.1/mcp` with the access key as bearer token. The latencies
are therefore the unit's own (no Wi-Fi or tailnet hop; add that for a remote
client). MCP: `initialize` once, `notifications/initialized`, then
`tools/call take_screenshot` with `arguments {}` (auto detection, the same call
an agent makes), reply read as JSON/SSE, image decoded from base64. Captures
alternated `/shot.jpg`, `take_screenshot`, ... (odd numbers `/shot.jpg`, even
numbers `take_screenshot`).

**Pacing.** One capture at a time, never parallel; the next request started 7 s
after the previous reply, so at least 7 s (>= 6 s required) lay between the end
of one capture and the start of the next. 204 captures took 49 min 50 s, so
`take_screenshot` of other users (plan #720) could be served in the gaps. No
capture failed or was slow because of someone else's capture that I could see
(the unit's access log is not kept, so contention cannot be excluded for the
slowest ones).

**"Decoded" means** the reply was HTTP 200 and the bytes start with `ff d8 ff`
and end with `ff d9` (no JPEG decoder is on the unit); the images were not
looked at pixel by pixel.

| path | captures | failures | min s | median s | p95 s | max s | JPEG size (bytes) |
|---|---|---|---|---|---|---|---|
| `GET /shot.jpg` (raw frame) | 102 | 0 | 3.95 | 4.37 | 4.65 | 5.00 | 680 394 - 1 914 168 |
| MCP `take_screenshot` (screen found, corrected) | 102 | 0 | 8.02 | 10.86 | 12.02 | 13.82 | 31 768 - 532 529 |
| total | 204 | 0 | | | | | |

Failures: 0 (no non-200 status, no JSON-RPC error, no `isError`, no bad JPEG).
`take_screenshot` takes about 2.5 times as long as `/shot.jpg` on this unit
(detection and perspective correction on the 1 GHz core on top of the same
~4 s sensor start); that is a figure to compare, not a defect by itself.

**Every 10 captures (ssh from the script itself, `ps`, `/proc/<pid>/status`,
`grep` over `/var/log/messages`, `dmesg`):**

- `cvi-still` processes left after each sample: **none** at all 21 samples (it is
  started per capture and exits); no hung, killed or timed-out `cvi-still`, and
  no line matching `cvi-still.*(kill|time|hung|fail)` or `oom` in
  `/var/log/messages` during the soak.
- `dmesg`: before the soak the ring still held an older OOM kill (`tvtest`,
  then `tailscaled invoked oom-killer`, at kernel time 7209-7218 s, about
  05:45 unit time, long before this plan; the cause was not investigated). Those lines scrolled out
  of the ring during the soak (match count 15 at capture 0, 0 from capture 70);
  **no new OOM or kill line appeared during the soak.** The unit has 130868 kB
  RAM, no swap; `free` at the end: used 67672, free 6384, buff/cache 56812,
  available 56940 kB.
- tailvision `VmHWM` stayed at 29248 kB for the whole soak (set before the soak).
  `VmRSS` (kB):

| capture | 0 | 10 | 20 | 30 | 40 | 50 | 60 | 70 | 80 | 90 | 100 |
|---|---|---|---|---|---|---|---|---|---|---|---|
| RSS | 4916 | 4816 | 4740 | 5008 | 3644 | 5192 | 5404 | 4684 | 4724 | 5352 | 4992 |

| capture | 110 | 120 | 130 | 140 | 150 | 160 | 170 | 180 | 190 | 200 |
|---|---|---|---|---|---|---|---|---|---|---|
| RSS | 4708 | 5316 | 5092 | 4876 | 4852 | 4800 | 4832 | 4756 | 4640 | 5044 |

RSS stays within 3.6-5.4 MB with no upward trend over 200 captures: no leak
seen at this length. The HWM of 29 MB was reached before the soak (probably a
screen-detection peak earlier on the unit) and did not move.

Verdict for section 1: on tailvision-02 the capture path is reliable at this
pace (204 of 204, no hung processes); nothing here to hand off. The comparison
with tailvision-01 is for section 5.

## 2. Restarts

Measured 2026-12-13 15:46:12 to 15:57:11 unit time (UTC) by the restarts
item. The unit's clock and this task machine's clock agreed to within about
0.2 s (kernel time against syslog time at the reboot, section 3).

**State before the first restart.** The unit had been **rebooted at about
15:26** by someone else, between the soak item (which ended at 15:01, `up
9:50` earlier in the day) and this item (`up 18 min` at 15:45); the cause is not
known (`/var/log` is RAM-backed and the earlier log is gone). Re-checked at
15:45: `/usr/bin/tailvision` sha256 `173adb94…3f22c1`, equal to section 0
"after"; `tailvision.orig`, `cvi-still`, `cvi-still.orig` and `S96tailvision`
also equal to section 0; `/boot/usb-console` present. tailvision PID 414,
VmRSS 4628 kB; `led-user` trigger `[none]`, brightness 1; gadget
`/sys/kernel/config/usb_gadget/tailvision` bound to `4340000.usb` with
`acm.gs0`, `ecm.usb0`, `hid.keyboard`, `hid.touch` linked in `configs/c.1`;
getty on ttyGS0 PID 453; wlan0 managed on `ORBI47`; Tailscale
`BackendState: Running`; no hostapd, only the USB-Ethernet dnsmasq
(`-C /run/tailvision/dnsmasq-usb.conf`); `aicwf_dbg_level` 3. A newline on
`tailvision-02-console` gave `tailvision-02 login:`.

**How.** From this task machine, per restart: `logger -t rsprobe "restart N
begin"; /etc/init.d/S96tailvision restart` over ssh, then MCP `initialize`,
`notifications/initialized` and `tools/list` over the tailnet
(`http://100.64.0.2/mcp`, a tailnet client, so no access key) every 0.5 s
until `tools/list` listed `take_screenshot` (8 tools each time). "MCP ready" is
counted from just before the ssh restart command, so it includes the ssh round
trip (about 0.8 s) and the stop (`restart cmd` column). Then 12 s (one
supervisor tick, so the LED pattern is set) and a read-only check script on the
unit: `led-user` trigger and brightness, gadget UDC and linked functions, the
getty on ttyGS0, `iw dev wlan0 link` SSID and `iw dev` interface types,
`tailscale status --json` BackendState, `ps` for hostapd/dnsmasq other than the
USB-Ethernet one, number of S96 supervisor loops, VmRSS, `aicwf_dbg_level`, and
tailvision `WARN`/`ERROR`, `oom`, `segfault`, `Killed` lines since the
`rsprobe` marker. Then a newline on `tailvision-02-console` and a wait (8 s
max) for `login:`; no credentials were ever typed. Restarts were 30-37 s apart
(start to start), except 6 to 7, which were 28 s apart (the pause was
lengthened from restart 8 on).

**Expected** (from `src/led.rs`, `src/gadget.rs`, `src/supervisor.rs`): the
LicheeRV Nano's `led-user` has no `timer` trigger, so `Led` uses the software
blinker, writes trigger `none` and drives `brightness`; on exit it writes back
the trigger it found at start. The trigger before the first restart was
`none` (no `linux,default-trigger` in the device tree), so "restored" means
`none`, and READY (Wi-Fi and Tailscale up) is a lit LED, brightness 1. The
gadget has no `Drop`: configfs and the UDC binding outlive the process, and
`Gadget::setup` only unbinds when the serial number or the function set
changes, so a restart should leave the gadget bound and the ttyGS0 getty
running.

| # | start (UTC) | restart cmd | MCP ready | LED trigger / brightness | gadget (UDC, functions) | CDC ACM `login:` on console | Wi-Fi / Tailscale | stray hotspot | VmRSS kB | tailvision PID |
|---|---|---|---|---|---|---|---|---|---|---|
| 1 | 15:46:12 | 1.50 s | 2.48 s | none / 1 | bound, 4 fns | yes | ORBI47 / Running | none | 5764 | 2361 |
| 2 | 15:46:57 | 1.53 s | 2.49 s | none / 1 | bound, 4 fns | yes | ORBI47 / Running | none | 5764 | 2525 |
| 3 | 15:47:29 | 1.72 s | 2.53 s | none / 1 | bound, 4 fns | yes | ORBI47 / Running | none | 5768 | 2670 |
| 4 | 15:48:00 | 1.66 s | 2.58 s | none / 1 | bound, 4 fns | yes | ORBI47 / Running | none | 5768 | 2818 |
| 5 | 15:48:31 | 1.58 s | 2.59 s | none / 1 | bound, 4 fns | yes | ORBI47 / Running | none | 5768 | 2959 |
| 6 | 15:49:01 | 1.04 s | 1.86 s | none / 1 | bound, 4 fns | yes | ORBI47 / Running | none | 5776 | 3093 |
| 7 | 15:49:29 | 1.50 s | 2.29 s | none / 1 | bound, 4 fns | yes | ORBI47 / Running | none | 5776 | 3229 |
| 8 | 15:50:06 | 1.52 s | 2.28 s | none / 1 | bound, 4 fns | yes | ORBI47 / Running | none | 5768 | 3373 |
| 9 | 15:50:41 | 1.49 s | 2.28 s | none / 1 | bound, 4 fns | yes | ORBI47 / Running | none | 5768 | 3518 |
| 10 | 15:51:17 | 1.53 s | 2.33 s | none / 1 | bound, 4 fns | yes | ORBI47 / Running | none | 5776 | 3662 |
| 11 | 15:51:53 | 0.99 s | 1.78 s | none / 1 | bound, 4 fns | yes | ORBI47 / Running | none | 5776 | 3803 |
| 12 | 15:52:28 | 1.52 s | 2.38 s | none / 1 | bound, 4 fns | yes | ORBI47 / Running | none | 5776 | 3949 |
| 13 | 15:53:03 | 1.58 s | 2.39 s | none / 1 | bound, 4 fns | yes | ORBI47 / Running | none | 5768 | 4093 |
| 14 | 15:53:39 | 1.47 s | 2.29 s | none / 1 | bound, 4 fns | yes | ORBI47 / Running | none | 5776 | 472 |
| 15 | 15:54:14 | 1.48 s | 2.35 s | none / 1 | bound, 4 fns | yes | ORBI47 / Running | none | 5768 | 626 |
| 16 | 15:54:50 | 1.54 s | 2.39 s | none / 1 | bound, 4 fns | yes | ORBI47 / Running | none | 5776 | 770 |
| 17 | 15:55:25 | 1.51 s | 2.35 s | none / 1 | bound, 4 fns | yes | ORBI47 / Running | none | 5776 | 913 |
| 18 | 15:56:01 | 1.01 s | 1.85 s | none / 1 | bound, 4 fns | yes | ORBI47 / Running | none | 5776 | 1056 |
| 19 | 15:56:36 | 1.49 s | 2.27 s | none / 1 | bound, 4 fns | yes | ORBI47 / Running | none | 5768 | 1200 |
| 20 | 15:57:11 | 1.51 s | 2.32 s | none / 1 | bound, 4 fns | yes | ORBI47 / Running | none | 5776 | 1345 |

Columns: "bound, 4 fns" = `UDC` is `4340000.usb` and `configs/c.1` links
`acm.gs0`, `ecm.usb0`, `hid.keyboard`, `hid.touch`. "Stray hotspot none" = no
`hostapd`, no dnsmasq other than the USB-Ethernet one, and `iw dev` shows only
`managed` (wlan0) and `P2P-device`, no `AP` interface. In every row exactly one
S96 supervisor loop was running, `aicwf_dbg_level` was 3, and no tailvision
`WARN`/`ERROR`, `oom`, `segfault` or `Killed` line was logged. The PID wraps
after 4093 because `pid_max` is 4096.

**Result: 20 of 20 restarts passed every check.**

- MCP ready (tailnet `tools/list`, from the restart command): min 1.78 s,
  median 2.33 s, max 2.59 s. The stop (`restart cmd`) is 1.0-1.7 s;
  tailvision logs `listening` about 1-2 s after the `rsprobe` marker.
- LED: trigger `none`, brightness 1 (READY) after every restart, the same as
  before the first restart and what `led.rs` restores. The LED itself was not
  looked at (the camera does not see it), and the state in the gap between stop
  and start was not sampled.
- Gadget: never re-enumerated; the ttyGS0 getty kept PID 453 through all 20
  restarts, and the console answered `login:` after every one.
- Wi-Fi stayed on `ORBI47`, Tailscale `Running`, no setup hotspot appeared.
- VmRSS 12 s after start: 5764-5776 kB every time (no growth over 20
  restarts). Each start also restarts the USB-Ethernet dnsmasq and logs
  `rfkill: unblock set for type wifi` (from `netmgr::set_country`); both are
  expected and did not disturb Wi-Fi.
- Each start opens and closes the camera once (`vpss_open`/`vpss_release`, two
  `CVI_VI_StopPipe ... Pipe(0) is stop` warnings): the camera probe, not a
  capture.
- After restart 2 (15:47) `/var/log/messages` rotated: the boot at 15:26 had
  filled most of the 200 KB file (see section 3 on the boot flood).

## 3. Reboot

One `reboot` over ssh at 15:58:00.8 (UTC, this machine's clock; `logger -t
rsprobe "reboot begin"; sync; reboot`), with `tailvision-02-console` open the
whole time.

**Console.** The adapter stayed connected. When the system went down the ttyGS0
getty printed one more `Welcome to Linux` / `tailvision-02 login:` and then the
port went silent; nothing of the boot itself appears there, because rcS and the
kernel write to `ttyS0` (`console=ttyS0,115200`), not to the USB gadget. After
the boot a newline gave `tailvision-02 login:` again. The console was not
polled continuously during the boot, so the time the prompt came back is taken
from the unit: the ttyGS0 getty (PID 464) started at kernel time 10.46 s
(`/proc/<pid>/stat` start time; the inittab entry waits for `/dev/ttyGS0`)
and the gadget was bound to the UDC at 10.92 s, so the login prompt is
reachable from about 11 s after kernel start (about 19.5 s after the reboot
command).

**Order of the init scripts.** rcS runs `/etc/init.d/S??*` in glob order, one
after the other. Its output goes to ttyS0, which is not on the adapter, and
`/var/log/messages` holds no line from the scripts themselves, so the order is
taken from process start times (kernel time, `/proc/<pid>/stat`) and syslog:

| kernel time | what | evidence |
|---|---|---|
| 0.84 s | kernel `Freeing unused kernel memory`, userspace starts | syslog |
| 2.21 s | S01syslogd | syslogd PID 198 start time |
| - | **S05tailvision-boot**: ran as a no-op, printed nothing | `/etc/tailvision/boot` and `boot.remove` do not exist (the first-boot work was done long ago), so the script exits at once; no `boot partition settled` line. Its place in the order is by name only. |
| 5.45-11.74 s | AIC8800 Wi-Fi driver loaded (S25wifimod), 982 driver lines logged | syslog |
| 8.20 s | wpa_supplicant (S30wifi) | PID 360 |
| 9.07 s | sshd (S50sshd) | PID 403 |
| **9.13 s** | **S95tailscaled**: tailscaled | PID 413 |
| **9.14 s** | **S96tailvision**: supervisor loop PID 415, tailvision PID 417 | |
| 10.4 s | wlan0 link up | syslog |
| 10.46 s | getty on ttyGS0 (CDC ACM login; `/dev/ttyGS0` existed before the UDC was bound) | PID 464 |
| 10.92 s | USB gadget bound by tailvision (`dwc2 4340000.usb: bound driver configfs-gadget`) | syslog |
| 11.67 s | tailvision `listening bind=[::]:80` (15:58:21.018) | syslog |
| 11.74 s | last AIC8800 debug line (S96 has set `aicwf_dbg_level` 3) | syslog |
| about 15 s | tailscale0 gets its link-local address (ntpd: 15:58:25) | syslog |
| about 29.6 s | tailscale0 gets 100.64.0.2 (ntpd: 15:58:39) | syslog |

Order: **S05tailvision-boot (no-op) → S95tailscaled → S96tailvision**, as
the names say; S96 started 10 ms after S95.

**Times.**

| | from the reboot command | from kernel start |
|---|---|---|
| kernel start (15:58:09.35, from `/proc/uptime` read over ssh, ±0.4 s) | 8.5 s | 0 |
| tailvision listening on :80 (unit-local) | 20.2 s | 11.7 s |
| tailnet address on tailscale0 (ntpd, 1 s resolution) | about 38 s | about 29.6 s |
| ssh over the tailnet answers again | 47.0 s | 38.4 s |
| **MCP `tools/list` answers over the tailnet** | **47.4 s** | **38.9 s** |

The MCP figure is an upper bound: the probe only started once ssh answered,
and ssh was polled every 2-6 s, so MCP could have answered a few seconds
earlier, but not before tailscale0 had its tailnet address (about 29.6 s after
kernel start). Over the tailnet the unit is gated by Tailscale coming up,
about 18 s after tailvision is listening. HTTP stopped answering 2.9 s after
the reboot command.

**After the boot** (15:58:58 and 15:59:53): tailvision PID 417, VmRSS 5328 kB
then 5188 kB; `led-user` `none` / 1; gadget bound with the 4 functions; ttyGS0
login prompt answers; wlan0 on `ORBI47`; Tailscale `Running`; no hostapd, no
AP interface; one S96 loop (one check at 15:59:53 counted 2 matching `ps`
lines, a re-check right after showed one loop, PID 415, with tailvision as its
only child); `aicwf_dbg_level` 3. Binaries unchanged (section 0 shas).

**Boot log flood.** 1 minute after the boot `/var/log/messages` was already
173 105 bytes; the first 1 395 lines (up to tailvision listening) are 166 491
bytes, of which 982 AIC8800 lines (`AICWFDBG(...)`, `aic_btsdio`, `rwnx_*`)
are 120 605 bytes, all logged between kernel time 5.4 s (module load,
S25wifimod) and 11.7 s (S96 sets level 3). With BusyBox syslogd rotating at
200 KB (section 4), every boot starts with a log about 85% full, and the next
~30 KB of messages (about 15 min of captures at the soak's rate) push the
boot log into `messages.0`; the rotation after it drops it. That is what
happened after the 15:26 boot (rotated at 15:47). Same cause as noted at the
end of section 4: `aicwf_dbg_level` is only set by S96. Handed off below.
Also seen: every `iw dev` query logs two `get_txpwr_max:txpwr_max:18` kernel
warnings even at level 3 (my checks caused 36 of them).

## 4. Logs

Observation only; nothing was changed on the unit. `/var/log` is a symlink to
`/tmp` (RAM-backed on this unit), so the log costs memory, not flash.

**Setup.** `/etc/init.d/S01syslogd` starts `start-stop-daemon -b -m -S -q -p
/var/run/syslogd.pid -x /sbin/syslogd -- -n $SYSLOGD_ARGS`; `SYSLOGD_ARGS` is
empty and `/etc/default/syslogd` does not exist, so BusyBox syslogd runs with its
defaults: no `-s`, no `-b` (its defaults are 200 KB then rotate, one backup:
`messages.0` is 204 837 bytes, `messages` rotates at about 200 KB). There is no
`/etc/syslog.conf` and no logrotate. `S02klogd` sends kernel messages into
syslog; kernel console log level is `loglevel=0` on the kernel command line.
`ps` shows `/sbin/syslogd -n`, PID 198.

**Growth, bytes per hour** (`wc -c < /var/log/messages`; the file did not rotate
in these windows, uptime in s from `/proc/uptime`):

| window | from | to | bytes | per hour |
|---|---|---|---|---|
| capture soak, 1 capture per ~14.6 s (14:01:32 to 14:49:37, 48 min 5 s) | 40 340 | 145 731 | 105 391 | **about 131 600 B/h** (about 129 KB/h) |
| idle, no capture of mine (14:50:57 to 15:01:26, 10 min 29 s) | 148 531 | 149 890 | 1 359 | **about 7 800 B/h** |

The idle figure includes the sshd lines of my own three ssh sessions, so the
true idle rate is lower still; a capture of someone else would add to it.
Per capture: 5 kernel lines (`vpss_open`, `open channel no. 0`, `close channel
no. 0`, `vi_event_handler exit`, `vpss_release`, about 270 bytes) plus
tailvision's own `INFO` lines, about 0.5 KB per capture in total. At 131 KB/h of
captures the 200 KB file rotates after about 1.5 h and the two files together
keep about 3 h; with a capture every few minutes it keeps days.
Start of the soak: `messages` 36 346 bytes (14:00), `messages.0` 204 837
(13:07). End of the soak: `messages` 148 127 (14:50), `messages.0` unchanged,
so one rotation had happened at 13:07 before the soak and none in it.

**Top sources** (`awk '{print $6}'`, count of lines per program, whole of
`messages.0` + `messages`, 2 588 lines from 05:45 to 15:01 unit time): `kernel`
1 959, `sshd` 568, `tailvision` 450, `avahi-daemon` 6, `dnsmasq` 3,
`dnsmasq-dhcp` 2, `rfkill` 1. In the current `messages` alone (1 116 kernel, 175
tailvision, 168 sshd) the bytes are: kernel 91 383, tailvision 34 402, the rest
under 1 KB each (sshd is mostly my own ssh logins, one line pair per command).
So kernel capture noise (cvi VPSS lines) is the main source, and the AIC8800
debug flood is not present.

**AIC8800 log level.** `/sys/module/aic8800_fdrv/parameters/aicwf_dbg_level` = **3**
(set by `S96tailvision` at start, see section 0; the driver's own default is
higher and logs every few tens of ms). Other module: `aic8800_bsp` has only
`adap_test`, `testmode`, `aic_fw_path`, no log parameter. `dmesg | grep -ci aic`
is 0 at the end (the ring held 929 lines, so older lines have scrolled out) and
no `aic` line is in `messages`: the Wi-Fi driver does not log at level 3, rate
zero lines per hour in these windows. `/proc/sys/kernel/printk` = `0 4 1 7`.
The level is only set when `S96tailvision` starts, so a boot before S96 runs
(S25wifimod loads the module) is not covered by it; the second item
(restarts/reboot) can look at the flood between module load and S96.

### Commands used (section 1 and 4)

```sh
ssh root@tailvision-02 -- 'sha256sum /usr/bin/tailvision; date; uptime'
ssh root@tailvision-02 -- python3 - 204 < soak.py   # soak.py: not in the repository
ssh root@tailvision-02 -- 'wc -c < /var/log/messages; date +%T; cat /proc/uptime; ls -l /var/log/messages*'
ssh root@tailvision-02 -- 'cat /etc/init.d/S01syslogd; cat /proc/cmdline; ps | grep "[s]yslogd"'
ssh root@tailvision-02 -- 'for f in /sys/module/aic8800*/parameters/*; do echo $f $(cat $f); done; cat /proc/sys/kernel/printk; dmesg | grep -ci aic'
ssh root@tailvision-02 -- 'cat /var/log/messages.0 /var/log/messages | awk "{print \$6}" | sed "s/\[[0-9]*\]//" | sort | uniq -c | sort -rn'
# per sample inside soak.py: grep -E 'VmRSS|VmHWM' /proc/<pid>/status; ps -o pid,etime,args | grep '[c]vi-still';
#   grep over /var/log/messages and dmesg for cvi-still kill/timeout and oom; wc -c < /var/log/messages
```

## 5. Comparison with tailvision-01 (plan #714)

**Plan #714's figures were not available at this commit.**
`docs/lichee-reliability.md` is not in this workspace (commit `48b37d0`), nor
in any of the repository's refs copied into it (`git for-each-ref
refs/connected/origin/`, every branch checked with `git cat-file -e
<ref>:docs/lichee-reliability.md`), and `origin` could not be reached from
this task machine (`git ls-remote origin`: host key verification failed).
tailvision-01 was not used. So there is no side-by-side table; these are
tailvision-02's figures, ready to be set next to tailvision-01's when #714's
file lands:

| figure | tailvision-02 | tailvision-01 |
|---|---|---|
| binary | release riscv64 build of `2df4f03` (contains `e469f9d`), sha256 `173adb94…3f22c1` | not available |
| `/shot.jpg` latency, on the unit (min / median / max) | 3.95 / 4.37 / 5.00 s (102 captures) | not available |
| `take_screenshot` latency, on the unit (min / median / max) | 8.02 / 10.86 / 13.82 s (102 captures) | not available |
| capture failures | 0 of 204 | not available |
| hung or killed cvi-still | 0 | not available |
| tailvision VmRSS | 3.6-5.4 MB over 200 captures, no trend; 5.76-5.78 MB after each restart; 5.2-5.3 MB after the boot | not available |
| restarts passing all checks | 20 / 20 | not available |
| MCP ready after a restart (tailnet, from the command) | 1.78 / 2.33 / 2.59 s (min / median / max) | not available |
| LED trigger after restart | `none` / brightness 1, as before and as `led.rs` restores (20 / 20) | not available |
| gadget after restart | bound, 4 functions, no re-enumeration, ttyGS0 `login:` (20 / 20) | not available |
| stray setup hotspot | none (20 restarts + boot) | not available |
| boot order | S05tailvision-boot (no-op) → S95tailscaled (9.13 s) → S96tailvision (9.14 s) | not available |
| boot to tailvision listening (unit-local) | 11.7 s from kernel start, 20.2 s from `reboot` | not available |
| boot to MCP ready over the tailnet | ≤ 38.9 s from kernel start, ≤ 47.4 s from `reboot` (gated by Tailscale, tailnet address at about 29.6 s) | not available |
| `/var/log/messages` growth | about 131 600 B/h during captures, about 7 800 B/h idle; about 166 KB written by the boot before S96 | not available |
| AIC8800 `aicwf_dbg_level` | 3 from S96 on; driver default before that, 982 lines / 120 KB at each boot | not available |

**Defects and where they belong.** Only one defect was found on tailvision-02
(the boot-time AIC8800 log flood, handoff 1 below). Without tailvision-01's
figures it cannot be *measured* as unit-specific or common; by its cause it is
**common to the build**: the level is set only by the build's
`deploy/lichee/S96tailvision`, which runs after Sipeed's `S25wifimod` loads the
driver on every LicheeRV Nano W running this image, and nothing about it
depends on this unit's hardware. To be confirmed against tailvision-01's
`/var/log/messages` right after a boot when #714's figures are available.
Not called defects: the 30 s that Tailscale takes to get its address after a
boot (network, not tailvision), the reboot at about 15:26 by someone else
(cause unknown, nothing in the remaining log), and the older OOM kill seen by
the soak (section 1, before this plan).

## Handoffs

### 1. AIC8800 debug flood at every boot fills the syslog (owner: plan #714, `deploy/lichee/**`)

**Seen on tailvision-02** (section 3): between the driver load (S25wifimod,
kernel time 5.4 s) and S96tailvision setting `aicwf_dbg_level` to 3 (11.7 s),
the AIC8800 driver logs 982 lines, 120 605 bytes. BusyBox syslogd rotates
`/var/log/messages` at 200 KB, so each boot starts with the file about 85%
full; the boot's own lines (kernel, init, tailvision's first start) are pushed
into `messages.0` within about 15 min of captures and lost at the next
rotation. `S96tailvision`'s own comment says the flood "rotates everything
else out of the small syslog within seconds"; the boot window is not covered.
**Common to the build** (see section 5); the load-time part is now confirmed on
tailvision-01 too (see Status below).

**Direction (since done, see Status below):** set the level as the module
loads (a module option, or a script ordered right after `S25wifimod`, e.g. an
`S26tailvision-wifilog` in `deploy/lichee/` installed by
`deploy/install-lichee.sh` and the image builder), keeping S96's line as a
fallback. The S26 script alone was not enough; the module option at level 1
was.

**Failing-test sketch** (`tests/lichee_wifi_log.rs`, plan #714's test file
pattern):

```rust
#[test]
fn aic8800_log_level_is_set_before_s96() {
    // Setup: every init script the LicheeRV Nano deploy installs.
    let dir = std::path::Path::new("deploy/lichee");
    let setters: Vec<String> = std::fs::read_dir(dir).unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| std::fs::read_to_string(dir.join(n)).unwrap_or_default()
            .contains("aicwf_dbg_level"))
        .collect();
    // Fails today: only S96tailvision sets it, long after S25wifimod.
    assert!(
        setters.iter().any(|n| n.starts_with('S') && &n[1..3] < "30"),
        "aicwf_dbg_level only set by {setters:?}; the driver floods the boot log"
    );
}
```

On the board the matching check is `grep -c AICWFDBG /var/log/messages` right
after a boot: 784 `AICWFDBG` lines today (plus `aic_btsdio`/`rwnx_*`); the fix
reads 10 (see the status below).

**Status: fixed (level 1 at load time).** History: the original count was
about 784-801 `AICWFDBG` lines per boot. `S26tailvision-wifilog` after S25
(plus S24) brought it to about 402, but those lines come during `insmod` at
5-6 s, before any later script can act. Loading at `aicwf_dbg_level=3` via the
S25 patch only went from 405 to 359: level 3 is a bitmask that includes
LOGINFO, and S24 writes 3 mid-init, which cancels the load-time value. The
board-wifilog-levels measurements (below) found what silences it. The final
fix: the S25 patch loads `aic8800_fdrv` with `aicwf_dbg_level=1`, and
S24/S26/S96 write 1 instead of 3. S96's line stays as a fallback; the scripts
are installed by `deploy/install-lichee.sh` and `deploy/build-image-lichee.sh`.
On tailvision-01 after one reboot (board-wifilog-level1), `grep -c AICWFDBG
/var/log/messages` read **10**, against 784 originally; the leftovers are
about 3 `aic8800_bsp` lines and Bluetooth-patch lines, which
`aicwf_dbg_level` (a parameter of `aic8800_fdrv`) cannot remove. Cost: the
driver's INFO/DEBUG connect diagnostics are no longer logged. 10 is at or
below the 21 measured with S24/S26 aside, so the item counts as fixed.

| Configuration (tailvision-01) | `AICWFDBG` lines |
|---|---|
| Original (S96 writes 3 at 11.7 s) | 784-801 |
| S26 after S25, plus S24 | ~402 |
| Load at level 3 via S25 patch (S24 writes 3) | 359 (was 405) |
| Level 1 at load, S24/S26 still active (writing 3) | 357 |
| Level 0 or 1, S24/S26 aside | 21 |
| `syslogd -l 4` | 0, but drops every kern.warn; rejected |
| Final: load at 1, S24/S26/S96 write 1, one reboot | 10 |

Not run: a freshly built and flashed SD image; tailvision-02 after the change.

### Notes for the planner (no owner, not defects)

- tailvision-02 was rebooted at about 15:26 by someone outside this item,
  between the soak and restarts items; the reason is not known.
- `tailscaled` is started with `start-stop-daemon -b`, so its output is not
  in syslog; the Tailscale bring-up time at boot could only be inferred from
  ntpd's interface lines.
