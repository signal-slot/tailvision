# Pi gadget check: touch screen and keyboard of the Oct-18 binary, seen by the AM62P

> **What this tests.** The binary installed on `tailvision-am62p` on
> 2026-10-18 01:59: `/usr/local/bin/tailvision`, 5 377 608 bytes, `tailvision 0.1.0`,
> sha256 `fdc5edf60aa100c54a4ac334714285c34be6946af0c2483c265b1dfdfabdf63e`
> (`fdc5edf6…`). It is **not** the tip of `main` (`b1dd22d`). Nothing here says
> how `b1dd22d` behaves on hardware; section 3 only compares the two sources.

Status of this file: sections 1–6 are the host-only preparation (item
`gadget-expect`, plan #534): every "expected" value there comes from reading the
source with `git show <commit>:src/…`. Sections 7–10 and the device-found
Handoffs were filled in by the device session (item `gadget-run`) on
2026-12-17 01:13–01:32 JST (2026-12-16 16:13–16:32 UTC).

**Device result in one paragraph.** No HID event reached the AM62P. Every one of
the 42 gadget calls (30 `tap`/`swipe`, 12 `type_text`/`press_key`) failed **on the
Pi**, before the first report left it:
`write /dev/hidg0 (is the USB cable plugged into a host?): Resource temporarily unavailable (os error 11)`
(`/dev/hidg1` for the keyboard). The AM62P has no tailvision USB device: `lsusb`
shows only its root hub and its on-board Microchip USB2744 hub; `/proc/bus/input/devices`
shows `gpio-keys`, `tps65219-pwrbutton` and `ilitek_ts`; `/sys/bus/hid/devices` is
empty. An `evtest` on all three input nodes, `dmesg -w` and a 5 s USB/HID poll
ran from 16:20:22 to 16:32:07 UTC and recorded **0 input events, 0 new
USB or HID devices, 0 USB kernel lines**. So the received columns of
sections 8 and 9 are "none", the pixel error cannot be measured, and the
descriptor comparison on the host was not possible. The Pi's own logs say the
gadget's last enumeration was on 2026-12-14 17:28:25 JST (`dwc2 … new address 11`),
2.3 days before this run. The AM62P booted 2026-12-17 00:21:31 JST without
leaving any trace on the Pi's side. The Pi's USB port therefore does not
look connected to a host port of this AM62P (section 10). The Pi and the AM62P were left
exactly as found (section 7).

Contents: 1 Source of the binary · 2 Method · 3 Descriptors, old vs main ·
4 MCP tools (old) · 5 Mapping chain and expected digitizer values · 6 Keyboard
expectations · 7 State before/after · 8 Results: touch · 9 Results: keyboard ·
10 Lost or stuck events · Handoffs

## 1. Which source built the Oct-18 binary

Evidence:

| Fact | Source |
|---|---|
| Binary mtime `Oct 18 01:59`, no year in `ls`; the unit's clock runs JST (`systemctl` shows `JST`) | `docs/pi-board-check.md` §1 |
| `take_screenshot` with `screen=2` and `region=[…]` works on it | `docs/pi-board-check.md` §3 |
| `region` (`ShotParams.region`) first exists in `63de719` ("Several screens in view"); not in `41b510c`, not in `6891ad8` | `git show <c>:src/main.rs` |
| `--help` of the new build adds `--csi-still`, `--csi-hang-limit-s`, `--usb-console`, `--usb-console-file`; the installed one has none of them | `docs/pi-board-check.md` §2 |
| `--csi-hang-limit-s` first appears in `ad13a43` (2026-10-29), `--usb-console` still later | `git log -S` |
| `src/` is byte-identical between `63de719` and `48ab862` (the last commit dated 10-18); the next commit that changes `src/` is `ad13a43` | `git diff 63de719 48ab862 -- src` is empty; `git log 63de719..ad13a43 -- src` |

Commit times (JST): `41b510c` 10-17 12:27:55, `6891ad8` 10-18 04:02:11, `63de719`
10-18 04:02:12, then `6aa3e02`, `d82e297`, `48ab862` all 04:05:12 (docs, image and
deploy scripts, no `src/`).

**Conclusion: the installed binary was built from the tree of `63de719`
(`Several screens in view…`), equivalently `48ab862`, because their `src/` is the same.**
It contains `6891ad8` and `41b510c` (both are ancestors), and no later source change.

How sure: high for "`63de719`'s `src/`, before `ad13a43`" (two independent
facts: `region=` works, `--csi-hang-limit-s` is absent). Not provable: the
exact commit hash, and that the build tree was clean. One oddity: the binary's
mtime (01:59 JST) is *earlier* than every commit stamped 04:02–04:05 on the same
day. The three 04:02/04:05 commits carry identical author and commit times
down to the second, so their dates look rewritten (rebase or batch commit) and
cannot be compared with the mtime. The binary probably came from the same work
before it was committed. If the unit's clock were UTC instead, the mtime would be
10:59 JST, after all of them; this gives the same conclusion. The doc uses
**`63de719`** as "the old source" everywhere below. Verification at the device
(optional, read-only): `strings /usr/local/bin/tailvision | grep -c 'csi-hang-limit'`
should print 0.

## 2. Method

Units: `tailvision-am62p` (Pi Zero W, MCP server, camera, USB gadget
`hid.touch` + `hid.keyboard`) and `verdin-am62p` (the USB host that sees the gadget
and shows the Slint demo on its LCD, which the Pi camera looks at).
Constraints: no `sudo` on the Pi, so no swap and no restart; on the AM62P read and
observe only.

1. Before anything: record state (section 7).
2. On the AM62P, read-only: `lsusb -v` for the gadget (VID:PID expected
   `1d6b:0104`, manufacturer `Signal Slot Inc.`, product `tailvision`, two HID
   interfaces: touch with bInterfaceSubClass 0 / protocol 0, keyboard with 1 / 1);
   `/proc/bus/input/devices`; the report descriptors at
   `/sys/bus/hid/devices/*/report_descriptor` (hex-dump and compare with section 3);
   which driver is bound (`/sys/bus/hid/devices/*/driver`).
3. Start `evtest` (or read `/dev/input/eventN` with timestamps) on the touch node and on the
   keyboard node, one file per action, or mark the actions in the log with a wait of
   at least 2 s between them.
4. Drive the MCP server of the Pi (tailnet, same way as `docs/pi-board-check.md`):
   `take_screenshot` (screen=2 or region) → `tap` / `swipe` / `type_text` / `press_key` →
   `take_screenshot` again. A screenshot takes ≈ 30 s on the Zero W, so the
   plan is: one screenshot per screen variant, then all taps of that variant, then
   an after-screenshot.
5. For each action fill in the tables in sections 8 and 9: raw events (value,
   timestamp), and the screenshot file names before and after.
6. Put the demo back on its start screen, then record state (section 7).

Reading the numbers:

* *Digitizer error* = received ABS value − expected digitizer value (units of 1/32767
  of the axis). Expected to be 0, or within the kernel's fuzz (see section 3.3).
* *Panel px* = `d / 32767 × W` for X and `d / 32767 × H` for Y, W×H being the AM62P
  panel resolution (from `modetest`, `/sys/class/drm/*/modes` or the demo; read-only).
  This is the same convention the tool uses (`u = x / screenshot_width`). Whether
  the host uses `W` or `W−1` changes the result by less than 1 px; say which was used.
* *Mapping error px* = received panel px − the panel px of the thing the target pixel
  shows. For region this is the straight comparison with the expected panel px of
  section 5. For screen=2 see 5.4: the tool's "expected" and the feature under the
  point are different places on purpose, and both are to be reported.

## 3. Descriptors and code paths, old (`63de719`) vs main (`b1dd22d`)

### 3.1 Result in one paragraph

The two HID report descriptors, report lengths, subclass/protocol values, the
5-byte touch report, the 8-byte keyboard report, `tap`, `swipe`, `key`,
`type_text`, `ascii_to_usage`, `key_name_to_usage`, `parse_modifiers`, and the four
MCP tool parameter structs are **byte-identical** between `63de719` and `b1dd22d`
(checked by `diff` of the extracted code). Differences are around them, listed in 3.4.
So an end-to-end result for the old binary applies to the HID behaviour of main as far
as these functions go, but this file claims nothing about main's behaviour on hardware.

### 3.2 Touch descriptor, byte by byte (45 bytes)

| Bytes | Item | Meaning |
|---|---|---|
| `05 0D` | Usage Page | Digitizers |
| `09 04` | Usage | Touch Screen |
| `A1 01` | Collection | Application |
| `09 22` | Usage | Finger |
| `A1 02` | Collection | Logical |
| `09 42` | Usage | Tip Switch |
| `15 00` | Logical Min | 0 (global; stays 0 for X and Y) |
| `25 01` | Logical Max | 1 |
| `75 01` | Report Size | 1 bit |
| `95 01` | Report Count | 1 |
| `81 02` | Input | Data, Variable, Absolute: **bit 0 of byte 0 = tip switch** |
| `95 07` | Report Count | 7 |
| `81 03` | Input | Constant: bits 1–7 of byte 0 are padding |
| `05 01` | Usage Page | Generic Desktop |
| `09 30` | Usage | X |
| `26 FF 7F` | Logical Max | 0x7FFF = 32767 (global; applies to Y too) |
| `75 10` | Report Size | 16 bits |
| `95 01` | Report Count | 1 |
| `81 02` | Input | **bytes 1–2 = X, little endian** |
| `09 31` | Usage | Y |
| `81 02` | Input | **bytes 3–4 = Y, little endian** |
| `C0` `C0` | End Collection ×2 | |

Report length 5, **no Report ID**, no Physical Min/Max, no Unit (so no resolution),
no In Range, no Contact Identifier, no Contact Count, no Win-8 certification blob
(usage page 0xFF00, usage 0xC5). One finger only. The unit writes
`protocol=0`, `subclass=0`, `report_length=5` into configfs. The gadget code builds
the report as `[tip, xl, xh, yl, yh]` with `x.min(32767)`.

### 3.3 Linux events the AM62P kernel should produce

Expectation (from kernel behaviour, **not yet seen**; the device item confirms or
corrects it):

* The descriptor has no `0xFF0000C5` blob, so `hid_scan_report` does not put it
  in the multitouch group: **hid-generic** (via hid-input) binds, **not**
  hid-multitouch. Check `/sys/bus/hid/devices/0003:1D6B:0104.000X/driver`
  → `hid-generic`.
* Touch node: `EV_ABS ABS_X` and `ABS_Y`, range 0..32767; `EV_KEY BTN_TOUCH`
  (Tip Switch). **No** `ABS_MT_POSITION_X/Y`, **no** `ABS_MT_TRACKING_ID`,
  **no** `BTN_TOOL_FINGER`. `INPUT_PROP_DIRECT` set (Touch Screen application).
  Possibly `EV_MSC MSC_SCAN` lines next to the key event.
* hid-input sets fuzz = range>>8 = 127 and flat = range>>4 = 2047 on such an
  axis (to be read from `evtest`'s header). The input core's defuzz
  filter then suppresses an ABS change smaller than fuzz/2 against the previous value and
  averages changes between fuzz/2 and fuzz. So a tap within ~±127 units of the
  previous position can read back slightly different (or as no ABS event at all).
  Take this into account in the error column (127 units ≈ 0.4 % of an axis ≈ 7 px on a
  1920-wide panel). Order taps so that consecutive points are far apart, or note it
  when a value is "missing".
* A tap: report 1 (tip=1, X, Y) → `ABS_X`, `ABS_Y`, `BTN_TOUCH 1`, `SYN_REPORT`; report 2 (tip=0,
  same X/Y) → `BTN_TOUCH 0`, `SYN_REPORT` (ABS unchanged, so not repeated).
  Down-to-up time ≈ `hold_ms` (default 60 ms) plus USB polling.
* A swipe: one down report, `steps = clamp(duration_ms / 16, 4, 120)` move reports
  (18 for 300 ms), 30 ms pause, one up report: about `steps + 2` reports in total, with `BTN_TOUCH` staying
  1 all the time between the first and the last.

Keyboard node (descriptor below is the standard boot keyboard): **hid-generic**
→ `EV_KEY` events with `KEY_*` codes, `EV_MSC MSC_SCAN` with the HID usage
(`0x700xx`) before each, `EV_LED` for lock LEDs; value 1 on press, 0 on release.

### 3.4 Keyboard descriptor, byte by byte (63 bytes)

`05 01` Usage Page Generic Desktop · `09 06` Keyboard · `A1 01` Application ·
`05 07` Usage Page Keyboard · `19 E0` / `29 E7` Usage Min/Max 0xE0..0xE7 (the 8 modifier keys) ·
`15 00` / `25 01` Logical 0..1 · `75 01` size 1 · `95 08` count 8 · `81 02` Input Data,Var,Abs
(**byte 0 = modifier bits**) · `95 01` `75 08` `81 03` Input Const (**byte 1 reserved**) ·
`95 05` `75 01` `05 08` (LEDs) `19 01` `29 05` `91 02` Output Data,Var,Abs (5 LED bits)
· `95 01` `75 03` `91 03` Output Const (3 padding bits) · `95 06` `75 08` `15 00`
`25 65` `05 07` `19 00` `29 65` `81 00` Input Data,Array (**bytes 2–7 = up to 6 key
usages, 0..0x65**) · `C0`.

Report length 8, no Report ID. `protocol=1`, `subclass=1` (boot keyboard).
Modifier bits: 0 LeftCtrl (`KEY_LEFTCTRL` 29), 1 LeftShift (42), 2 LeftAlt (56),
3 LeftGUI (`KEY_LEFTMETA` 125); bits 4–7 (right-hand modifiers) are in the descriptor
but the tool cannot set them. Usages above 0x65 are outside the descriptor's range
(no keypad extras, no 0xE0+ in the key array).

### 3.5 Every difference, old → main

| Area | `63de719` (old) | `b1dd22d` (main) | Effect on this test |
|---|---|---|---|
| Touch and keyboard report descriptors, lengths, subclass/protocol | as above | identical | none |
| `tap`, `swipe`, `key`, `type_text`, `touch_report`, `key_report`, `send` | as above | identical | none |
| `ascii_to_usage`, `key_name_to_usage`, `parse_modifiers`, MOD_* | as above | identical | none |
| MCP `TapParams`, `SwipeParams`, `TextParams`, `KeyParams`, `point()`, tool bodies | as in section 4 | identical | none |
| `screenshot_to_screen`, `frame_to_screen` | as in section 5 | identical (main adds tests) | none |
| `to_digitizer` | `round(u·32767)` of each argument | each axis `clamp(0,1)` first, then the same, NaN → 0 | none for the tool: both callers already clamp to 0..1 and reject NaN |
| `Gadget::setup` signature | `setup(product, serial, usb_ethernet: bool)` | `setup(product, serial, Extra { ethernet, console })` | main can add a CDC ACM console function (`--usb-console`); old has at most ECM. Old gadget: 2 HID interfaces (3 with ECM, off here) |
| Gadget build | inlined in `setup` | `build()` / `build_or_clean()`, `teardown()`, `is_complete()`; half-built tree is rebuilt, failed fresh build is removed | irrelevant while the gadget exists; main would repair a half-built one, old would not |
| Descriptor refresh over an existing gadget | unbind → unlink → write `report_length`/`report_desc` → relink → rebind (present in old too) | same | none |
| UDC | `modprobe dwc2`, first entry of `/sys/class/udc` | same, plus LicheeRV Nano role switch `/proc/cviusb/otg_role` | none on the Pi |
| Config string | `touch + keyboard` (+ ` + ethernet`) | `touch + keyboard` (+ ethernet, + console) | none |
| IDs | VID `1d6b` PID `0104`, bcdDevice 0100, bcdUSB 0200, MaxPower 500, manufacturer `Signal Slot Inc.`, product `tailvision` | same | none |
| Shutdown | ctrl-c only | SIGTERM/ctrl-c via `select!` | not tested (no restart) |

## 4. MCP tools of the old binary (`63de719`, `src/main.rs`)

Tool list: `take_screenshot`, `capture_debug`, `calibrate_camera`, `list_formats`, `tap`,
`swipe`, `type_text`, `press_key`.

| Tool | Arguments (JSON names; `?` = optional) |
|---|---|
| `take_screenshot` | `raw?`, `reuse_detection?`, `screen?` (u32, number from `capture_debug`, 1 = leftmost), `region?` ([x0,y0,x1,y1] in `capture_debug` frame pixels), `manual_corners?`, `output_width?`, `output_height?`, `margin_ratio?` (−0.5..0.5, default 0), `rotation_degrees?` (default 0), `flip_horizontal?`, `flip_vertical?`, `min_area_ratio?` (0.05), `width?`+`height?`, `skip_frames?` (10), `quality?` (85) |
| `tap` | `x`, `y` (f32, pixels of the **last** `take_screenshot` image), `frame_coords?` (bool: pixels of the `capture_debug` frame instead), **`hold_ms?`** (default 60, max 10 000; "use 800+ for a long press") |
| `swipe` | `x1`, `y1`, `x2`, `y2`, `frame_coords?`, **`duration_ms?`** (default 300, clamped 50..10 000) |
| `type_text` | `text` (printable ASCII; `\n` Enter, `\t` Tab; anything else skipped; the reply says `typed N of M characters`) |
| `press_key` | `key` (one character, or `enter`, `return`, `esc`, `escape`, `tab`, `backspace`, `space`, `up`, `down`, `left`, `right`, `home`, `end`, `pageup`, `pagedown`, `delete`, `del`, `insert`, `capslock`, `printscreen`, `f1`..`f12`), `modifiers?` (`ctrl`/`control`, `shift`, `alt`/`option`, `gui`/`meta`/`super`/`win`/`cmd`, joined with `+`) |

There is **no separate long-press tool**: a long press is `tap` with `hold_ms`. There
is no multi-touch, no key-down/key-up pair, no way to press a modifier alone. The tool
reply for `tap` is `tapped (x, y) → digitizer (X, Y), held N ms`; **this printed
digitizer pair is a direct record of what the unit sent** and goes into the table.
`swipe` replies `swiped (X1, Y1) → (X2, Y2) over N ms`, `press_key` replies
`pressed <key> (modifiers 0xNN)`.

`tap`/`swipe` fail with "call take_screenshot first" when no screenshot was taken since
the service start, and with "is outside the WxH screenshot" when a point lies outside
the last image. Screenshot numbering and detection were unstable in
`docs/pi-board-check.md` (§3, "Screen numbering"): after every `take_screenshot`,
note the returned size and the `screen N of M` text.

## 5. Mapping chain

### 5.1 Formula

For a pixel (x, y) of the last screenshot of size `ow × oh` (rotation 0, no flips,
which is the default and what the test uses):

1. `screenshot_to_screen`: rejects x∉[0,ow] or y∉[0,oh] (and NaN); with rotation 0 and no flips
   `u = x / ow`, `v = y / oh`, clamped to [0,1]. (Rotation 90/180/270 and flips are undone
   first; not used here.) **The detected corners are not used on this path**; they matter
   only for the image itself and for `frame_coords=true` (`frame_to_screen`, a homography
   from the four corners to the unit square, tolerance 2 % outside the quad, then
   clamped).
2. `to_digitizer`: `X = round(u · 32767)`, `Y = round(v · 32767)` (f32, ties away from zero,
   so u = 0.5 gives 16384, not 16383).
3. The unit sends `[tip, X lo, X hi, Y lo, Y hi]`.
4. Host: panel px `= X / 32767 · W`, `Y / 32767 · H`.

So **the digitizer value is a pure function of (x/ow, y/oh)**. Detection quality changes
*which point of the real display the image pixel is*, not the number sent. Also: the
whole 0..32767 range is mapped onto the **whole display** of the device, whatever the
screenshot shows (the old code and its tool text say "scaled to that device's whole
display").

### 5.2 Why test points are inset by 2 %

* Exact edges (u or v equal 0 or 1) give exactly 0 and 32767. That is correct and is
  tested as an extra, but a tap there is a poor accuracy test: the quad found by the
  camera is a few px off, a point on the border may fall outside the true panel (and
  `frame_coords` would clamp it; screenshot pixels are clamped too), and a touch exactly at the
  edge of the digitizer range gets clamped or ignored by some UI toolkits.
* A 2 % inset (0.02, 0.98) gives X = 655 and 32112, away from the clamp by 655 units
  (≈ 38 px on 1920) so the result is read as inside, and still near the edge.
* 98 %, not 100 %, for `region` also because its bottom-right corner is cut off
  (section 5.4).

### 5.3 Expected digitizer values

Test screenshot size: both variants are taken with a fixed
`output_width=1000, output_height=600` so that the arguments are round numbers (the
picture is stretched if the detected aspect differs; the mapping is unaffected, and
only the fraction matters). If the device item prefers the detected size, use
`x = u · ow`, `y = v · oh` with the size from the reply and the same fractions.
**After each screenshot, check the returned size really is 1000×600**; if not, recompute
x and y from the fractions.

| ID | Point | u | v | tap `x`, `y` (1000×600) | Digitizer X | Digitizer Y | Expected panel px |
|---|---|---|---|---|---|---|---|
| P1 | top-left (2 %) | 0.02 | 0.02 | 20, 12 | 655 | 655 | 0.02·W, 0.02·H |
| P2 | top-centre | 0.50 | 0.02 | 500, 12 | 16384 | 655 | 0.5·W, 0.02·H |
| P3 | top-right (2 %) | 0.98 | 0.02 | 980, 12 | 32112 | 655 | 0.98·W, 0.02·H |
| P4 | left-centre | 0.02 | 0.50 | 20, 300 | 655 | 16384 | 0.02·W, 0.5·H |
| P5 | **centre** | 0.50 | 0.50 | 500, 300 | 16384 | 16384 | 0.5·W, 0.5·H |
| P6 | right-centre | 0.98 | 0.50 | 980, 300 | 32112 | 16384 | 0.98·W, 0.5·H |
| P7 | bottom-left (2 %) | 0.02 | 0.98 | 20, 588 | 655 | 32112 | 0.02·W, 0.98·H |
| P8 | bottom-centre | 0.50 | 0.98 | 500, 588 | 16384 | 32112 | 0.5·W, 0.98·H |
| P9 | bottom-right (2 %) | 0.98 | 0.98 | 980, 588 | 32112 | 32112 | 0.98·W, 0.98·H |
| E1 | exact top-left | 0 | 0 | 0, 0 | 0 | 0 | 0, 0 |
| E2 | exact top-right | 1 | 0 | 1000, 0 | 32767 | 0 | W, 0 |
| E3 | exact bottom-left | 0 | 1 | 0, 600 | 0 | 32767 | 0, H |
| E4 | exact bottom-right | 1 | 1 | 1000, 600 | 32767 | 32767 | W, H |

(0.02·32767 = 655.34 → 655; 0.98·32767 = 32111.66 → 32112; 0.5·32767 = 16383.5 → 16384.)
The panel resolution `W × H` is **1024 × 600** (device item, section 7); the "expected panel px" column
of the result tables is `X/32767·W`, `Y/32767·H` computed with it. Pixel values for
the 2 % points: X 655 → 20.5, 16384 → 512.0, 32112 → 1003.5; Y 655 → 12.0,
16384 → 300.0, 32112 → 588.0 (with `W−1`/`H−1` instead: 20.4 / 511.5 / 1002.5 and
12.0 / 299.5 / 587.2, under 1 px difference).

Swipe and long-press expectations (same fractions, 1000×600 image):

| ID | Action | MCP args | Expected digitizer path |
|---|---|---|---|
| W1 | horizontal swipe, left → right, through the centre | `{"x1":200,"y1":300,"x2":800,"y2":300,"duration_ms":300}` | start (6553, 16384), 18 move reports with X rising linearly, Y = 16384 constant, end (26214, 16384); `BTN_TOUCH` 1 throughout, then 0 |
| W2 | vertical swipe, bottom → top | `{"x1":500,"y1":480,"x2":500,"y2":120,"duration_ms":300}` | start (16384, 26214), Y falling to 6553, X = 16384 |
| L1 | long press at the centre | `tap` `{"x":500,"y":300,"hold_ms":1000}` | (16384, 16384), `BTN_TOUCH` 1 for ≈ 1000 ms (measure from event timestamps), then 0 |
| T0 | default tap at the centre | `tap` `{"x":500,"y":300}` | (16384, 16384), `BTN_TOUCH` 1 for ≈ 60 ms |

(0.2·32767 = 6553.4 → 6553; 0.8·32767 = 26213.6 → 26214; 0.8·600 = 480, 0.2·600 = 120.)
Pick swipes and long press only on a start screen where a drag / long press cannot
change anything lasting; tell the device item to check the demo first (see section 7).

### 5.4 Screens: `screen=2` and `region=[1300,950,4050,2592]`

Both are taken as: `take_screenshot {"screen":2,"output_width":1000,"output_height":600}`
and `take_screenshot {"region":[1300,950,4050,2592],"output_width":1000,"output_height":600}`.

* **`region=[1300,950,4050,2592]`**: from `docs/pi-board-check.md` this is the whole
  AM62P LCD (frame corners TL (1598,1044), TR (3960,1109), BR (3764,2836), BL (1437,2204)).
  So the screenshot's (u, v) ≈ the panel's (u, v) and **expected panel px =
  `u·W`, `v·H`, directly comparable with the received ones**. Caveat: the detected
  BR corner lies at y = 2836, below the 2592-pixel frame, so the bottom-right corner
  of the picture is extrapolated and the bottom edge (P7–P9, E3, E4) is less reliable
  than the top. The 98 % row is in the picture but part of it comes from outside
  the camera frame; note it when the bottom points have a larger error. The same
  survey saw corners shift by up to ~10 px between calls and screen numbering change.
* **`screen=2`**: this crop is only the bright "Pixelate" card on the right half
  of the LCD (TL (2933,1076), TR (3909,1103), BR (3880,1950), BL (2846,1798),
  roughly u ≈ 0.56..0.98 and v ≈ 0..0.6 of the whole LCD, to be measured). The
  unit does not know that: it scales the screenshot pixel to the **whole**
  display (5.1). So for the same fractions, **the digitizer values are identical to
  the table in 5.3, but the touch lands at `u·W`, not on the card**: a tap at the
  card's centre (500, 300) arrives at the middle of the LCD (probably the left edge of
  the card or off it), not at the card's centre. For `screen=2` report two numbers
  per row: (a) the tool-expected panel px (`u·W`, `v·H`, which checks gadget
  and mapping arithmetic) and (b) the panel px of the point on the card the
  screenshot pixel shows (from the AM62P's real geometry; this is the
  *mapping error* a user of `screen=2` sees). A large (b) is a code fault
  (Handoffs, H1), not a failure of the device item.
* Do not use `reuse_detection` between the two variants: it keeps the previous corners.

## 6. Keyboard expectations

Report layout: `[modifier byte, 0, key1, 0, 0, 0, 0, 0]`. For each character the unit
sends press (modifier + usage) then, 12 ms later, release (all zero), then waits 12 ms
(`type_text`); `press_key` sends press, waits 20 ms, release. A modifier travels in the
same report as the key (no separate modifier press first).

### 6.1 `type_text` `{"text":"Hello, World! 123 ~"}`

Expected reply: `typed 19 of 19 characters`. Expected 19 press/release pairs; the
shifted ones (H, W, !, ~) have `KEY_LEFTSHIFT` (42) pressed with the key.

| # | Char | Modifier byte | HID usage | Linux `KEY_*` (code) | Shift |
|---|---|---|---|---|---|
| 1 | `H` | 0x02 | 0x0B | `KEY_H` (35) | yes |
| 2 | `e` | 0x00 | 0x08 | `KEY_E` (18) | |
| 3 | `l` | 0x00 | 0x0F | `KEY_L` (38) | |
| 4 | `l` | 0x00 | 0x0F | `KEY_L` (38) | |
| 5 | `o` | 0x00 | 0x12 | `KEY_O` (24) | |
| 6 | `,` | 0x00 | 0x36 | `KEY_COMMA` (51) | |
| 7 | ` ` | 0x00 | 0x2C | `KEY_SPACE` (57) | |
| 8 | `W` | 0x02 | 0x1A | `KEY_W` (17) | yes |
| 9 | `o` | 0x00 | 0x12 | `KEY_O` (24) | |
| 10 | `r` | 0x00 | 0x15 | `KEY_R` (19) | |
| 11 | `l` | 0x00 | 0x0F | `KEY_L` (38) | |
| 12 | `d` | 0x00 | 0x07 | `KEY_D` (32) | |
| 13 | `!` | 0x02 | 0x1E | `KEY_1` (2) | yes |
| 14 | ` ` | 0x00 | 0x2C | `KEY_SPACE` (57) | |
| 15 | `1` | 0x00 | 0x1E | `KEY_1` (2) | |
| 16 | `2` | 0x00 | 0x1F | `KEY_2` (3) | |
| 17 | `3` | 0x00 | 0x20 | `KEY_3` (4) | |
| 18 | ` ` | 0x00 | 0x2C | `KEY_SPACE` (57) | |
| 19 | `~` | 0x02 | 0x35 | `KEY_GRAVE` (41) | yes |

What the device should show if a text field has focus (US layout):
`Hello, World! 123 ~`. The demo's start page ("Shader Effects") shows no text field (device item); the
raw events do not need one. If the demo cannot take text, the check is on the
events only.

### 6.2 Special keys: `press_key`

| ID | MCP args | Modifier byte | HID usage | Linux key (code) |
|---|---|---|---|---|
| K1 | `{"key":"enter"}` | 0x00 | 0x28 | `KEY_ENTER` (28) |
| K2 | `{"key":"backspace"}` | 0x00 | 0x2A | `KEY_BACKSPACE` (14) |
| K3 | `{"key":"tab"}` | 0x00 | 0x2B | `KEY_TAB` (15) |
| K4 | `{"key":"right"}` | 0x00 | 0x4F | `KEY_RIGHT` (106) |
| K5 | `{"key":"left"}` | 0x00 | 0x50 | `KEY_LEFT` (105) |
| K6 | `{"key":"down"}` | 0x00 | 0x51 | `KEY_DOWN` (108) |
| K7 | `{"key":"up"}` | 0x00 | 0x52 | `KEY_UP` (103) |
| K8 | `{"key":"a","modifiers":"ctrl"}` (select all in a text field, harmless) | 0x01 | 0x04 | `KEY_LEFTCTRL` (29) + `KEY_A` (30) |
| K9 | `{"key":"tab","modifiers":"shift"}` (focus back) | 0x02 | 0x2B | `KEY_LEFTSHIFT` (42) + `KEY_TAB` (15) |
| K10 | `{"key":"A"}` (see 6.3: no shift) | 0x00 | 0x04 | `KEY_A` (30), no shift |
| K11 | `{"key":"a","modifiers":"ctrl+shift"}` (both bits, harmless in the demo unless it binds it) | 0x03 | 0x04 | `KEY_LEFTCTRL` + `KEY_LEFTSHIFT` + `KEY_A` |

Excluded on purpose: `alt+f4`, any `ctrl+alt+f*`, `ctrl+alt+backspace`, `esc`,
`gui`/`meta`, `f1`..`f12`, `printscreen`, `capslock`, and the power or sleep keys. (The
tool cannot send the power/sleep usages anyway; they are not in the descriptor.) `capslock`
and `printscreen` also exist in the tool but are not tested: they change
state on the host. Expected press/release: one press event (value 1) and one release
(value 0) per key, modifiers released together with the key. Because press and
release come 20 ms apart in `press_key` (12 ms in `type_text`), a lost release or lost
press would show as a stuck or missing key; the device item counts presses and releases.

### 6.3 Characters and keys the old code maps wrongly or not at all (static)

* **Not typed (skipped, counted out of "typed N of M")**: every character that is not
  printable ASCII and not `\n`/`\t`: `\r`, `\b` (0x08), ESC (0x1B), DEL (0x7F), all
  non-ASCII (kana, accented). `\r\n` types only the Enter of `\n`. Not a wrong mapping:
  every printable ASCII character of the US layout (95 of them: letters, digits, the
  32 punctuation characters, space) is mapped; the table was checked against the
  US usage table and no mismatch was found.
* **`press_key` lower-cases the name before the lookup**: `{"key":"A"}` therefore sends
  `a` without shift (K10), while `type_text` "A" sends shift+a. Plausible agent mistake;
  the workaround is `modifiers:"shift"`.
* `press_key` has no `menu`, `numlock`, `scrolllock`, `pause`, keypad keys, `f13`..`f24`,
  right-hand modifiers, media keys; the descriptor ends at usage 0x65, so such keys could
  not be sent either way. A modifier cannot be pressed alone.
* `f1`..`f12` are `0x3A..0x45`, `f11` → `KEY_F11` (87), `f12` → `KEY_F12` (88): correct.

## 7. State before / after

Read with `ssh pi@tailvision-am62p` (no sudo) and `ssh torizon@verdin-am62p`,
read-only commands only.

| Item | Before (2026-12-17 01:13:27 JST) | After (2026-12-17 01:31:45 JST) |
|---|---|---|
| `tailvision` service main PID (`systemctl show -p MainPID`) | `MainPID=704` | `MainPID=704` (equal) |
| `NRestarts` | `0` | `0` (equal) |
| `ActiveEnterTimestamp` | `Thu 2026-10-29 09:58:10 JST` | `Thu 2026-10-29 09:58:10 JST` (equal) |
| sha256 of `/usr/local/bin/tailvision` | `fdc5edf60aa100c54a4ac334714285c34be6946af0c2483c265b1dfdfabdf63e` | `fdc5edf60aa100c54a4ac334714285c34be6946af0c2483c265b1dfdfabdf63e` (equal) |
| Size / mtime of the binary | 5 377 608 / 2026-10-18 01:59:07.152308910 +0900 | same |
| `strings … \| grep -c csi-hang-limit` (section 1 check) | `0`, so this is the pre-`ad13a43` build, as section 1 concluded | – |
| `UDC` state of the Pi gadget | `configured`, `current_speed=high-speed`, UDC `20980000.usb`, functions `hid.keyboard` + `hid.touch` | `configured` (unchanged; see section 10 for why this does not mean "host attached") |
| Pi `dmesg`, last dwc2 line | `[4001324.559218] dwc2 20980000.usb: new address 11` (= 2026-12-14 17:28:25 JST) | same line, nothing newer |
| AM62P: gadget in `lsusb`, input nodes | **absent.** `lsusb`: `1d6b:0002` root hub, `0424:2744` USB2744 hub, `0424:2740` hub controller; no `1d6b:0104`. Inputs: event0 `gpio-keys`, event1 `tps65219-pwrbutton`, event2 `ilitek_ts` (the LCD's own I²C touch, ABS 0..1023 × 0..599). `/sys/bus/hid/devices` and `/sys/class/hidraw` empty. The OTG controller `31000000.usb` is a UDC in state `not attached`, role switch `31000000.usb-role-switch` (`current_speed UNKNOWN`) | same (3 input devices, 6 entries under `/sys/bus/usb/devices`, 0 HID devices) |
| AM62P uptime | booted 2026-12-16 15:21:31 UTC (= 12-17 00:21:31 JST), up 52 min | – |
| AM62P demo screen | Slint "Shader Effects" demo (container `slint-fx-am62p:test`, up about an hour), page scrolled to the top: title "Shader Effects", first row Ripple / Glass / Pixelate cards, top of the second row visible (screenshot `region` 01:21:48 JST) | the same page, same scroll position (screenshot D, reply before 01:31:10 JST, after all actions). Nothing reached the demo, so nothing had to be undone |
| AM62P panel resolution `W × H` | `1024x600` (`/sys/class/drm/card0-LVDS-1/modes`) | – |
| Wall-clock start/end (JST) | 01:13:27 (first state read) | 01:32:07 (logger stopped), devices released after |

Screenshots (none committed: the MCP replies are saved by the client under
its own session directory, which the task could not copy from. They are 88–127 KB
each and are described here instead):

| # | Time (JST) | Call | Reply | Content |
|---|---|---|---|---|
| A | 01:21:48 | `take_screenshot {"region":[1300,950,4050,2592],"output_width":1000,"output_height":600}` | `screen 1000x600 … corners (Auto) TL=(1489,1378) TR=(3781,1113) BR=(3951,2639) BL=(1493,2421); fills 26% …; 98519 bytes` | **Reference start screen**: whole LCD, "Shader Effects" title and subtitle, Ripple / Glass (glowing) / Pixelate cards, top half of the second row. Bottom-right corner slightly cut |
| B | 01:22:52 | `take_screenshot {"screen":2,"output_width":1000,"output_height":600}` | `corners (Auto) TL=(2881,1507) TR=(3816,1429) BR=(3889,2207) BL=(2909,2209); fills 6% …; 91954 bytes; screen 2 of 2 in view` | Only the Pixelate card plus its caption ("Pixelate / Samples the content once per cell…") |
| C | 01:26:54 | as A | `TL=(1485,1379) TR=(3790,1112) BR=(3955,2678) BL=(1487,2407); 127348 bytes` | Same page as A (after the screen=2 actions and all keyboard actions) |
| D | ≈01:30:40 (reply received before 01:31:10) | as A | `TL=(1492,1378) TR=(3792,1112) BR=(3934,2673) BL=(1491,2396); 87645 bytes` | **Final**: same page as A (after the region actions). Matches the reference start screen; only the animated shader content differs |

Screenshot times from the Pi's journal: `screenshot capture_ms=5970…7320
decode_ms≈2600 detect_ms 7729…34286 warp_encode_ms 1301…2748`, i.e. 18–44 s
per screenshot (`screen=2` took longest: detect 34 s).

**Re-check, 2026-12-17 17:48 JST (08:48 UTC), read-only, no MCP calls.** This was done in a
later turn of the same item:
`MainPID=704`, `NRestarts=0`, sha256 `fdc5edf60aa100c54a4ac334714285c34be6946af0c2483c265b1dfdfabdf63e`,
all unchanged. On the AM62P, `lsusb` is the same three entries and `/sys/bus/hid/devices` is
empty. One change on the Pi: `/sys/class/udc/20980000.usb/state` now reads
**`not attached`** (it was `configured` during the run), and its kernel log has two new
lines `dwc2 20980000.usb: new device is full-speed` at 2026-12-17 10:56:43 JST. That was
9 h after the run, and the AM62P side shows nothing for that time. So the Pi's USB port
changed state on its own side after the session (a cable or host change on site, cause
unknown). This fits section 10: the gadget is not on an active host port of this AM62P.

## 8. Results: touch

Columns: action | MCP args | expected digitizer | expected panel px | received ABS X/Y | received panel
px | error px | `BTN_TOUCH` down/up seen | lost/stuck | screenshot before/after.
"Panel px" uses `W`×`H` from section 7. Expected panel px for P-rows is in 5.3; for `screen=2`
also give the card-relative value (b) from 5.4.

### 8.1 `region=[1300,950,4050,2592]` (last screenshot before: C, 1000×600)

| ID | action | MCP args | expected digitizer | expected panel px (W=1024, H=600) | MCP reply | received ABS X/Y | received panel px | error px | BTN_TOUCH down/up seen | lost/stuck | screenshot before/after |
|---|---|---|---|---|---|---|---|---|---|---|---|
| R-P1 | tap top-left 2 % | `{"x":20,"y":12}` | 655, 655 | 20.5, 12.0 | MCP error at 01:27:12 JST: `write /dev/hidg0 … os error 11` (no reply digitizer) | none (0 events on event0–2; no tailvision node exists) | – | not measurable (nothing received) | no down, no up | nothing received, so nothing lost or stuck on the host (see 10) | C / D |
| R-P2 | tap top-centre | `{"x":500,"y":12}` | 16384, 655 | 512.0, 12.0 | MCP error at 01:27:18 JST: `write /dev/hidg0 … os error 11` (no reply digitizer) | none (0 events on event0–2; no tailvision node exists) | – | not measurable (nothing received) | no down, no up | nothing received, so nothing lost or stuck on the host (see 10) | C / D |
| R-P3 | tap top-right 2 % | `{"x":980,"y":12}` | 32112, 655 | 1003.5, 12.0 | MCP error at 01:27:26 JST: `write /dev/hidg0 … os error 11` (no reply digitizer) | none (0 events on event0–2; no tailvision node exists) | – | not measurable (nothing received) | no down, no up | nothing received, so nothing lost or stuck on the host (see 10) | C / D |
| R-P4 | tap left-centre | `{"x":20,"y":300}` | 655, 16384 | 20.5, 300.0 | MCP error at 01:27:33 JST: `write /dev/hidg0 … os error 11` (no reply digitizer) | none (0 events on event0–2; no tailvision node exists) | – | not measurable (nothing received) | no down, no up | nothing received, so nothing lost or stuck on the host (see 10) | C / D |
| R-P5 | tap centre | `{"x":500,"y":300}` | 16384, 16384 | 512.0, 300.0 | MCP error at 01:27:41 JST: `write /dev/hidg0 … os error 11` (no reply digitizer) | none (0 events on event0–2; no tailvision node exists) | – | not measurable (nothing received) | no down, no up | nothing received, so nothing lost or stuck on the host (see 10) | C / D |
| R-P6 | tap right-centre | `{"x":980,"y":300}` | 32112, 16384 | 1003.5, 300.0 | MCP error at 01:27:49 JST: `write /dev/hidg0 … os error 11` (no reply digitizer) | none (0 events on event0–2; no tailvision node exists) | – | not measurable (nothing received) | no down, no up | nothing received, so nothing lost or stuck on the host (see 10) | C / D |
| R-P7 | tap bottom-left 2 % | `{"x":20,"y":588}` | 655, 32112 | 20.5, 588.0 | MCP error at 01:27:56 JST: `write /dev/hidg0 … os error 11` (no reply digitizer) | none (0 events on event0–2; no tailvision node exists) | – | not measurable (nothing received) | no down, no up | nothing received, so nothing lost or stuck on the host (see 10) | C / D |
| R-P8 | tap bottom-centre | `{"x":500,"y":588}` | 16384, 32112 | 512.0, 588.0 | MCP error at 01:28:02 JST: `write /dev/hidg0 … os error 11` (no reply digitizer) | none (0 events on event0–2; no tailvision node exists) | – | not measurable (nothing received) | no down, no up | nothing received, so nothing lost or stuck on the host (see 10) | C / D |
| R-P9 | tap bottom-right 2 % | `{"x":980,"y":588}` | 32112, 32112 | 1003.5, 588.0 | MCP error at 01:28:08 JST: `write /dev/hidg0 … os error 11` (no reply digitizer) | none (0 events on event0–2; no tailvision node exists) | – | not measurable (nothing received) | no down, no up | nothing received, so nothing lost or stuck on the host (see 10) | C / D |
| R-E1 | tap exact top-left | `{"x":0,"y":0}` | 0, 0 | 0.0, 0.0 | MCP error at 01:28:14 JST: `write /dev/hidg0 … os error 11` (no reply digitizer) | none (0 events on event0–2; no tailvision node exists) | – | not measurable (nothing received) | no down, no up | nothing received, so nothing lost or stuck on the host (see 10) | C / D |
| R-E4 | tap exact bottom-right | `{"x":1000,"y":600}` | 32767, 32767 | 1024.0, 600.0 | MCP error at 01:28:21 JST: `write /dev/hidg0 … os error 11` (no reply digitizer) | none (0 events on event0–2; no tailvision node exists) | – | not measurable (nothing received) | no down, no up | nothing received, so nothing lost or stuck on the host (see 10) | C / D |
| R-T0 | default tap, centre | `{"x":500,"y":300}` | 16384, 16384 | 512.0, 300.0 | MCP error at 01:28:29 JST: `write /dev/hidg0 … os error 11` (no reply digitizer) | none (0 events on event0–2; no tailvision node exists) | – | not measurable (nothing received) | no down, no up | nothing received, so nothing lost or stuck on the host (see 10) | C / D |
| R-L1 | long press, centre | `{"x":500,"y":300,"hold_ms":1000}` | 16384, 16384 | 512.0, 300.0 | MCP error at 01:28:35 JST: `write /dev/hidg0 … os error 11` (no reply digitizer) | none (0 events on event0–2; no tailvision node exists) | – | not measurable (nothing received) | no down, no up | nothing received, so nothing lost or stuck on the host (see 10) | C / D |
| R-W1 | swipe left→right | `{"x1":200,"y1":300,"x2":800,"y2":300,"duration_ms":300}` | 6553,16384 → 26214,16384 | 204.8, 300.0 → 819.2, 300.0 | MCP error at 01:28:40 JST: `write /dev/hidg0 … os error 11` (no reply digitizer) | none (0 events on event0–2; no tailvision node exists) | – | not measurable (nothing received) | no down, no up | nothing received, so nothing lost or stuck on the host (see 10) | C / D |
| R-W2 | swipe bottom→top | `{"x1":500,"y1":480,"x2":500,"y2":120,"duration_ms":300}` | 16384,26214 → 16384,6553 | 512.0, 480.0 → 512.0, 120.0 | MCP error at 01:28:45 JST: `write /dev/hidg0 … os error 11` (no reply digitizer) | none (0 events on event0–2; no tailvision node exists) | – | not measurable (nothing received) | no down, no up | nothing received, so nothing lost or stuck on the host (see 10) | C / D |

### 8.2 `screen=2` (last screenshot before: B, 1000×600)

(b) = the LCD point that the screenshot pixel actually shows, computed from the corners of B (Pixelate card) and of A (whole LCD) by two homographies; in brackets the distance |(a) − (b)| in px, i.e. the mapping error a `screen=2` user *would* get if the gadget worked (prediction, not measured).

| ID | action | MCP args | expected digitizer | expected panel px (a) | (b) card point [\|a−b\| px] | MCP reply | received ABS X/Y | received panel px | error px | BTN_TOUCH down/up seen | lost/stuck | screenshot before/after |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| S-P1 | tap top-left 2 % | `{"x":20,"y":12}` | 655, 655 | 20.5, 12.0 | 707,142 (699) | MCP error at 01:23:16 JST: `write /dev/hidg0 … os error 11` (no reply digitizer) | none (0 events on event0–2; no tailvision node exists) | – | not measurable (nothing received) | no down, no up | nothing received, so nothing lost or stuck on the host (see 10) | B / C |
| S-P2 | tap top-centre | `{"x":500,"y":12}` | 16384, 655 | 512.0, 12.0 | 865,140 (375) | MCP error at 01:23:23 JST: `write /dev/hidg0 … os error 11` (no reply digitizer) | none (0 events on event0–2; no tailvision node exists) | – | not measurable (nothing received) | no down, no up | nothing received, so nothing lost or stuck on the host (see 10) | B / C |
| S-P3 | tap top-right 2 % | `{"x":980,"y":12}` | 32112, 655 | 1003.5, 12.0 | 1018,137 (126) | MCP error at 01:23:31 JST: `write /dev/hidg0 … os error 11` (no reply digitizer) | none (0 events on event0–2; no tailvision node exists) | – | not measurable (nothing received) | no down, no up | nothing received, so nothing lost or stuck on the host (see 10) | B / C |
| S-P4 | tap left-centre | `{"x":20,"y":300}` | 655, 16384 | 20.5, 300.0 | 703,294 (683) | MCP error at 01:23:38 JST: `write /dev/hidg0 … os error 11` (no reply digitizer) | none (0 events on event0–2; no tailvision node exists) | – | not measurable (nothing received) | no down, no up | nothing received, so nothing lost or stuck on the host (see 10) | B / C |
| S-P5 | tap centre | `{"x":500,"y":300}` | 16384, 16384 | 512.0, 300.0 | 862,289 (350) | MCP error at 01:23:43 JST: `write /dev/hidg0 … os error 11` (no reply digitizer) | none (0 events on event0–2; no tailvision node exists) | – | not measurable (nothing received) | no down, no up | nothing received, so nothing lost or stuck on the host (see 10) | B / C |
| S-P6 | tap right-centre | `{"x":980,"y":300}` | 32112, 16384 | 1003.5, 300.0 | 1016,284 (20) | MCP error at 01:23:48 JST: `write /dev/hidg0 … os error 11` (no reply digitizer) | none (0 events on event0–2; no tailvision node exists) | – | not measurable (nothing received) | no down, no up | nothing received, so nothing lost or stuck on the host (see 10) | B / C |
| S-P7 | tap bottom-left 2 % | `{"x":20,"y":588}` | 655, 32112 | 20.5, 588.0 | 700,447 (694) | MCP error at 01:23:56 JST: `write /dev/hidg0 … os error 11` (no reply digitizer) | none (0 events on event0–2; no tailvision node exists) | – | not measurable (nothing received) | no down, no up | nothing received, so nothing lost or stuck on the host (see 10) | B / C |
| S-P8 | tap bottom-centre | `{"x":500,"y":588}` | 16384, 32112 | 512.0, 588.0 | 859,439 (377) | MCP error at 01:24:05 JST: `write /dev/hidg0 … os error 11` (no reply digitizer) | none (0 events on event0–2; no tailvision node exists) | – | not measurable (nothing received) | no down, no up | nothing received, so nothing lost or stuck on the host (see 10) | B / C |
| S-P9 | tap bottom-right 2 % | `{"x":980,"y":588}` | 32112, 32112 | 1003.5, 588.0 | 1014,433 (156) | MCP error at 01:24:13 JST: `write /dev/hidg0 … os error 11` (no reply digitizer) | none (0 events on event0–2; no tailvision node exists) | – | not measurable (nothing received) | no down, no up | nothing received, so nothing lost or stuck on the host (see 10) | B / C |
| S-E1 | tap exact top-left | `{"x":0,"y":0}` | 0, 0 | 0.0, 0.0 | 700,136 (713) | MCP error at 01:24:21 JST: `write /dev/hidg0 … os error 11` (no reply digitizer) | none (0 events on event0–2; no tailvision node exists) | – | not measurable (nothing received) | no down, no up | nothing received, so nothing lost or stuck on the host (see 10) | B / C |
| S-E4 | tap exact bottom-right | `{"x":1000,"y":600}` | 32767, 32767 | 1024.0, 600.0 | 1020,439 (161) | MCP error at 01:24:29 JST: `write /dev/hidg0 … os error 11` (no reply digitizer) | none (0 events on event0–2; no tailvision node exists) | – | not measurable (nothing received) | no down, no up | nothing received, so nothing lost or stuck on the host (see 10) | B / C |
| S-T0 | default tap, centre | `{"x":500,"y":300}` | 16384, 16384 | 512.0, 300.0 | 862,289 (350) | MCP error at 01:24:36 JST: `write /dev/hidg0 … os error 11` (no reply digitizer) | none (0 events on event0–2; no tailvision node exists) | – | not measurable (nothing received) | no down, no up | nothing received, so nothing lost or stuck on the host (see 10) | B / C |
| S-L1 | long press, centre | `{"x":500,"y":300,"hold_ms":1000}` | 16384, 16384 | 512.0, 300.0 | 862,289 (350) | MCP error at 01:24:42 JST: `write /dev/hidg0 … os error 11` (no reply digitizer) | none (0 events on event0–2; no tailvision node exists) | – | not measurable (nothing received) | no down, no up | nothing received, so nothing lost or stuck on the host (see 10) | B / C |
| S-W1 | swipe left→right | `{"x1":200,"y1":300,"x2":800,"y2":300,"duration_ms":300}` | 6553,16384 → 26214,16384 | 204.8, 300.0 → 819.2, 300.0 | 763,292 → 958,286 (559 / 140) | MCP error at 01:24:49 JST: `write /dev/hidg0 … os error 11` (no reply digitizer) | none (0 events on event0–2; no tailvision node exists) | – | not measurable (nothing received) | no down, no up | nothing received, so nothing lost or stuck on the host (see 10) | B / C |
| S-W2 | swipe bottom→top | `{"x1":500,"y1":480,"x2":500,"y2":120,"duration_ms":300}` | 16384,26214 → 16384,6553 | 512.0, 480.0 → 512.0, 120.0 | 860,383 → 863,195 (361 / 359) | MCP error at 01:24:55 JST: `write /dev/hidg0 … os error 11` (no reply digitizer) | none (0 events on event0–2; no tailvision node exists) | – | not measurable (nothing received) | no down, no up | nothing received, so nothing lost or stuck on the host (see 10) | B / C |


All 30 touch calls failed on the Pi before anything reached the AM62P (section 10), so the
reply never printed a digitizer pair. The expected digitizer values above were
confirmed in the earlier plan-#489 run, whose `tap` calls still succeeded on the Pi:
`tapped (1225, 866) → digitizer (16384, 16384)` on a 2450×1732 screenshot.

## 9. Results: keyboard

All calls made after screenshot B (01:22:52) and before C (01:26:54); the
AM62P showed the start page before and after (B/C are the before/after
screenshots for every row). Received events: **none** on event0–2 for every row
(the AM62P has no keyboard input device from the gadget). Expected values are
those of 6.1/6.2.

| ID | action | MCP args | expected usage + modifier | expected `KEY_*` | MCP reply (JST) | received events (code, value, order) | modifier seen | lost/stuck | screenshot before/after |
|---|---|---|---|---|---|---|---|---|---|
| Y1 | type text, 19 characters | `{"text":"Hello, World! 123 ~"}` | per 6.1 (19 press/release pairs, 4 with 0x02) | per 6.1 | 01:25:06 error `write /dev/hidg1 (is the USB cable plugged into a host?): Resource temporarily unavailable (os error 11)`; no `typed N of M` | none | – (nothing received) | nothing received; no stuck key on the host (no device) | B / C |
| K1 | Enter | `{"key":"enter"}` | 0x28, 0x00 | `KEY_ENTER` | 01:25:14 same error on `/dev/hidg1` | none | – | as Y1 | B / C |
| K2 | Backspace | `{"key":"backspace"}` | 0x2A, 0x00 | `KEY_BACKSPACE` | 01:25:22 same error | none | – | as Y1 | B / C |
| K3 | Tab | `{"key":"tab"}` | 0x2B, 0x00 | `KEY_TAB` | 01:25:33 same error | none | – | as Y1 | B / C |
| K4 | Right | `{"key":"right"}` | 0x4F, 0x00 | `KEY_RIGHT` | 01:25:41 same error | none | – | as Y1 | B / C |
| K5 | Left | `{"key":"left"}` | 0x50, 0x00 | `KEY_LEFT` | 01:25:51 same error | none | – | as Y1 | B / C |
| K6 | Down | `{"key":"down"}` | 0x51, 0x00 | `KEY_DOWN` | 01:25:55 same error | none | – | as Y1 | B / C |
| K7 | Up | `{"key":"up"}` | 0x52, 0x00 | `KEY_UP` | 01:26:00 same error | none | – | as Y1 | B / C |
| K8 | Ctrl+A | `{"key":"a","modifiers":"ctrl"}` | 0x04, 0x01 | `KEY_LEFTCTRL`+`KEY_A` | 01:26:05 same error | none | not seen (nothing received) | as Y1 | B / C |
| K9 | Shift+Tab | `{"key":"tab","modifiers":"shift"}` | 0x2B, 0x02 | `KEY_LEFTSHIFT`+`KEY_TAB` | 01:26:11 same error | none | not seen | as Y1 | B / C |
| K10 | `A` as key name | `{"key":"A"}` | 0x04, 0x00 (no shift, see 6.3) | `KEY_A` | 01:26:17 same error (so the lower-casing of H4 could not be observed on the host) | none | – | as Y1 | B / C |
| K11 | Ctrl+Shift+A | `{"key":"a","modifiers":"ctrl+shift"}` | 0x04, 0x03 | `KEY_LEFTCTRL`+`KEY_LEFTSHIFT`+`KEY_A` | 01:26:25 same error | none | not seen | as Y1 | B / C |

Times are the `WARN … response error id=N` lines of the Pi's journal (ids 19–30).

## 10. Lost or stuck events

**Counts on the AM62P (evtest on event0, event1, event2 and `dmesg -w`, 16:20:22–16:32:07 UTC = 01:20:22–01:32:07 JST, covering all 42 calls):**

| | Sent (MCP calls) | Received on the AM62P |
|---|---|---|
| touch (`tap` ×26, `swipe` ×4), `screen=2` and `region` | 30 calls, all returned an error | 0 `BTN_TOUCH` down, 0 up, 0 ABS events |
| keyboard (`type_text` ×1, `press_key` ×11) | 12 calls, all returned an error | 0 key press, 0 release, 0 `MSC_SCAN` |
| new USB/HID/input devices (5 s poll) | – | 0 (129 polls, always `inputs=3 usb=6 hid=0`) |
| USB/HID kernel lines (`dmesg -w`) | – | 0 (only `wlan` scan lines) |

**Stuck state.** None on the AM62P: there is no tailvision input device there that
could hold a touch or key. On the Pi side the code (`63de719` `Gadget::tap`,
`swipe`, `key`, `type_text`) returns on the first failed write with `?`, so if a
down/press report had been accepted and only the up/release report had failed, the
release would never be retried (see Handoffs D2). In this run that most likely did not happen: the Pi's dwc2 driver refuses every
IN request while the bus is not active (see below), so the first (down/press) write
already fails and nothing is queued. This could not be proved from user space
(`/dev/hidg*` and debugfs are root-only). The call cadence (4–11 s per call,
client round trip included) is too coarse to tell a 1 s hold from a 60 ms one.

**Why EAGAIN.** `/dev/hidg*` is opened blocking (`OpenOptions::new().write(true)`,
no `O_NONBLOCK`), so EAGAIN does not come from a full `f_hid` queue
(that path blocks). It comes from `usb_ep_queue`. In the Linux dwc2 gadget driver,
`dwc2_hsotg_ep_queue` returns `-EAGAIN` when the controller's link state is not
L0 ("submit request only in active state"), i.e. while the bus is
suspended or no host is sending SOFs. Together with:

* the Pi's last USB event, `dwc2 20980000.usb: new address 11` at 2026-12-14 17:28:25 JST
  (2.3 days before), and nothing since;
* the AM62P booted 2026-12-17 00:21:31 JST: a host port reset would have
  made the Pi log `new device is high-speed` again, and it did not;
* `lsusb` on the AM62P showing no `1d6b:0104` (same as on 2026-12-14 in the
  earlier plan-#489 check);

the Pi's USB data port is **not on an active host port of this AM62P**. It is on a
host that has suspended it (UDC still says `configured`, which the dwc2 driver
keeps through a suspend), on a power-only port, or on the Verdin's OTG port
(`31000000.usb`, which runs as a peripheral: UDC `not attached`). Which one
cannot be told without a look at the cable; this task had no physical access.

**Earlier result, for comparison.** In the plan-#489 check (2026-12-14 16:27
JST) the same kind of calls *succeeded* on the Pi (`tapped … → digitizer (16384,
16384)`) and still nothing reached the AM62P. One hour later (17:28) the Pi was
re-enumerated with address 11 by some host. Since then the writes fail. Nothing was
read from `/dev/hidg*` (root-only).

**Not run, and why:**

* Received ABS/KEY values, `BTN_TOUCH` timing, the long-press duration, the swipe
  report count, the mapping error in px, fuzz effects (H3), modifier order (H6):
  nothing arrived, see above.
* `lsusb -v` of the gadget, the AM62P's view of the report descriptors
  (`/sys/bus/hid/devices/*/report_descriptor`), the bound driver: the device does not
  exist on the AM62P, so there was nothing to read. The expected descriptors in section 3 stay
  unconfirmed on hardware.
* Returning the demo to its start screen by taps: not needed, the demo never left it
  (screenshots A, C, D).
* Screenshot files: not committed (the client keeps the MCP images in its own
  session directory, which the task's file copy was not allowed to read); described in
  section 7 instead.

### 10.1 Mapping error summary

| Method | Taps | Received | Mean error px | Max error px |
|---|---|---|---|---|
| `region=[1300,950,4050,2592]` | 11 points (P1–P9, E1, E4) + T0, L1, W1, W2 | 0 | **not measurable** (no event received) | **not measurable** |
| `screen=2` | same | 0 | **not measurable** (no event received) | **not measurable** |
| `screen=2`, predicted from geometry only, P1–P9 (\|(a)−(b)\| of 8.2) | – | – | 387 px (prediction) | 699 px (P1; E1 713 px) (prediction) |

The last row is no measurement. It is the error that the whole-display scaling of
H1 would cause for a `screen=2` user on this rig, computed from the detected corners of
screenshots A and B. Only P6 (right-centre, 20 px) lands near its target.

## Handoffs

For the owner of `src/gadget.rs` and `src/touch.rs` (plan #520). All items are
**static, not yet seen on hardware** (found by reading `63de719` and `b1dd22d`; the
device item may confirm or refute them below). None of them was changed here.

1. **H1: `screen=N` crops are mapped onto the whole display (`src/touch.rs`,
   `screenshot_to_screen`; `src/main.rs`, `point()`).** The tap path ignores the detected
   corners and the region/screen choice: `(x/ow, y/oh)` goes straight to 0..32767.
   When the screenshot is only part of the device's display (`screen=2` = the
   "Pixelate" card; any `region` that is not the whole LCD), the tap arrives at the wrong
   place, scaled by the crop's share of the display. `tap`'s description says "scaled to
   that device's whole display", so this is by design, but the agent has no
   way to learn it. Needs a decision: either a docs/description warning, or the geometry
   must know the full panel. Static, not yet seen on hardware.
2. **H2: `hid-generic` single-touch, no physical size (`src/gadget.rs`,
   `TOUCH_REPORT_DESC`).** No Physical Min/Max or Unit, so the host's ABS axes have
   resolution 0 and no panel size; some compositors (libinput/Wayland, Android) then guess
   or need a calibration/mapping. Slint on evdev scales by the ABS range and is
   expected to work. Static, not yet seen on hardware.
3. **H3: kernel fuzz on the axes.** hid-input applies fuzz 127 / flat 2047 to
   X/Y of a generic digitizer; taps within ~127 units of the last point can be filtered
   or averaged, so two taps on neighbouring targets may land a few px off. A
   descriptor that makes the kernel use the multitouch path (Win-8 certification blob,
   Contact ID, Contact Count) would avoid it, at the cost of a bigger change. Static, not yet seen on hardware.
4. **H4: `press_key` lower-cases single-character keys (`key_name_to_usage`)**: `"A"`
   sends `a` without shift, unlike `type_text`. Static, not yet seen on hardware.
5. **H5: `type_text` skips `\r`, `\b`, ESC and DEL silently**, only the count in the reply
   shows it. `\b` could map to Backspace and `\r` to Enter. Static, not yet seen on
   hardware.
6. **H6: key and modifier in one report (`Gadget::key`, `type_text`)**: the modifier is
   not pressed in an earlier report. Hosts and UIs handle this, but some do not
   take the modifier of the very first key (a lone Shift+letter). Watch K8/K9 and the
   shifted letters of Y1 for a missing modifier. Static, not yet seen on hardware.
7. **H7: unread LED output report.** The keyboard descriptor has an Output (LEDs) item;
   nothing in the unit reads `/dev/hidg*` for the host's output reports. If the host
   sends lock-LED reports (Caps Lock), they sit unread in the function's queue.
   Probably harmless; check `dmesg` on the AM62P for HID output errors. Static,
   not yet seen on hardware.
8. Not a fault but a limit for #520: no right-hand modifiers, no modifier-only
   press, no key-down/key-up pair, no multi-touch, no touch pressure.

**Status of H1–H7 after the device session (2026-12-17):** none of them could be
confirmed or refuted on hardware, because no report reached the AM62P (section 10).
They stay static findings. H1's size on this rig was computed from the camera
geometry (8.2, 10.1: a `screen=2` tap would land 387 px off on average and 699 px at most
on the 1024×600 panel), not measured.

Device-found faults, seen on the Oct-18 binary (`fdc5edf6…`). The same code is in
`b1dd22d` (`src/gadget.rs` `send`, `tap`, `key` are unchanged); not run on main:

* **D1: the error text points at the cable, but the gadget reports `configured`
  (`src/gadget.rs`, `Gadget::send`).** Evidence: all 42 calls returned
  `write /dev/hidg0 (is the USB cable plugged into a host?): Resource temporarily unavailable (os error 11)`
  while `/sys/class/udc/20980000.usb/state` read `configured` before and after. The
  EAGAIN comes from the UDC (dwc2 refuses IN requests while the link is not in L0:
  bus suspended or no SOFs). The hint does not let an agent tell "no cable" from "host
  suspended the port" from "plugged into the wrong (non-host) port". Proposal: name the
  UDC `state` in the error, and map `EAGAIN`/`ESHUTDOWN` to distinct messages (e.g.
  "the USB host has suspended or is not polling the gadget"). Optionally
  report the UDC state in a status tool, so that an agent learns before tapping
  that input cannot arrive.
* **D2: no release after a failed write (`Gadget::tap`, `swipe`, `key`, `type_text`).**
  Each function returns with `?` on the first failed report. If a down/press report
  is accepted and a later move/up/release report fails (the link suspends in the
  middle, or the 20 ms/12 ms window hits an endpoint stall), the host keeps a stuck
  touch or a held key with its modifier, and nothing ever sends the release. Not
  triggered in this run (the first write already failed every time, section 10), so this is
  a code path seen on hardware conditions, not an observed stuck key. Proposal: on
  error after a successful down/press, try one best-effort all-zero report (touch tip=0,
  keyboard all zero) before returning the error.
* **D3: the success reply means "accepted by the UDC", not "seen by the host".**
  Evidence (plan #489 run, 2026-12-14 16:27 JST, same binary): `tap` and `type_text`
  replied success (`tapped … → digitizer (16384, 16384)`, `typed 3 of 3 characters`)
  while the AM62P had no tailvision device and got 0 events. One hour later
  (17:28 JST) the Pi was re-enumerated by an unknown host; since then every write
  fails (this run). Nothing in the unit tells which host it is attached to, or
  whether reports are taken. Proposal for #520: document that a success reply is
  no proof of delivery, and suggest that the agent checks the effect with a
  screenshot (the tool text already asks for a screenshot after each action).

Not a code fault, for the farm/rig owner (not #520): the Pi's USB data port is not
connected to an active host port of verdin-am62p (section 10). Until that is fixed
on site, no end-to-end gadget test can run on this pair.

## Notes for the planner

* The checking of `63de719` against the binary is by symptoms only; the binary's
  build tree is not on this host. A read-only `strings` check on the Pi is the one extra
  confirmation (section 1).
* Main's HID path equals the old one, so a hardware result for the old binary also
  describes the HID path of `b1dd22d`; the claim that `b1dd22d` runs correctly on the unit
  needs a swap, which needs root on the Pi and is not part of this check.

---

## Appendix: earlier board check of 2026-12-14 (commit `7f9b255`, kept as it landed on main)

The text below is the earlier gadget/input/RSS board check that landed on main
under this file name before this plan's check; its headings are shifted down
one level, its text is unchanged.

## Board check: Pi Zero W USB gadget, input events and RSS (tailvision-am62p → verdin-am62p)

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

### 0. Baseline on the Pi (before and after)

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

### 1. AM62P HID enumeration (verdin-am62p, ssh, read-only)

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

### 2. tap / type_text / press_key with evtest running on the AM62P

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

#### Screenshot / shot.jpg after the input

| Call | Result |
|---|---|
| `take_screenshot region=[1300,950,4050,2592]` (before) | 2450×1732, 272 KB, fills 30 %: the AM62P LCD showing the Slint "Shader Effects" demo (Ripple, Pixelate, … cards), with a large glare spot on the left half |
| `take_screenshot region=… output_width=800` (after) | 800×694, 54 KB, fills 21 %. Detection drifted between the two calls (TR `x=4005` → `3242`, so the second crop cuts off the right card). Same demo, no visible reaction to the taps or to "abc" + space: there is no text field on this page. This is consistent with the input not arriving, but is not proof (the demo shows no visible effect for a tap on its title either) |
| `/shot.jpg` | HTTP 200, 1 013 036 bytes, 9.4 s, JPEG 4608×2592 (raw frame; AM62P LCD lower right, desk and cables) |
| `capture_debug` | 4608×2592, 971 KB. This time it outlined **4 screens** (1 desk/cable region above the LCD, 2 the upper half of the LCD, 3 the lower half, 4 the right cards); the green default pick has TL=(2952,1069) BR=(3911,1975), fills 7 %. The numbering differs again from the 1-screen result of the earlier survey (see `docs/pi-board-check.md` handoff 1) |

No image was committed.

### 3. Pi tailvision RSS (`/proc/704/status`, `/proc/meminfo`)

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

### Run on the board / Not run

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

### Handoff

- The next step for the gadget path is a person checking the Pi's data cable
  (the Pi has said `configured` for 6.7 days without a change; the AM62P, up
  8 h, has no matching device). Until that is fixed, tap/type cannot be
  verified end to end.
- The Pi RSS numbers are the Oct 18 build's; re-measure after a swap.
