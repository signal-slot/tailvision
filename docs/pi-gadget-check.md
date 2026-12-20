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
`unavailable: connecting to serial-am62p.tail8aa7d.ts.net:35933 timed out`, so no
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

---

<!-- Part 2: expected host-side values and empty sections for the board session -->

# Gadget check on the AM62P host: what it should see

- Written 2026-12-20, host-only, from the source at main `ea0bd76` and the git
  history. Nothing in this part was run on a device; no device was leased.
- Unit: `tailvision-am62p`, the Raspberry Pi Zero W camera unit running
  tailvision (with its own MCP server). Its USB gadget is plugged into
  `verdin-am62p` (target:am62p), the USB host. The earlier surveys of the unit
  are [pi-board-check.md](pi-board-check.md) (2026-12-13) and part 1 above
  (2026-12-14, in which the AM62P did not enumerate the gadget at all).
- **Status: expected values only; observations pending (board session).**
  Every value below comes from the code, not from the rig. The board session
  fills in the empty sections of §5 and records every deviation as a handoff
  (§5.11).
- Constraint for the session: change no file, binary or config on either
  device. The `pi` account on the unit has no root, so there is no binary
  swap (pi-board-check.md:8-15, :38). The check runs against the installed
  binary and the gadget exactly as they are.

## 1. Which code is on the unit

The installed binary is `/usr/local/bin/tailvision`, 5 377 608 bytes, mtime
2026-10-18 01:59, sha256 `fdc5edf6…`. It reports only `tailvision 0.1.0`
(pi-board-check.md:28-29). The service has run since the boot of 2026-10-29
with `NRestarts=0` (pi-board-check.md:27) as `tailvision --device /dev/video0`,
with no gadget flags (pi-board-check.md:25). configfs lives in RAM, so the
gadget the host sees was **built by this binary at that boot**. Its strings,
serial and descriptors are the ones this code writes, not ones left over from
an older run. The gadget holds only `hid.keyboard` + `hid.touch`, UDC
`20980000.usb` (pi-board-check.md:34-35), so there is no Ethernet (ECM)
function and no console (ACM) function.

### 1.1 Commits the binary contains

The last changes to `src/gadget.rs` / `src/touch.rs` before 2026-10-18
(`git log --follow -- src/gadget.rs src/touch.rs`):

| Commit | Date | What it changed | Host-visible? |
|---|---|---|---|
| `edafdd6` | 2026-10-08 | The gadget is touch + keyboard only; Ethernet becomes a debugging option | Yes: two functions, configuration `touch + keyboard`. Included. |
| `0961fc4` | 2026-10-09 | Touch descriptor: dropped the "In Range" usage (49 → 45 bytes), leaving only the tip switch. Setup now rewrites a stale descriptor of a gadget left by an earlier run | **Yes.** This is the ID_INPUT_TOUCHPAD → touchscreen fix (§1.3). Included. |
| `b5eca7b` | 2026-10-14 | Unbind writes a bare newline instead of an empty string | Indirect: re-enumeration really happens when the serial or a descriptor changes. Included. |
| `4f70b79` | 2026-10-14 | The serial number (the hostname) follows the board; a changed serial is rewritten and re-enumerates | **Yes:** serial = this board's hostname. Included. |

Diffing `41b510c` (2026-10-17 12:27, the last commit before the build date)
against `48ab862` (the 2026-10-18 04:05 tip) gives byte-identical
`src/gadget.rs` and `src/touch.rs`. **The date alone cannot pin the exact
commit.** The binary's `take_screenshot` already had `screen=N` / `region=`
in the December survey (pi-board-check.md:66-67), and those came in `63de719`,
committed 2026-10-18 04:02, *after* the 01:59 mtime. So the binary was built
from a working tree that was committed later, somewhere between `41b510c` and
`48ab862`. For the gadget this makes no difference, because both ends of that
range have the same gadget and touch code.

### 1.2 What main has that the Oct-18 binary lacks

Compared with the Oct-18 tree (`48ab862`), main (`ea0bd76`) has **byte-identical**:
both HID report descriptors, `TOUCH_MAX`, both report lengths, `touch_report`,
`tap`, `swipe`, `key_report`, `key`, `type_text`, the `MOD_*` bits,
`ascii_to_usage`, `key_name_to_usage` and `parse_modifiers`. These were
compared function by function. The gadget's id, string and function writes are
also unchanged (old `setup` fresh-build branch, `48ab862:src/gadget.rs:190-241`;
main's `build`, `src/gadget.rs:350-386`). The `src/main.rs` code from `point()`
to `press_key` (main `src/main.rs:531-637`, `48ab862:src/main.rs:487-593`) is
identical too, reply strings included. The changes since 2026-10-18:

| Commit | Date | Change | Effect on this unit's host if it were present | In the binary? |
|---|---|---|---|---|
| `eea03c4` | 2026-12-10 | LicheeRV Nano: OTG role switch, refuse a UDC held by another gadget, `/device_key` MAC fallback | None on a Pi Zero W | No |
| `e469f9d` | 2026-12-12 | `--usb-console`: a CDC ACM function; the configuration name can become `touch + keyboard + console` (`Extra::configuration`, `src/gadget.rs:239-249`) | Only with the flag or marker file; this unit has neither | No |
| `b4fa7be`, `934a442`, `bc1eb0d` | 2026-12-13/15 | Host tests (setup/teardown, report sequences, `hidg_node` parsing; the minor-number mask) | None | No |
| `9d59837` | 2026-12-13 | `to_digitizer` clamps u, v to 0..1 (`src/touch.rs:95-98`) | None for accepted points: `screenshot_to_screen` and `frame_to_screen` already clamp (`src/touch.rs:69`, `:90`) | No |
| `0cddbae` | 2026-12-14 | Rebuild a half-built gadget; a failed fresh build removes what it made (`src/gadget.rs:343-347`, `:399-404`) | Recovery paths only; a healthy gadget looks the same | No |
| `a18caae` | 2026-12-14 | `screenshot_to_screen` rejects a 0-sized screenshot instead of returning NaN (`src/touch.rs:42-44`) | None for a real screenshot | No |
| `9196389` | 2026-12-14 | HID writes are non-blocking with a 2 s timeout (`REPORT_TIMEOUT`, `send_within`, `src/gadget.rs:614-665`) | **Behaviour, not descriptors.** If the host is attached but does not read the endpoint, main fails the tool with `write /dev/hidgN: timed out after 2000 ms`. The Oct-18 binary does a blocking `write_all` (`48ab862:src/gadget.rs:302-313`), so the call **hangs** and keeps the gadget lock, and every later tap/key hangs with it | No |

None of these changes a descriptor byte, a string, the serial, the contact
count, the key tables or a timing. So §2–§4 give **one set of expected values
for both the installed Oct-18 binary and main**. The one difference the board
session can run into is the blocking write (last row). If a tap or a
type_text does not come back, it is a host that is not polling, not a crash,
and the unit cannot be restarted without root. Record it under §5.10 and do
not send more input.

### 1.3 What would tell versions apart on the host

The Oct-18 tree and main look the same from the host. Only code from before
`0961fc4` (2026-10-09) would look different, which should be impossible here,
because the gadget was rebuilt at the 2026-10-29 boot. Checks:

- **Touch report descriptor length and bytes** (§2.2): 45 bytes, with
  `95 07 81 03` (7 padding bits) right after the tip switch. The pre-`0961fc4`
  descriptor is 49 bytes and has `09 32 81 02 95 06 81 03` ("In Range" + 6
  padding bits) there (`0961fc4^:src/gadget.rs`).
- **udev classification**: `udevadm info -q property -n /dev/input/eventN | grep ID_INPUT`
  should give `ID_INPUT_TOUCHSCREEN=1` and **no** `ID_INPUT_TOUCHPAD`. Linux
  maps In Range to BTN_TOOL_FINGER, and udev calls a device with
  BTN_TOOL_FINGER but no INPUT_PROP_DIRECT a touchpad (comment at
  `src/gadget.rs:38-44`; `0961fc4` commit message).
- **BTN_TOOL_FINGER (325)** in `evtest`'s capability list would mean the same
  old descriptor.
- **Interface count**: 2. A third interface (CDC ACM or ECM) would mean a
  console or Ethernet function, which this unit does not run.
- The blocking-write difference of §1.2 is visible only when the host stops
  reading.

## 2. Expected descriptors

### 2.1 Device, configuration and interfaces

The values come from `build`, `src/gadget.rs:350-386` (the same writes as
`48ab862:src/gadget.rs:190-241`). The product string and serial are passed at
`src/main.rs:938-940` and `:948`.

| Field | Expected value | Source |
|---|---|---|
| idVendor:idProduct | `1d6b:0104` (lsusb: "Linux Foundation Multifunction Composite Gadget") | `src/gadget.rs:352-353` |
| bcdDevice | `0x0100` (1.00) | `src/gadget.rs:354` |
| bcdUSB | `0x0200` (2.00) | `src/gadget.rs:355` |
| iManufacturer | `Signal Slot Inc.` | `src/gadget.rs:358`; README.md:388-391 |
| iProduct | `tailvision` | `PRODUCT_NAME`, `src/main.rs:75`, written at `src/gadget.rs:359` |
| iSerial | `tailvision-am62p`: the contents of `/etc/hostname`, trimmed (`tailvision` if unreadable) | `src/main.rs:938-940`, written at `src/gadget.rs:357`; kept up to date at `src/gadget.rs:413-427` |
| Configuration | one configuration, value 1 (`c.1`), string `touch + keyboard` | `src/gadget.rs:361-365`, `:239-249` |
| MaxPower | 500 mA | `src/gadget.rs:366` |
| Interface 0 | HID (class 3), bInterfaceSubClass 0, bInterfaceProtocol 0: the touch digitizer, report length 5 | `src/gadget.rs:368-373`, linked first at `:382-384` |
| Interface 1 | HID (class 3), bInterfaceSubClass 1 (boot), bInterfaceProtocol 1 (keyboard), report length 8 | `src/gadget.rs:375-380` |
| Speed | high speed (the Pi's `current_speed`, part 1 §0) | – |

Notes:

- Interface order: `build` links `hid.touch` before `hid.keyboard`
  (`src/gadget.rs:382-384`), so interface 0 should be the touch digitizer.
  What identifies an interface is its report descriptor (§2.2), not its number.
- Endpoints are set by the kernel's f_hid, not by tailvision. f_hid gives each
  HID interface an interrupt-IN endpoint, and also an interrupt-OUT endpoint
  unless `no_out_endpoint` is set. `build` does not write `no_out_endpoint`,
  so expect `bNumEndpoints 2` per interface, with `wMaxPacketSize` equal to
  the report length (5 / 8) and f_hid's default `bInterval`. Record the
  addresses and intervals from `lsusb -v`; tailvision does not pick them.
- bDeviceClass/SubClass/Protocol are not written by `build`, so they keep
  configfs' defaults (0: defined per interface). Record the bytes.
- The unit re-enumerates only when it rewrites the serial, a descriptor or a
  function link (`src/gadget.rs:413-488`), and that happens only at service
  start. **No re-enumeration is expected during the session**, so a USB
  disconnect/reconnect in the AM62P's `dmesg` mid-session is a finding.

### 2.2 HID report descriptors

Both descriptors are the same on main and in the Oct-18 tree. Main's line
numbers are given first, with the Oct-18 ones (`48ab862`) after them.

#### Touch digitizer: 45 bytes (`src/gadget.rs:45-69`; `48ab862:src/gadget.rs:36-60`)

```text
05 0D 09 04 A1 01 09 22 A1 02 09 42 15 00 25 01
75 01 95 01 81 02 95 07 81 03 05 01 09 30 26 FF
7F 75 10 95 01 81 02 09 31 81 02 C0 C0
```

| Bytes | Item | Meaning on the host |
|---|---|---|
| `05 0D` | Usage Page (Digitizers) | |
| `09 04` | Usage (Touch Screen) | application collection type |
| `A1 01` | Collection (Application) | |
| `09 22` | Usage (Finger) | |
| `A1 02` | Collection (Logical) | |
| `09 42` | Usage (Tip Switch) | → BTN_TOUCH |
| `15 00 25 01 75 01 95 01 81 02` | Logical 0..1, 1 bit × 1, Input (Data,Var,Abs) | the tip bit (byte 0, bit 0) |
| `95 07 81 03` | 7 bits, Input (Const) | padding. **No "In Range"** (`src/gadget.rs:38-44`) |
| `05 01` | Usage Page (Generic Desktop) | |
| `09 30` | Usage (X) | → ABS_X |
| `26 FF 7F` | Logical Maximum 32767 | the minimum stays 0 from above → range **0..32767** (`TOUCH_MAX`, `src/gadget.rs:36`) |
| `75 10 95 01 81 02` | 16 bits × 1, Input (Data,Var,Abs) | X, little-endian |
| `09 31 81 02` | Usage (Y), Input | → ABS_Y, same range and size |
| `C0 C0` | End Collection × 2 | |

- **No report ID** (no `85 xx` item), so reports carry no ID byte.
- **No Contact Identifier (0x51), no Contact Count (0x54)**, and no second
  finger collection. It is a **single-finger** touchscreen (README.md:392-393),
  so the kernel's hid-multitouch does not bind it and the host sees plain
  ABS_X/ABS_Y, never ABS_MT_*.
- Input report, 5 bytes (`TOUCH_REPORT_LEN`, `src/gadget.rs:70`):
  `[tip, X lo, X hi, Y lo, Y hi]`, with X and Y capped at 32767
  (`touch_report`, `src/gadget.rs:544-549`).

#### Boot keyboard: 63 bytes (`src/gadget.rs:73-78`; `48ab862:src/gadget.rs:64-69`)

```text
05 01 09 06 A1 01 05 07 19 E0 29 E7 15 00 25 01
75 01 95 08 81 02 95 01 75 08 81 03 95 05 75 01
05 08 19 01 29 05 91 02 95 01 75 03 91 03 95 06
75 08 15 00 25 65 05 07 19 00 29 65 81 00 C0
```

| Bytes | Item | Meaning on the host |
|---|---|---|
| `05 01 09 06 A1 01` | Generic Desktop / Keyboard / Collection (Application) | |
| `05 07 19 E0 29 E7 15 00 25 01 75 01 95 08 81 02` | Keyboard page, usages 0xE0..0xE7, 8 × 1 bit, Input (Data,Var,Abs) | modifier byte: bit 0 LeftCtrl, 1 LeftShift, 2 LeftAlt, 3 LeftGUI, 4..7 the right-hand ones |
| `95 01 75 08 81 03` | 1 × 8 bits, Input (Const) | reserved byte |
| `95 05 75 01 05 08 19 01 29 05 91 02` | LED page 0x01..0x05, 5 × 1 bit, Output | NumLock..Kana LEDs (the unit never reads them) |
| `95 01 75 03 91 03` | 3 bits, Output (Const) | LED padding |
| `95 06 75 08 15 00 25 65 05 07 19 00 29 65 81 00` | 6 × 8 bits, logical 0..0x65, Keyboard page 0..0x65, Input (Data,Array) | six key slots (6KRO) |
| `C0` | End Collection | |

- No report ID. Input report, 8 bytes (`KEYBOARD_REPORT_LEN`,
  `src/gadget.rs:79`): `[modifiers, 0x00, key1..key6]` (`key_report`,
  `src/gadget.rs:575-582`). tailvision never sends more than one key code at
  a time.

### 2.3 What the host's logs should say

The gadget enumerates when the AM62P sees it attach (after a host boot or a
re-plug). Part 1 found **no** `1d6b:0104` on the AM62P's bus, so the first
check of the session is whether it is there at all.

- `dmesg`: `new high-speed USB device … using xhci-hcd`, `New USB device
  found, idVendor=1d6b, idProduct=0104, bcdDevice= 1.00`, `Product:
  tailvision`, `Manufacturer: Signal Slot Inc.`, `SerialNumber:
  tailvision-am62p`. Then two `hid-generic` lines, and two `input:` lines
  whose names start with `Signal Slot Inc. tailvision` (the kernel may append
  a suffix such as ` Touchscreen` / ` Keyboard`; record the exact names).
- `/proc/bus/input/devices` / `evtest` list: two new event devices besides
  `gpio-keys`, `tps65219-pwrbutton` and the on-board `ilitek_ts` (part 1 §1).
- A descriptor error (`device descriptor read/64, error -71`, `can't set
  config`, `hid-generic … probe failed`) is a fault (§5.11).

## 3. Expected touch mapping

### 3.1 From screenshot pixels to digitizer coordinates

1. Every `take_screenshot` stores the geometry of the image it returns: the
   detected corners in frame pixels, the frame size, and `output_size` = the
   size of the returned JPEG, together with rotation/flip
   (`src/pipeline.rs:225-230`; `ScreenGeometry::new`, `src/touch.rs:23-37`).
   The reply starts with `screen WxH from a …` (`describe`,
   `src/pipeline.rs:284-297`). Read W and H from there.
2. `tap` / `swipe` map each point with `point()` (`src/main.rs:531-545`).
   Without a stored geometry they fail with `call take_screenshot first so
   the screen position is known` (`src/main.rs:532-537`).
   - Screenshot pixels (the default) go through `screenshot_to_screen`
     (`src/touch.rs:40-70`). It accepts 0..=W and 0..=H and rejects anything
     else with `(x, y) is outside the WxH screenshot` (`src/touch.rs:45-51`).
     It undoes `rotation_degrees` and the flips, then sets `u = x/W`,
     `v = y/H`, clamped to 0..1. With the defaults (rotation 0, no flips; the
     unit never guesses orientation, README.md:72-77) this is just the
     fraction of the image.
   - `frame_coords=true` goes through `frame_to_screen`
     (`src/touch.rs:73-91`): the homography of the detected corners on raw
     `capture_debug` pixels. It allows up to 2 % outside the quad and clamps
     to 0..1.
3. `to_digitizer` (`src/touch.rs:95-98`): `X = round(u × 32767)`,
   `Y = round(v × 32767)`.
4. The report carries those two numbers unchanged, little-endian
   (`src/gadget.rs:544-549`). So **the ABS_X/ABS_Y values evtest prints must
   equal the digitizer numbers in the tool reply exactly**.

### 3.2 Corners and centre

The December survey's region screenshot was `region=[1300,950,4050,2592]` →
800x577 (pi-board-check.md:67), and part 1 got 2450x1732 with the default
output width. For a W×H screenshot with the defaults:

| Screenshot point (px) | u, v | Digitizer (X, Y) | 800x577 example |
|---|---|---|---|
| (0, 0): top-left | 0, 0 | **(0, 0)** | (0, 0) |
| (W, 0): top-right | 1, 0 | **(32767, 0)** | (800, 0) |
| (0, H): bottom-left | 0, 1 | **(0, 32767)** | (0, 577) |
| (W, H): bottom-right | 1, 1 | **(32767, 32767)** | (800, 577) |
| (W/2, H/2): centre | 0.5, 0.5 | **(16384, 16384)** | (400, 288.5) |

- 0.5 × 32767 = 16383.5, which rounds to **16384** (tests at
  `src/touch.rs:152`, `:315`). With an odd H the integer pixels next to the
  centre give, for 800x577, (400, 288) → (16384, 16355) and (400, 289) →
  (16384, 16412). Part 1 tapped (1225, 866) on 2450x1732 and got
  (16384, 16384) back.
- The corner values need the point exactly on the edge (x = W, y = H are
  accepted). A point 10 px inside gives about 410 / 568 on an 800 / 577 axis.
  Detection changes between calls (800x648, 800x637 and 800x577 in the
  December survey, pi-board-check.md:66-67, :98), so the session must use
  the WxH of **its own** latest screenshot.
- The host maps 0..32767 onto its display (README.md:388-389). So the digitizer
  corners should land on the AM62P display's corners, as far as the
  screenshot's corners are the LCD's corners. The visual check is §5.8. Part 1
  noted that the AM62P's own panel (`ilitek_ts`) reports 0..1023 × 0..599.
  That is a separate device and does not affect the gadget's range.

### 3.3 What evtest should show

The descriptor has no multitouch usages, so expect:

- Capabilities: `EV_SYN`, `EV_KEY` with **BTN_TOUCH (330)**, `EV_ABS` with
  **ABS_X (0)** and **ABS_Y (1)**, each `Min 0 Max 32767`, plus `EV_MSC`
  `MSC_SCAN` (hid-input sends the HID usage, `0xd0042` for the tip switch,
  with each key change).
- **No** ABS_MT_SLOT / ABS_MT_TRACKING_ID / ABS_MT_POSITION_* (those would
  mean an MT descriptor), and **no BTN_TOOL_FINGER (325)** (§1.3).
- evtest prints an event only when a value changes: an unchanged BTN_TOUCH
  or coordinate in a later report produces no event, just the `SYN_REPORT`
  if anything else changed.

**Tap** (`hold_ms` default 60, at most 10 000: `src/main.rs:555`): exactly
two reports (`Gadget::tap`, `src/gadget.rs:552-557`):

1. down (tip 1) at (X, Y) → `ABS_X X`, `ABS_Y Y` (when they differ from the
   last values), `BTN_TOUCH 1`, `SYN_REPORT`;
2. after `hold_ms` (plus the write time), up (tip 0) at the same (X, Y) →
   `BTN_TOUCH 0`, `SYN_REPORT`.

The gap between `BTN_TOUCH 1` and `0` should be ≈ hold_ms (60 ms by default,
800 ms for a long press). Nothing comes in between. The tool replies after the
finger lifts.

**Swipe** (`duration_ms` default 300, clamped to 50..10 000:
`src/main.rs:581`). `steps = duration_ms / 16`, clamped to 4..120
(`src/gadget.rs:562`). The sequence (`Gadget::swipe`, `src/gadget.rs:560-573`):

1. one down report at `from`;
2. `steps` move reports, tip still 1. Report i is at `from + (to − from) ×
   i/steps`, rounded, and comes after a sleep of `duration/steps`
   (`src/gadget.rs:568`). The last one is exactly `to`;
3. a 30 ms pause (`src/gadget.rs:571`), then the up report at `to`.

| duration_ms | steps | reports (down + moves + up) | interval | gesture ≈ |
|---|---|---|---|---|
| 50 (minimum) | 4 | 6 | 12.5 ms | 80 ms |
| 300 (default) | 18 | 20 | 16.7 ms | 330 ms |
| 1000 | 62 | 64 | 16.1 ms | 1030 ms |
| 10000 (maximum) | 120 (cap) | 122 | 83.3 ms | 10.03 s |

So a swipe is a **continuous drag**: `BTN_TOUCH 1` once at the start,
ABS_X/ABS_Y walking the straight line in equal steps, `BTN_TOUCH 0` once at the
end. A pure horizontal swipe shows only ABS_X events in the middle. A mutex
keeps one gesture from interleaving with another (`src/gadget.rs:84-85`).
The sequence tests in `src/gadget/sequence_tests.rs` (`tap_is_a_down_then_an_up_at_the_same_point`,
`swipe_*`) check the same sequences against a fake `/dev/hidg`.

### 3.4 What the tool replies report

- `tap` → `tapped (x, y) → digitizer (X, Y), held H ms`. x and y are the
  pixels passed (no decimals), X and Y the digitizer values sent
  (`src/main.rs:560-565`).
- `swipe` → `swiped (X1, Y1) → (X2, Y2) over D ms`. Both pairs are
  **digitizer** values, and D is the clamped duration (`src/main.rs:586-589`).
- Both fail with `USB gadget is not active …` when the unit has no gadget
  (`src/main.rs:522-529`).

The board agent compares the reply's digitizer values with evtest's ABS_X/ABS_Y
at `BTN_TOUCH 1` and at `BTN_TOUCH 0`. They must be equal.

## 4. Expected keyboard

### 4.1 Report sequence and timing

- `press_key` → `Gadget::key` (`src/gadget.rs:585-590`): one report
  `[modifiers, 0, code, 0…]`, a **20 ms** sleep, then an all-zero report.
  Modifier and key go down together and come up together.
- `type_text` → `Gadget::type_text` (`src/gadget.rs:593-607`), for each
  character: press report (modifier byte and code), **12 ms**, all-zero
  report, **12 ms**. That is ≈ 24 ms per character plus write time, so about
  40 characters per second. A character without a mapping is skipped without
  a report. Shift is sent per character, in the same report as the key.
- Replies: `type_text` → `typed N of M characters`, where N is the number
  sent and M the number of characters in the input (`src/main.rs:607-610`).
  `press_key` → `pressed <key as given> (modifiers 0xMM)`, where MM is the
  final modifier byte (`src/main.rs:633-636`).
- On the host, hid-input turns each modifier bit into its own key event. For
  `A` evtest shows, in one SYN frame, `KEY_LEFTSHIFT 1` and `KEY_A 1`
  (each after an `MSC_SCAN` with the usage, e.g. `0x700e1` / `0x70004`), and
  then `KEY_LEFTSHIFT 0` and `KEY_A 0` about 12 ms later. Key codes
  follow hid-input's usage table (`hid_keyboard[]` in the kernel's
  `drivers/hid/hid-input.c`). The names are from
  `include/uapi/linux/input-event-codes.h`. Under a US layout the character
  that reaches an application is the one in the first column.

### 4.2 Modifiers (`parse_modifiers`, `src/gadget.rs:761-777`)

The parts are joined with `+`, trimmed and case-insensitive, and empty parts
are ignored. Any other part fails with `unknown modifier "…"`. The bits are
`MOD_CTRL`..`MOD_GUI` (`src/gadget.rs:667-670`). Only the left-hand modifiers
are ever sent.

| Name(s) | Bit | HID usage | evtest |
|---|---|---|---|
| `ctrl`, `control` | 0x01 | 0xE0 LeftControl | KEY_LEFTCTRL (29) |
| `shift` | 0x02 | 0xE1 LeftShift | KEY_LEFTSHIFT (42) |
| `alt`, `option` | 0x04 | 0xE2 LeftAlt | KEY_LEFTALT (56) |
| `gui`, `meta`, `super`, `win`, `cmd` | 0x08 | 0xE3 LeftGUI | KEY_LEFTMETA (125) |

`press_key` ORs these onto the key's own modifier (`src/main.rs:625-628`). For
example `key="c", modifiers="ctrl+shift"` → modifier byte 0x03, usage 0x06:
KEY_LEFTCTRL, KEY_LEFTSHIFT, KEY_C down, then all three up 20 ms later.

### 4.3 Printable ASCII 0x20..0x7E (95 characters), plus `\n` and `\t`

From `ascii_to_usage`, `src/gadget.rs:673-718` (identical at
`48ab862:src/gadget.rs:387-432`). "Shift" means the report's modifier byte is
0x02 (Left Shift), so evtest shows KEY_LEFTSHIFT (42) around the key. All 97
characters have a mapping. Any other character (DEL 0x7F, control characters
other than `\n` / `\t`, anything non-ASCII) is skipped (`_ => None`), and only
the `typed N of M` count shows it.

| Char | ASCII | HID usage | Shift | evtest key | Code |
|---|---|---|---|---|---|
| (space) | 0x20 | 0x2C | – | KEY_SPACE | 57 |
| `!` | 0x21 | 0x1E | yes (0x02) | KEY_1 | 2 |
| `"` | 0x22 | 0x34 | yes (0x02) | KEY_APOSTROPHE | 40 |
| `#` | 0x23 | 0x20 | yes (0x02) | KEY_3 | 4 |
| `$` | 0x24 | 0x21 | yes (0x02) | KEY_4 | 5 |
| `%` | 0x25 | 0x22 | yes (0x02) | KEY_5 | 6 |
| `&` | 0x26 | 0x24 | yes (0x02) | KEY_7 | 8 |
| `'` | 0x27 | 0x34 | – | KEY_APOSTROPHE | 40 |
| `(` | 0x28 | 0x26 | yes (0x02) | KEY_9 | 10 |
| `)` | 0x29 | 0x27 | yes (0x02) | KEY_0 | 11 |
| `*` | 0x2A | 0x25 | yes (0x02) | KEY_8 | 9 |
| `+` | 0x2B | 0x2E | yes (0x02) | KEY_EQUAL | 13 |
| `,` | 0x2C | 0x36 | – | KEY_COMMA | 51 |
| `-` | 0x2D | 0x2D | – | KEY_MINUS | 12 |
| `.` | 0x2E | 0x37 | – | KEY_DOT | 52 |
| `/` | 0x2F | 0x38 | – | KEY_SLASH | 53 |
| `0` | 0x30 | 0x27 | – | KEY_0 | 11 |
| `1` | 0x31 | 0x1E | – | KEY_1 | 2 |
| `2` | 0x32 | 0x1F | – | KEY_2 | 3 |
| `3` | 0x33 | 0x20 | – | KEY_3 | 4 |
| `4` | 0x34 | 0x21 | – | KEY_4 | 5 |
| `5` | 0x35 | 0x22 | – | KEY_5 | 6 |
| `6` | 0x36 | 0x23 | – | KEY_6 | 7 |
| `7` | 0x37 | 0x24 | – | KEY_7 | 8 |
| `8` | 0x38 | 0x25 | – | KEY_8 | 9 |
| `9` | 0x39 | 0x26 | – | KEY_9 | 10 |
| `:` | 0x3A | 0x33 | yes (0x02) | KEY_SEMICOLON | 39 |
| `;` | 0x3B | 0x33 | – | KEY_SEMICOLON | 39 |
| `<` | 0x3C | 0x36 | yes (0x02) | KEY_COMMA | 51 |
| `=` | 0x3D | 0x2E | – | KEY_EQUAL | 13 |
| `>` | 0x3E | 0x37 | yes (0x02) | KEY_DOT | 52 |
| `?` | 0x3F | 0x38 | yes (0x02) | KEY_SLASH | 53 |
| `@` | 0x40 | 0x1F | yes (0x02) | KEY_2 | 3 |
| `A` | 0x41 | 0x04 | yes (0x02) | KEY_A | 30 |
| `B` | 0x42 | 0x05 | yes (0x02) | KEY_B | 48 |
| `C` | 0x43 | 0x06 | yes (0x02) | KEY_C | 46 |
| `D` | 0x44 | 0x07 | yes (0x02) | KEY_D | 32 |
| `E` | 0x45 | 0x08 | yes (0x02) | KEY_E | 18 |
| `F` | 0x46 | 0x09 | yes (0x02) | KEY_F | 33 |
| `G` | 0x47 | 0x0A | yes (0x02) | KEY_G | 34 |
| `H` | 0x48 | 0x0B | yes (0x02) | KEY_H | 35 |
| `I` | 0x49 | 0x0C | yes (0x02) | KEY_I | 23 |
| `J` | 0x4A | 0x0D | yes (0x02) | KEY_J | 36 |
| `K` | 0x4B | 0x0E | yes (0x02) | KEY_K | 37 |
| `L` | 0x4C | 0x0F | yes (0x02) | KEY_L | 38 |
| `M` | 0x4D | 0x10 | yes (0x02) | KEY_M | 50 |
| `N` | 0x4E | 0x11 | yes (0x02) | KEY_N | 49 |
| `O` | 0x4F | 0x12 | yes (0x02) | KEY_O | 24 |
| `P` | 0x50 | 0x13 | yes (0x02) | KEY_P | 25 |
| `Q` | 0x51 | 0x14 | yes (0x02) | KEY_Q | 16 |
| `R` | 0x52 | 0x15 | yes (0x02) | KEY_R | 19 |
| `S` | 0x53 | 0x16 | yes (0x02) | KEY_S | 31 |
| `T` | 0x54 | 0x17 | yes (0x02) | KEY_T | 20 |
| `U` | 0x55 | 0x18 | yes (0x02) | KEY_U | 22 |
| `V` | 0x56 | 0x19 | yes (0x02) | KEY_V | 47 |
| `W` | 0x57 | 0x1A | yes (0x02) | KEY_W | 17 |
| `X` | 0x58 | 0x1B | yes (0x02) | KEY_X | 45 |
| `Y` | 0x59 | 0x1C | yes (0x02) | KEY_Y | 21 |
| `Z` | 0x5A | 0x1D | yes (0x02) | KEY_Z | 44 |
| `[` | 0x5B | 0x2F | – | KEY_LEFTBRACE | 26 |
| `\` | 0x5C | 0x31 | – | KEY_BACKSLASH | 43 |
| `]` | 0x5D | 0x30 | – | KEY_RIGHTBRACE | 27 |
| `^` | 0x5E | 0x23 | yes (0x02) | KEY_6 | 7 |
| `_` | 0x5F | 0x2D | yes (0x02) | KEY_MINUS | 12 |
| `` ` `` | 0x60 | 0x35 | – | KEY_GRAVE | 41 |
| `a` | 0x61 | 0x04 | – | KEY_A | 30 |
| `b` | 0x62 | 0x05 | – | KEY_B | 48 |
| `c` | 0x63 | 0x06 | – | KEY_C | 46 |
| `d` | 0x64 | 0x07 | – | KEY_D | 32 |
| `e` | 0x65 | 0x08 | – | KEY_E | 18 |
| `f` | 0x66 | 0x09 | – | KEY_F | 33 |
| `g` | 0x67 | 0x0A | – | KEY_G | 34 |
| `h` | 0x68 | 0x0B | – | KEY_H | 35 |
| `i` | 0x69 | 0x0C | – | KEY_I | 23 |
| `j` | 0x6A | 0x0D | – | KEY_J | 36 |
| `k` | 0x6B | 0x0E | – | KEY_K | 37 |
| `l` | 0x6C | 0x0F | – | KEY_L | 38 |
| `m` | 0x6D | 0x10 | – | KEY_M | 50 |
| `n` | 0x6E | 0x11 | – | KEY_N | 49 |
| `o` | 0x6F | 0x12 | – | KEY_O | 24 |
| `p` | 0x70 | 0x13 | – | KEY_P | 25 |
| `q` | 0x71 | 0x14 | – | KEY_Q | 16 |
| `r` | 0x72 | 0x15 | – | KEY_R | 19 |
| `s` | 0x73 | 0x16 | – | KEY_S | 31 |
| `t` | 0x74 | 0x17 | – | KEY_T | 20 |
| `u` | 0x75 | 0x18 | – | KEY_U | 22 |
| `v` | 0x76 | 0x19 | – | KEY_V | 47 |
| `w` | 0x77 | 0x1A | – | KEY_W | 17 |
| `x` | 0x78 | 0x1B | – | KEY_X | 45 |
| `y` | 0x79 | 0x1C | – | KEY_Y | 21 |
| `z` | 0x7A | 0x1D | – | KEY_Z | 44 |
| `{` | 0x7B | 0x2F | yes (0x02) | KEY_LEFTBRACE | 26 |
| `\|` | 0x7C | 0x31 | yes (0x02) | KEY_BACKSLASH | 43 |
| `}` | 0x7D | 0x30 | yes (0x02) | KEY_RIGHTBRACE | 27 |
| `~` | 0x7E | 0x35 | yes (0x02) | KEY_GRAVE | 41 |
| `\n` (Enter) | 0x0A | 0x28 | – | KEY_ENTER | 28 |
| `\t` (Tab) | 0x09 | 0x2B | – | KEY_TAB | 15 |

### 4.4 Named keys (`key_name_to_usage`, `src/gadget.rs:723-758`)

The name is trimmed and **lowercased** first (`src/gadget.rs:724`). A name
that is not in the table and is a single character goes through
`ascii_to_usage` **after** lowercasing. So `key="a"` and `key="A"` both send
an unshifted `a` (0x04, modifiers 0x00): an upper-case letter needs
`modifiers="shift"`. Symbols keep their own Shift: `key="+"` sends 0x2E with
modifiers 0x02, `key="?"` sends 0x38 with 0x02. `f0`, `f13` and above, and
any other multi-character name fail with `unknown key "…"`
(`src/main.rs:623-624`).

| Name | HID usage | evtest key | Code |
|---|---|---|---|
| `enter`, `return` | 0x28 | KEY_ENTER | 28 |
| `esc`, `escape` | 0x29 | KEY_ESC | 1 |
| `backspace` | 0x2A | KEY_BACKSPACE | 14 |
| `tab` | 0x2B | KEY_TAB | 15 |
| `space` | 0x2C | KEY_SPACE | 57 |
| `capslock` | 0x39 | KEY_CAPSLOCK | 58 |
| `printscreen` | 0x46 | KEY_SYSRQ (evtest prints `KEY_SYSRQ`; not KEY_PRINT 210) | 99 |
| `insert` | 0x49 | KEY_INSERT | 110 |
| `home` | 0x4A | KEY_HOME | 102 |
| `pageup` | 0x4B | KEY_PAGEUP | 104 |
| `delete`, `del` | 0x4C | KEY_DELETE | 111 |
| `end` | 0x4D | KEY_END | 107 |
| `pagedown` | 0x4E | KEY_PAGEDOWN | 109 |
| `right` | 0x4F | KEY_RIGHT | 106 |
| `left` | 0x50 | KEY_LEFT | 105 |
| `down` | 0x51 | KEY_DOWN | 108 |
| `up` | 0x52 | KEY_UP | 103 |
| `f1` … `f10` | 0x3A … 0x43 (`0x3A + n − 1`, `src/gadget.rs:744-748`) | KEY_F1 … KEY_F10 | 59 … 68 |
| `f11` | 0x44 | KEY_F11 | 87 |
| `f12` | 0x45 | KEY_F12 | 88 |
| one character | as §4.3, after lowercasing | as §4.3 | |

`capslock` toggles the host's Caps Lock state. If the session presses it,
it must press it a second time to restore the AM62P.
[hid-keycode-map.md](pi-gadget-check/hid-keycode-map.md) has the same
mapping with the kernel source references.

## 5. Observations (board session)

Everything below is for the board session to fill in. Record the commands,
raw output and screenshots. Mark anything not run in §5.10. Every deviation
from §1–§4 goes to §5.11 as a handoff with a failing-test sketch.

### 5.1 Host descriptors (lsusb -v, dmesg)

_To fill in: `lsusb` and `lsusb -v -d 1d6b:0104` (device, configuration,
both interfaces, endpoints) on verdin-am62p, the enumeration lines from
`dmesg`, `cat /proc/bus/input/devices`, and the `udevadm info -q property`
ID_INPUT_* lines of both new event devices. Compare with §2.1, §2.3 and
§1.3. If the device is not on the bus (as in part 1), record that, and check
the Pi's `/sys/class/udc/20980000.usb/state` read-only._

### 5.2 HID report descriptors as read

_To fill in: both report descriptors byte for byte as the host read them
(`/sys/bus/hid/devices/*:1D6B:0104.*/report_descriptor` with `od -An -tx1`,
or `lsusb -v` as root if available) and their lengths. Compare with §2.2:
touch 45 bytes with no In Range and no contact usages; keyboard 63 bytes._

### 5.3 Touch: corners and centre

_To fill in: the take_screenshot reply (WxH, corners), then a tap at
(0,0), (W,0), (0,H), (W,H) and (W/2,H/2). For each, the tool's
`digitizer (X, Y)` and evtest's ABS_X/ABS_Y. Expected per §3.2: (0,0),
(32767,0), (0,32767), (32767,32767), (16384,16384). Also where the AM62P
registered the touch (§5.8)._

### 5.4 Touch: tap

_To fill in: one tap with the default hold_ms and one with hold_ms=800. The
evtest sequence: BTN_TOUCH 1 → 0, nothing in between, time between them
≈ hold_ms, no BTN_TOOL_FINGER and no ABS_MT_*. The reply text._

### 5.5 Touch: swipe

_To fill in: one swipe with the default duration_ms (and optionally 1000).
The number of reports, the interval, a straight monotonic path from `from`
to `to`, BTN_TOUCH 1 throughout (§3.3 table: 20 reports at ≈ 16.7 ms for the
default). The reply text. Whether the AM62P dragged or scrolled continuously._

### 5.6 Keyboard: type_text

_To fill in: the text sent (all 95 printable characters, in pieces if
needed, plus `\n` and `\t` only where the focused widget can take them
safely), the `typed N of M` reply, and the evtest key events compared row
by row with §4.3, including KEY_LEFTSHIFT for every "yes" row and only for
those. The timing between press and release (≈ 12 ms)._

### 5.7 Keyboard: press_key and modifiers

_To fill in: every named key of §4.4 that is harmless on the demo (or all of
them if evtest is grabbing the device, so nothing reaches the UI), `key="A"`
(expected: no Shift), and the modifier combinations `ctrl`, `shift`, `alt`,
`gui`, `ctrl+shift`, with their replies (`modifiers 0x..`) and the evtest
events compared with §4.2 and §4.4._

### 5.8 LCD effect (take_screenshot region=[1300,950,4050,2592])

_To fill in: before, during and after screenshots of the AM62P LCD with
`region=[1300,950,4050,2592]`: where the corner and centre taps landed on the
display, what the swipe and type_text did. Note the parts the camera cannot
see (the bottom-right corner of the LCD lies below the frame,
pi-board-check.md:67)._

### 5.9 Restore proof

_To fill in: the AM62P demo screen back as it was (a final screenshot next to
the first), Caps Lock off; on the unit, `sha256sum /usr/local/bin/tailvision`
still `fdc5edf60aa100c54a4ac334714285c34be6946af0c2483c265b1dfdfabdf63e`, the
same MainPID, `NRestarts=0`; no file, binary or config changed on either
device; every evtest/libinput process the session started has stopped._

### 5.10 Not run

_To fill in: every check of the plan that was not run, and why._

### 5.11 Handoffs

_To fill in: each confirmed fault with what was sent, what the host saw, what
§1–§4 expected, and a failing-test sketch (for example a test in
`src/gadget/sequence_tests.rs` or the `tests` module of `src/gadget.rs`
that fails the same way). Deviations that turned out to be rig noise go here
too, marked as such._
