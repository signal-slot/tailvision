# Board check: Pi Zero W USB gadget, input events and RSS (tailvision-am62p → verdin-am62p)

- Date: 2026-12-14, 16:26–16:31 JST
- main commit: `b1dd22d`. **The installed Oct 18 binary was tested
  (`fdc5edf6…`), not the current main.** Nothing was built or swapped.
- Units: `tailvision-am62p` (Raspberry Pi Zero W + Camera Module 3 Wide, ssh `pi`,
  MCP), `verdin-am62p` (Toradex Verdin AM62P, Torizon 7.6.1, kernel
  6.6.138-7.6.1, ssh `torizon`, up 8 h 16 min at the check), `serial-am62p`.

**Outcome in one line:** the Pi reports its gadget `configured` and its MCP
`tap` / `type_text` / `press_key` calls all succeed with the predicted digitizer
values, but **the AM62P never enumerated the tailvision HID devices**: no
`1d6b:0104` device on its USB bus, no tailvision entry in
`/proc/bus/input/devices`, and not one input event from the 4 calls. So the
host side of the gadget path could not be confirmed; the Pi's RSS under load was
measured (idle ≈ 5 MB, peak 112 MB, VmHWM 167.5 MB, no growth). The Pi was not
changed: same sha256, same PID 704.

## 0. Baseline on the Pi (before and after)

| | Before (16:26:50) | After (16:30:51) |
|---|---|---|
| sha256 `/usr/local/bin/tailvision` | `fdc5edf60aa100c54a4ac334714285c34be6946af0c2483c265b1dfdfabdf63e` | (same; read at 16:30:51) `fdc5edf60aa100c54a4ac334714285c34be6946af0c2483c265b1dfdfabdf63e` |
| MainPID | 704 | 704 |
| NRestarts | 0 | 0 |
| ActiveEnterTimestamp | Thu 2026-10-29 09:58:10 JST | Thu 2026-10-29 09:58:10 JST |
| `/sys/class/udc/*/state` | `configured` | `configured` |

Commands: `sha256sum /usr/local/bin/tailvision`,
`systemctl show -p MainPID,NRestarts,ActiveEnterTimestamp tailvision`,
`cat /sys/class/udc/*/state`. Only these read-only commands plus `/proc` and
sysfs reads were run on the Pi; no sudo.

Extra Pi-side facts (read-only): gadget `tailvision`, `idVendor=0x1d6b`
`idProduct=0x0104`, product string `tailvision`, UDC `20980000.usb`,
functions `hid.keyboard` and `hid.touch`, `/dev/hidg0` and `/dev/hidg1`
(root-only), `current_speed` high-speed, `vcgencmd get_throttled` 0x0. The Pi's
`dmesg` ends with `dwc2 20980000.usb: new address 11` at uptime 3 418 299 s,
which is **≈ 6.7 days before the check** (Pi uptime 3 997 717 s). No dwc2 event
since then, although the AM62P was restarted about 8 h before the check.

## 1. AM62P HID enumeration (verdin-am62p, ssh, read-only)

`evtest` is installed (`/usr/bin/evtest`), as are `python3`, `od`, `hexdump`,
`lsusb`. The `torizon` user is in group `input`.

`/proc/bus/input/devices` has **3 devices, none from tailvision**:

```
I: Bus=0019 Vendor=0001 Product=0001 Version=0100
N: Name="gpio-keys"                     H: Handlers=kbd event0
I: Bus=0018 Vendor=0000 Product=0000 Version=0000
N: Name="tps65219-pwrbutton"            H: Handlers=kbd event1
I: Bus=0018 Vendor=0000 Product=0000 Version=0000
N: Name="ilitek_ts"  (i2c 2-0041)       H: Handlers=event2
   B: PROP=2  EV=b  KEY=400  ABS=260800000000003
```

`evtest /dev/input/event2` reports the on-board LCD's own touch controller
(`ilitek_ts`): ABS_MT_POSITION_X 0..1023, ABS_MT_POSITION_Y 0..599,
ABS_MT_TRACKING_ID 0..65535. This is the AM62P's own touch panel, not the
gadget. The expected gadget range (0..32767, `src/gadget.rs`) does not appear
anywhere on the AM62P.

USB on the AM62P (`lsusb -t`, `dmesg | grep -iE 'hid|input|usb'`): one xHCI
bus (`xhci-hcd.4.auto`, 480M) with a Microchip USB2744 hub (`0424:2744`) and its
hub controller (`0424:2740`, vendor-specific, no driver). Only `usbhid` and
`hid: raw HID events driver` core messages; no `hid-generic`, no `input:
tailvision…`, no `1d6b:0104`. The second controller `31000000.usb` is a UDC in
state `not attached` (`/sys/class/udc`). `dmesg` shows no USB disconnect or error
other than the hub's boot-time re-enumeration at 11–12 s.

**Result: tailvision keyboard and touch devices are NOT enumerated on the
AM62P.** Candidate explanations (not tested, no further access): the Pi's USB
data cable goes to a different host or port than the one that shows up in this
AM62P's xHCI bus (the Pi's `configured` state has been unchanged for 6.7 days
across the AM62P's reboot, so some other host may be the one configured), or
the stale state is held by a hub. The farm note that the unit is "attached to the
Verdin AM62P" is therefore not confirmed. Not checked: physical cabling.

## 2. tap / type_text / press_key with evtest running on the AM62P

Setup: `evtest` on `/dev/input/event0`, `event1`, `event2` in parallel for 15
min, started 16:27:18, **without `--grab`** (no gadget devices existed to
grab; grabbing `event2` would have blocked the real touch panel, which was
unnecessary). Console `serial-am62p`: **not usable** — `serial_status` reported
`unavailable: connecting to serial-am62p.example-tailnet.ts.net:35933 timed out`, so no
console watch; AM62P `dmesg` over ssh was used instead (no new line after the
calls; last lines are `wlan: SCAN COMPLETED`).

Mapping, from `src/touch.rs`: normalised `u = x / output_width`,
`v = y / output_height` of the last screenshot, digitizer = `round(t × 32767)`.
The last screenshot was 2450×1732 (region `[1300,950,4050,2592]`,
corners Auto `TL=(1573,1033) TR=(4005,1103) BR=(3785,2821) BL=(1414,2206)`).

| # | Call | Reply | Expected on AM62P | Observed on AM62P |
|---|---|---|---|---|
| 1 | `tap(1225, 866)` | `tapped (1225, 866) → digitizer (16384, 16384), held 60 ms` | ABS_X 16384 (=round(0.5×32767)), ABS_Y 16384 (round(0.5×32767)), BTN_TOUCH 1 then 0, ~60 ms apart | **no event** |
| 2 | `type_text("abc")` | `typed 3 of 3 characters` | KEY_A (30), KEY_B (48), KEY_C (46), each value 1 then 0 | **no event** |
| 3 | `tap(612, 433)` | `tapped (612, 433) → digitizer (8185, 8192), held 60 ms` | ABS_X 8185 (612/2450×32767=8184.8), ABS_Y 8192 (433/1732×32767=8191.6), BTN_TOUCH 1/0 | **no event** |
| 4 | `press_key("space")` | `pressed space (modifiers 0x00)` | KEY_SPACE (57) 1 then 0 | **no event** |

- The digitizer values in the replies equal the predicted values exactly, so
  the Pi-side mapping (`touch.rs`) works as documented on the Oct 18 build.
- `evtest` produced only its start-up header (50 lines, ending
  `Testing ... (interrupt to exit)`); `/dev/input` still held event0–2 after the
  calls. HID report bytes themselves were not read (`/dev/hidg*` is root-only on
  the Pi).
- Response times: tap and type_text replies came back within a few seconds
  (not timed to the second, no screen re-detection was needed because a
  screenshot had just been taken; the first screenshot of the session took
  about 30 s as expected). No tool returned an error.
- The calls' replies say success even though the host saw nothing: tailvision
  writes to `/dev/hidg*` with no host acknowledgement, so success only means
  the write was accepted by the gadget driver.

### Screenshot / shot.jpg after the input

| Call | Result |
|---|---|
| `take_screenshot region=[1300,950,4050,2592]` (before) | 2450×1732, 272 KB, fills 30 %: the AM62P LCD showing the Slint "Shader Effects" demo (Ripple, Pixelate, … cards), with a large glare spot on the left half |
| `take_screenshot region=… output_width=800` (after) | 800×694, 54 KB, fills 21 %. Detection drifted between the two calls (TR `x=4005` → `3242`, so the second crop cuts off the right card). Same demo, no visible reaction to the taps or to "abc" + space: there is no text field on this page. This is consistent with the input not arriving, but is not proof (the demo shows no visible effect for a tap on its title either) |
| `/shot.jpg` | HTTP 200, 1 013 036 bytes, 9.4 s, JPEG 4608×2592 (raw frame; AM62P LCD lower right, desk and cables) |
| `capture_debug` | 4608×2592, 971 KB. This time it outlined **4 screens** (1 desk/cable region above the LCD, 2 the upper half of the LCD, 3 the lower half, 4 the right cards); the green default pick has TL=(2952,1069) BR=(3911,1975), fills 7 %. The numbering differs again from the 1-screen result of the earlier survey (see `docs/pi-board-check.md` handoff 1) |

No image was committed.

## 3. Pi tailvision RSS (`/proc/704/status`, `/proc/meminfo`)

`/proc/704/status` is readable by `pi`. Sampled once per second over ssh,
16:27:18–16:30:34 (169 samples), while the calls above ran one at a time: 1
`take_screenshot` (~16:27:40), tap/type/press_key, 1 `take_screenshot`
(~16:28:27), `/shot.jpg` (16:28:42), `capture_debug` (~16:29:00–16:30:26).

| Moment | VmSize | VmRSS | VmHWM | MemFree | MemAvailable |
|---|---|---|---|---|---|
| Idle before (16:27:18) | 17 172 kB | 5 148 kB | 167 544 kB | 141 460 kB | 261 860 kB |
| take_screenshot #1 (16:27:40–16:28:04, 22 s) | up to 124 704 kB | peak 110 544 kB (16:27:48) | 167 544 kB | min 80 908 kB (16:27:48) | min ≈ 201 336 kB |
| Idle between (16:28:17) | 19 248 kB | 5 248 kB | 167 544 kB | 178 564 kB | – |
| take_screenshot #2 (16:28:27–16:28:41) | up to 124 680 kB | peak 110 596 kB | 167 544 kB | min 84 176 kB | – |
| `/shot.jpg` (16:28:42–51) | 19 228 kB (no rise) | ≈ 5 228 kB | 167 544 kB | 161 240 kB | – |
| capture_debug (16:29:00–16:30:26, 75 s of RSS > 10 MB) | up to 128 400 kB (16:30:24) | **peak 112 224 kB (16:30:26)** | 167 544 kB | min 95 672 kB at peak | 190 808 kB at peak |
| Idle after (16:30:34) | 19 236 kB | 5 236 kB | 167 544 kB | 184 892 kB | 280 040 kB |
| Final read (16:30:51) | – | 5 152 kB | 167 544 kB | – | – |

Findings:
- Idle RSS ≈ 5.1–5.2 MB; working peak ≈ 110–112 MB for every screenshot or debug
  call; the RSS returns to the idle value after each call, so no leak was seen
  over 4 heavy calls.
- **VmHWM is 167 544 kB and did not move** during this run: the all-time peak
  of this process (since 2026-10-29) is higher than anything these calls
  produced. It comes from an earlier, heavier call (not identified here).
- The `/shot.jpg` call did not raise tailvision's RSS visibly in the 1 s
  samples (it served 1 013 036 bytes in 9.4 s; any buffer was smaller than
  what one sample could catch, or the raw JPEG is served from a cached file).
- System MemTotal is the Zero W's ~512 MB (not recorded in the sample file);
  MemAvailable never fell below ≈ 190 MB.

## Run on the board / Not run

Run on the board:
- Step 0 baseline, before and after, on the Pi (sha256, PID, NRestarts, UDC state).
- Step 1: `/proc/bus/input/devices`, `dmesg | grep`, `lsusb`, `/sys/class/udc`
  on verdin-am62p; `evtest` header of event2; event0/1/2 observed for 15 min.
- Step 2: 2 `tap`, 1 `type_text("abc")`, 1 `press_key(space)` through the
  Pi's MCP; 2 `take_screenshot`, 1 `capture_debug`, 1 `/shot.jpg`.
- Step 3: RSS and meminfo sampling at 1 Hz, as above.

Not run:
- **Event decoding of an actual tap/key**: nothing arrived, so no codes or
  coordinates could be compared with the expected ones; only the Pi-side reply
  values were compared. Reason: the AM62P has no tailvision HID devices (§1).
- **`evtest --grab` on the gadget devices**: the devices do not exist on the
  AM62P. No grab of the on-board `ilitek_ts` was done (it would block the real
  touch panel for no gain).
- **Console watch on `serial-am62p`**: the serial adapter was unreachable
  (connect timed out); AM62P `dmesg` over ssh was used instead.
- **`press_key` with modifiers, Enter, `swipe`, `calibrate_camera`,
  `list_formats`**: outside the harmless-input rule or not needed.
- **Reading `/dev/hidg0` / `/dev/hidg1` on the Pi, or a binary/config change,
  restart or sudo on the Pi**: not allowed (root-only, `pi` has no passwordless
  sudo; nothing was attempted).
- **Checking the physical USB cable or the AM62P's other ports**: no physical
  access. Whether the Pi is wired to the AM62P at all is open.
- **The current main (`b1dd22d`) build**: not testable, the binary cannot be
  swapped; only the Oct 18 binary was run.
- **No package was installed and no config was changed on the AM62P**; the
  `evtest`/`pkill evtest` processes I started were stopped at the end.

## Handoff

- The next step for the gadget path is a person checking the Pi's data cable
  (the Pi has said `configured` for 6.7 days without a change; the AM62P, up
  8 h, has no matching device). Until that is fixed, tap/type cannot be
  verified end to end.
- The Pi RSS numbers are the Oct 18 build's; re-measure after a swap.
