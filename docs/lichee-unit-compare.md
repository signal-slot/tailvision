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
- Not run on the board: everything in sections 1-5 (pending).
- Soak item (sections 1 and 4): 204 captures through `/shot.jpg` and MCP
  `take_screenshot`, 14:00:52 to 14:50:42 unit time, run on the unit against
  127.0.0.1; log growth read 14:01-14:50 and in a 10 min idle stretch to 15:01;
  commands at the end of section 4. Nothing was restarted or changed. Sections
  2, 3 and 5 are still pending.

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

pending

## 3. Reboot

pending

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

pending

## Handoffs

pending
