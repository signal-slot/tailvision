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

pending

## 2. Restarts

pending

## 3. Reboot

pending

## 4. Logs

pending

## 5. Comparison with tailvision-01 (plan #714)

pending

## Handoffs

pending
