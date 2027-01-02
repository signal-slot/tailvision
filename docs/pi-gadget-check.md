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
2026-12-21 04:31–04:39 JST (2026-12-20 19:31–19:39 UTC). The binary tested is the
Oct-18 one (`fdc5edf6…`), **not** main tip `b1dd22d`.

**Update 2026-12-21:** a later board session (plan #547, item
gadget-board) is §5 of the second part, "Gadget check on the AM62P host".
It was blocked too: the AM62P has no USB host session with the gadget.

**Recheck 2026-12-21 00:25–00:28 UTC (09:25–09:28 JST)** (plan #534, item
`gadget-recheck`): the gadget is **still absent**. `lsusb` on verdin-am62p
has no `1d6b:0104`, and the Pi's UDC reads `not attached`. The AM62P had booted
again at about 00:05 UTC, and the Pi logged nothing at that boot. No `tap`,
`swipe`, `type_text` or `press_key` was sent. The service still runs as PID 704
with sha256 `fdc5edf6…` (the Oct-18 binary, not main tip `b1dd22d`), and the demo
is on its start screen. Details and raw logs: §7.1 and `docs/pi-gadget-check/recheck/`.

**Device result in one paragraph.** No HID event reached the AM62P. All 31 gadget
calls (18 `tap`, 1 `swipe`, 1 long-press `tap`, 1 `type_text`, 10 `press_key`)
failed **on the Pi**, before the first report left it:
`write /dev/hidg0 (is the USB cable plugged into a host?): Cannot send after socket shutdown (os error 108)`
(`/dev/hidg1` for the keyboard). The Pi's UDC `20980000.usb` reads
`not attached` before and after. The AM62P has no tailvision USB device: `lsusb`
lists only its root hub and the on-board Microchip USB2744 hub and hub
controller; `/proc/bus/input/devices` lists `gpio-keys`, `tps65219-pwrbutton` and
`ilitek_ts`; `/sys/bus/hid/devices` is empty. `evtest` on all three input nodes,
`dmesg -w` and a 5 s USB/HID poll ran from 19:33:44 to 19:38:20 UTC. They recorded
**0 input events, 0 new USB or HID devices and 0 USB kernel lines**. So the received
columns of sections 8 and 9 are "none", the pixel error cannot be measured, and the
descriptors could not be compared on the host. The Pi's kernel log has no
enumeration since 2026-12-14 17:27 JST, only a bus reset to full speed on 2026-12-17
10:57 JST. The AM62P booted about 35 min before the run and left no trace on the Pi.
**The Pi's USB data port is not connected to an active host port of this AM62P.**
That is a rig fault to fix on site (section 10). Both units were left as found
(section 7).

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
The panel resolution `W × H` is **1024 × 600** (section 7); the "expected panel px" column
of the result tables is `X/32767·W`, `Y/32767·H` computed with it. Pixel values for
the 2 % points: 20.5 and 1003.5 (X), 12.0 and 588.0 (Y).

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
`Hello, World! 123 ~`. Whether the demo has a text field at all is TBD; the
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
read-only commands only. Nothing was installed, stopped or grabbed. The loggers ran
as `torizon` and printed to this host over ssh; no file was written on either unit.

| Item | Before (2026-12-21 04:31:24 JST) | After (2026-12-21 ≈ 04:38:30 JST) |
|---|---|---|
| `tailvision` service main PID (`systemctl show -p MainPID`) | `MainPID=704` | `MainPID=704` (equal) |
| `NRestarts` | `0` | `0` (equal) |
| `ActiveEnterTimestamp` | `Thu 2026-10-29 09:58:10 JST` | not re-read; PID and `NRestarts` unchanged |
| sha256 of `/usr/local/bin/tailvision` | `fdc5edf60aa100c54a4ac334714285c34be6946af0c2483c265b1dfdfabdf63e` | `fdc5edf60aa100c54a4ac334714285c34be6946af0c2483c265b1dfdfabdf63e` (equal) |
| Pi uptime | 52 d 18 h 32 min | – |
| `UDC` state of the Pi gadget (`/sys/class/udc/20980000.usb/state`) | **`not attached`**; the configfs gadget is still bound to `20980000.usb`; `/dev/hidg0`, `/dev/hidg1` present (root-only, created 2026-10-29 09:58) | `not attached` (`current_speed` still reads the stale `full-speed`) |
| Pi kernel log, last dwc2 lines (`dmesg -T`) | `[Mon Dec 14 17:27:12 2026] dwc2 20980000.usb: new address 11`, then `[Thu Dec 17 10:57:25 2026] … new device is full-speed` (×2), nothing since | same, nothing newer |
| AM62P: gadget in `lsusb`, input nodes | **absent.** `lsusb`: `1d6b:0002` root hub, `0424:2744` USB2744 hub, `0424:2740` hub controller; no `1d6b:0104`. Inputs: event0 `gpio-keys` (KEY_WAKEUP), event1 `tps65219-pwrbutton` (KEY_POWER), event2 `ilitek_ts` (the LCD's own I²C touch, ABS 0..1023 × 0..599). `/sys/bus/hid/devices` empty. `dmesg` USB lines only for the on-board hubs at boot | same (55 polls, all `lsusb=3 hid=0 input=event0 event1 event2`) |
| AM62P uptime | up 35 min (booted ≈ 2026-12-20 18:56 UTC) | – |
| AM62P demo screen | Slint "Shader Effects" demo (container `slint-fx-demo`, image `slint-fx-am62p:test`, up 36 min). The page is scrolled to the top: title "Shader Effects", Ripple / Glass / Pixelate cards, second row Transition / CRT / Magnifier, and the glass "Intensity" bar over the CRT card (screenshots A, F) | the same page and scroll position (screenshot G, after all actions). Nothing reached the demo, so nothing had to be undone |
| AM62P panel resolution `W × H` | `1024x600` (`/sys/class/drm/card0-LVDS-1/modes`, `connected`) | – |
| Wall-clock start/end (JST) | 04:31:24 (first state read) | 04:38:20 (loggers stopped), 04:38:43 (last Pi read); devices released after |

The section 1 `strings` check was not repeated: the sha256 is the same as in
`docs/pi-board-check.md`.

Screenshots. None is committed: the repository's `.gitignore` excludes `*.jpg`
outside the test fixtures, and this item leaves that rule alone. They are described
below instead (A, B, E, F, G: 40–111 KB each; the `capture_debug` frame: 623 KB). The
file names are the ones the session used.

| # | File | Time (JST, reply) | Call | Reply | Content |
|---|---|---|---|---|---|
| A | `2026-12-21-A-ref-region.jpg` | 04:34:20 | `take_screenshot {"region":[1300,950,4050,2592],"output_width":1000}` | `screen 1000x795 … corners (Auto) TL=(1885,1038) TR=(3402,1120) BR=(3270,2375) BL=(1722,2022); fills 15%; 89643 bytes` | **Reference start screen** (as cropped by region): Glass and Pixelate cards and their captions, the CRT and Magnifier cards, the glass bar. The title row and the left (Ripple/Transition) column fall outside this crop |
| B | `2026-12-21-B-ref-screen2.jpg` | 04:34:59 | `take_screenshot {"screen":2,"output_width":1000}` | `screen 1000x1343 … TL=(2550,1067) TR=(3382,1117) BR=(3266,2291) BL=(2410,2097); fills 8%; screen 2 of 2 in view` | Only the right column: Pixelate and Magnifier cards |
| – | (not committed) | 04:36:20 | `capture_debug {"output_width":1152,"quality":70}` | `4608x2592 … corners (Auto) TL=(1435,807) TR=(3408,829) BR=(3260,2360) BL=(1211,1832); fills 22%; 2 screens in view` | The green default outline is the **whole** LCD. Yellow outlines 1 and 2 split it into two overlapping parts (centre column and right column); neither one is the whole panel |
| E | `2026-12-21-E-before-screen2.jpg` | 04:37:02 | `take_screenshot {"screen":2,"output_width":1000,"quality":60}` | `screen 1000x559 … TL=(1454,805) TR=(2535,815) BR=(2453,1456) BL=(1308,1304); fills 5%; screen 2 of 3 in view` | Now the **top-left quarter** of the LCD (title, Ripple and Glass cards). Last screenshot before the `screen=2` taps |
| F | `2026-12-21-F-before-region.jpg` | 04:37:33 | `take_screenshot {"region":[…],"output_width":1000,"quality":60}` | `screen 1000x767 … TL=(1829,1025) TR=(3398,1120) BR=(3274,2375) BL=(1670,2009); fills 15%` | Same crop as A. Last screenshot before the region taps, swipe and keys |
| G | `2026-12-21-G-after-region.jpg` | 04:38:09 | as F | `screen 1000x773 … TL=(1825,1035) TR=(3397,1122) BR=(3269,2385) BL=(1673,1997); fills 15%` | **Final**: same page as A. It matches the reference start screen; only the animated shader content (the magnifier lens, the dots) differs |

Times per screenshot, from the Pi's journal (`tailvision::pipeline: screenshot …`):
E `capture_ms=6254 decode_ms=2224 detect_ms=24478 warp_encode_ms=1279` (34 s,
`screen=2` looks for every screen), F `6900/2329/8217/2527` (20 s), G
`7240/2197/7335/3420` (20 s). A and B took ≈ 30 s and ≈ 35 s round trip, and
`capture_debug` ≈ 80 s.

**Geometry caveats seen on this run, not in the prep (section 5.4).** (1) The
`region=[1300,950,4050,2592]` box starts at y = 950. Today the LCD's top edge is at
y ≈ 807–829 and its left edge at x ≈ 1211–1435, so the region crop is **not the whole
LCD**: it lacks the title row and the left column. The prep's statement that
"(u, v) of the region screenshot ≈ (u, v) of the panel" does not hold today. (2) The
screen numbering changed between two calls 2 minutes apart ("2 of 2" → "2 of 3"), and
`screen=2` returned the right column once and the top-left quarter the next time.
Neither crop is the whole LCD. Only the default detection (no `screen`, no
`region`, the green outline of `capture_debug`) found the whole panel. Both points
make the H1 error (whole-display scaling of a partial crop) large for both methods;
see 8.1, 8.2 and 10.1.

### 7.1 Recheck 2026-12-21 00:25–00:28 UTC: gadget still absent

Item `gadget-recheck` of plan #534. The step 1 gate failed, so step 2b ran:
it changed nothing on either unit and sent no input. The only MCP calls were two
`take_screenshot`s. The binary is again the Oct-18 one
(`fdc5edf60aa100c54a4ac334714285c34be6946af0c2483c265b1dfdfabdf63e`), **not**
main tip `b1dd22d`. This recheck is separate from plan #547's gate at
2026-12-20 22:49 UTC (§5.10 of the second part), which found the same state.

Raw logs, committed as shell traces (`set -x`) of read-only commands run over ssh:

| File | What |
|---|---|
| `docs/pi-gadget-check/recheck/am62p-before.txt` | verdin-am62p 00:26:27 UTC: `uptime`, `lsusb`, `lsusb -v -d 1d6b:0104` (rc=1, no output), `/proc/bus/input/devices`, `/dev/input`, `/sys/bus/hid/devices`, UDC/debugfs role, panel modes, USB/HID lines of `dmesg`, `docker ps` |
| `docs/pi-gadget-check/recheck/am62p-poll.txt` | 12 polls, 5 s apart (00:26:43–00:27:39 UTC): USB device count, gadget count, HID devices, event nodes, UDC state |
| `docs/pi-gadget-check/recheck/am62p-after.txt` | verdin-am62p 00:28:22 UTC: same checks, shorter |
| `docs/pi-gadget-check/recheck/pi-before.txt` | tailvision-am62p 09:26:34 JST: `systemctl show`, `sha256sum`, UDC state, `/dev/hidg*`, last `dwc2` lines |
| `docs/pi-gadget-check/recheck/pi-after.txt` | tailvision-am62p 09:28:17 JST: the same, plus the service journal of the last 10 min (two `screenshot` lines, no gadget write) |

**lsusb result on verdin-am62p (00:26:27 UTC, up 21 min):**

```text
Bus 001 Device 001: ID 1d6b:0002 Linux Foundation 2.0 root hub
Bus 001 Device 002: ID 0424:2744 Microchip Technology, Inc. (formerly SMSC) Hub
Bus 001 Device 003: ID 0424:2740 Microchip Technology, Inc. (formerly SMSC) Hub Controller
$ lsusb -v -d 1d6b:0104      -> no output, rc=1
/proc/bus/input/devices      -> gpio-keys (event0), tps65219-pwrbutton (event1), ilitek_ts (event2)
/sys/bus/hid/devices         -> empty
/sys/class/udc/31000000.usb/state            -> not attached
sudo -n cat …/debugfs/usb/31000000.usb/mode       -> device
sudo -n cat …/debugfs/usb/31000000.usb/link_state -> Disconnected
dmesg USB lines              -> only xhci root hub, USB2744 hub (1-1) and hub controller (1-1.4) at 10.1–11.9 s
```

The 60 s poll printed `lsusb=3 gadget=0 hid=0 input=event0 event1 event2 udc=not attached`
every time. **Pi side:** `/sys/class/udc/20980000.usb/state` = `not attached`. The last
`dwc2` kernel lines are still `[Mon Dec 14 17:27:12 2026] new address 11` and
`[Thu Dec 17 10:57:25 2026] new device is full-speed` (×2).
The AM62P booted at about 00:05 UTC (09:05 JST), its third boot since the first run
of this plan. As at the 18:56 and 21:53 UTC boots, the Pi saw no bus activity at all.
So the Pi's USB data line still does not reach a host port of this AM62P. The
Verdin's `31000000.usb` (the USB-C OTG controller) is in `device` mode and
`Disconnected`, and its only active host port has nothing behind the on-board hub.

**Received HID events: none, because no HID device exists on the host.** The received
columns of §8–§10 (ABS X/Y, `BTN_TOUCH`, key codes, modifiers) stay "none". The pixel
mapping error stays not measurable, and the code-review faults (e.g. ABS_X 32750 vs
32767) stay untested on hardware. No actions were sent, so nothing could be lost or stuck.

**State before / after (recheck):**

| Item | Before (2026-12-21 09:25:39 / 09:26:34 JST) | After (2026-12-21 09:28:17 JST) |
|---|---|---|
| `tailvision` main PID (`systemctl show -p MainPID`) | `MainPID=704` | `MainPID=704` (equal) |
| `NRestarts` / `ActiveEnterTimestamp` | `0` / `Thu 2026-10-29 09:58:10 JST` | `0` / `Thu 2026-10-29 09:58:10 JST` (equal) |
| sha256 of `/usr/local/bin/tailvision` (5 377 608 bytes, `Oct 18 01:59`) | `fdc5edf60aa100c54a4ac334714285c34be6946af0c2483c265b1dfdfabdf63e` | `fdc5edf60aa100c54a4ac334714285c34be6946af0c2483c265b1dfdfabdf63e` (equal) |
| Pi UDC `20980000.usb` | `not attached` | `not attached` |
| AM62P gadget `1d6b:0104` | absent | absent |
| AM62P demo | container `slint-fx-demo` (`slint-fx-am62p:test`), up 20 min; **start screen** (screenshot R1) | same container, up 22 min; **start screen** (R2). No input was sent, so nothing had to be undone |

Screenshots. As in §7, they are not committed because `.gitignore` excludes `*.jpg`.
Their sha256 values are listed so the copies held by the task can be matched.

| # | Time (UTC) | Call | Reply | Content |
|---|---|---|---|---|
| R1 (before) | 00:26:13 | `take_screenshot {"region":[1300,950,4050,2592],"output_width":1000,"quality":60}` | `screen 1000x741 … corners (Auto) TL=(1559,1024) TR=(3641,1123) BR=(3486,2661) BL=(1624,2135); fills 22%; 37909 bytes`; sha256 `634a3841…34bf` | The start page at the same scroll position as A/F/G: Glass card (top left), Pixelate card with its caption, CRT and Magnifier cards, and the glass "Intensity" bar over the CRT card. The morning sun leaves a large bright reflection over the left half (Glass and CRT cards). BR has y = 2661, below the 2592-px frame, so the crop also takes in some bezel |
| R2 (after) | 00:28:08 | same call | `screen 1000x1332 … TL=(2549,1067) TR=(3642,1133) BR=(3487,2656) BL=(2379,2352); fills 13%; 61201 bytes`; sha256 `e8cc1f65…ae01` | Same region, but detection now chose only the right column: Pixelate card (animating) with its caption, and Magnifier card. Same page and position as R1 |

Detection again gave two different crops 2 min apart for the same `region`
(compare §7, geometry caveats). The box `[1300,950,4050,2592]` still does not
contain the whole LCD.

**Still needed, on site:** someone has to check the Pi Zero W's USB **data**
cable (its inner micro-USB "USB" port, not "PWR", and a data cable, not a
charge-only one) and which verdin-am62p port it goes to. The port must be a USB
host port of the carrier board (the 1-1 hub), not the OTG USB-C port in device
mode. Until then, no end-to-end HID test can run on this pair. Once `lsusb` shows
`1d6b:0104`, the tables of §8–§9 can be run again as they are.

### 7.2 State-evidence session 2026-12-21 08:00–08:12 UTC: gadget still absent; before/after screenshots committed

Item `state-evidence` of plan #534. The presence gate failed again (no
`1d6b:0104` on verdin-am62p at 08:01:04, 08:08:21 and 08:12:17 UTC), so **no
input was sent**. The session was: read-only ssh on both units, plus six
`take_screenshot` calls through the Pi's MCP server (streamable HTTP). Nothing
was installed, stopped, restarted or grabbed; the only state reads are the
`set -x` ssh traces now under `docs/pi-gadget-check/state/`. The binary is
again the Oct-18 build (`fdc5edf60aa100c54a4ac334714285c34be6946af0c2483c265b1dfdfabdf63e`),
**not** main tip `b1dd22d`.

Unlike §7 and §7.1, the screenshots **are committed** this time, under
`docs/pi-gadget-check/state/` (criterion c4). `.gitignore` line 2 is `*.jpg`;
the files were added with `git add -f` and `.gitignore` was not touched.

**State before / after (this session):**

| Item | Before (2026-12-21 17:00:54 JST = 08:00:54 UTC) | After (2026-12-21 17:10:39 JST = 08:10:39 UTC) |
|---|---|---|
| `tailvision` service main PID (`systemctl show -p MainPID`) | `MainPID=704` | `MainPID=704` (equal) |
| `NRestarts` / `ActiveState` / `ActiveEnterTimestamp` | `0` / `active` / `Thu 2026-10-29 09:58:10 JST` | `0` / `active` / `Thu 2026-10-29 09:58:10 JST` (equal) |
| sha256 of `/usr/local/bin/tailvision` | `fdc5edf60aa100c54a4ac334714285c34be6946af0c2483c265b1dfdfabdf63e` | `fdc5edf60aa100c54a4ac334714285c34be6946af0c2483c265b1dfdfabdf63e` (equal) — the Oct-18 binary, not `b1dd22d` |
| Pi UDC `20980000.usb`; `/dev/hidg0`, `/dev/hidg1` | `not attached`; both nodes present | `not attached`; both present |
| AM62P `lsusb -d 1d6b:0104` (at 08:01:04, 08:08:21, 08:12:17 UTC) | **absent** (no output, `rc=1`) | **absent** (no output, `rc=1`, 08:12:17 UTC) |
| AM62P `/sys/class/hidraw`, `/sys/bus/hid/devices` | both empty (rc=0, no entries) | both empty |
| AM62P input nodes | event0 `gpio-keys`, event1 `tps65219-pwrbutton`, event2 `ilitek_ts` (3 entries in `/proc/bus/input/devices`) | same 3 |
| AM62P OTG `31000000.usb` | debugfs `mode` `device`, `link_state` `Disconnected`, UDC `not attached` | same; `dmesg` still shows only the boot-time hub enumerations |
| AM62P demo (container `slint-fx-demo`, `slint-fx-am62p:test`) | Up 2 h; **start screen** — Shader Effects page, the glowing framed card, Pixelate card with caption, CRT and Magnifier cards, glass Intensity bar at the bottom ([before-full.jpg](pi-gadget-check/state/before-full.jpg), [before-region.jpg](pi-gadget-check/state/before-region.jpg)) | Up 2 h; **the same start screen, never left** ([after-region.jpg](pi-gadget-check/state/after-region.jpg)) |

Raw command outputs (`set -x` ssh traces):
[`state/pi-before.txt`](pi-gadget-check/state/pi-before.txt),
[`state/pi-after.txt`](pi-gadget-check/state/pi-after.txt),
[`state/am62p-before.txt`](pi-gadget-check/state/am62p-before.txt),
[`state/am62p-mid.txt`](pi-gadget-check/state/am62p-mid.txt),
[`state/am62p-after.txt`](pi-gadget-check/state/am62p-after.txt);
[`state/screenshot-replies.txt`](pi-gadget-check/state/screenshot-replies.txt)
holds every `take_screenshot` call's arguments, reply line, byte count and
sha256. The committed JPEGs are byte-identical to what the tool returned
except `before-full.jpg`, downscaled from 2149×1536/420 411 B to
1280×915/178 002 B (the others were already ≤ 1280 px wide and ≤ 72 KB);
the originals' sha256 values in `screenshot-replies.txt` match them.

**Screenshots (all six committed):**

| File | Call (UTC) | Reply (abridged) | Content |
|---|---|---|---|
| [before-full.jpg](pi-gadget-check/state/before-full.jpg) | `{}` | 08:04:27 — `2149x1536 … fills 21%` | Whole LCD, start page: framed card ("Slint ShaderEffect"), Pixelate card right of it, CRT and Magnifier cards below, Intensity glass bar |
| [before-screen2.jpg](pi-gadget-check/state/before-screen2.jpg) | `{"screen":2,"output_width":1000,"quality":60}` | 08:05:04 — `1000x1385 … screen 2 of 2` | Right column of the page only (Pixelate, Magnifier) |
| [before-region.jpg](pi-gadget-check/state/before-region.jpg) | `{"region":[1300,950,4050,2592],"output_width":1000,"quality":60}` | 08:05:24 — `1000x765 … fills 15%` | Same crop family as A/F above: framed card, Pixelate, CRT, Magnifier, Intensity bar — the **start screen** |
| [after-full.jpg](pi-gadget-check/state/after-full.jpg) | `{}` | 08:08:57 — `890x1188 … fills 8%` | Default detection again chose only the right column (like R2 in §7.1), not the whole panel |
| [after-screen2.jpg](pi-gadget-check/state/after-screen2.jpg) | same as before-screen2 | 08:09:27 — `1000x336 … screen 2 of 3` | A bottom strip only — the numbering/crop instability of §7 again ("2 of 2" → "2 of 3" between calls) |
| [after-region.jpg](pi-gadget-check/state/after-region.jpg) | same as before-region | 08:09:46 — `1000x764 … fills 15%` | Same page, same scroll position and same corners as before-region (TL 1837,1034 vs 1824,1033); only the animated shader content (magnifier lens, dots) differs |

**The AM62P demo was on its start screen at the beginning of the session and was
returned to — in fact never left — that same screen, as the before/after
screenshots show** (no input could reach it: there is no HID device on the host;
the `slint-fx-demo` container was not touched).

**Received HID events: none, because no HID device exists on the host.** The
received columns of §8–§10 stay "none", the pixel mapping error stays not
measurable, and no event could be lost or stuck (no actions were sent). Plan
#547's `gadget-recheck3` at 06:35 UTC (§5.10 of the second part) found the same
rig state ~1.5 h before this session; the cable/port fault of "Still needed, on
site" above stands.

**Handoffs (this session):** nothing new for the owners of `src/gadget.rs` and
`src/touch.rs` — the Oct-18 gadget code was again never exercised, so the
code-review faults stay untested on hardware. For the planner: c4's evidence is
now the committed before/after screenshots and the table above; the gates
(`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
`cargo test`) were re-run at this commit (host, no devices).

## 8. Results: touch

Columns as planned in sections 2 and 5. The screenshots were taken with
`output_width=1000` only, so the heights were 559 (`screen=2`) and 767 (region),
not the 600 planned in 5.3. The tap arguments are the same fractions (2 %, 50 %,
98 %) of the real size. The expected digitizer value is `round(x/ow·32767)`,
`round(y/oh·32767)` (5.1). Expected panel px (a) = `X/32767·1024`, `Y/32767·600`, the
point the unit would send the finger to. (b) = the LCD point that the screenshot
pixel actually shows. It is computed with two homographies: the screenshot's corners
(E or F) to the camera frame, and the whole-LCD corners of the `capture_debug` frame
to 1024×600. In brackets: |(a) − (b)| in px, the mapping error a user of this method
*would* get if the gadget worked. This is a prediction from geometry, not a
measurement, and accurate to roughly ±15 px (corner jitter between calls).

Received columns for every row: **received ABS X/Y: none** (0 events on event0–2, and
no tailvision input node exists). Received panel px: –. Measured error: not
measurable. BTN_TOUCH down/up: none/none. Lost/stuck on the host: nothing received,
so nothing lost or stuck there (section 10).

### 8.1 `screen=2` (last screenshot before: E, 1000×559; after: F)

| ID | action | MCP args | expected digitizer | expected panel px (a) | (b) point shown [\|a−b\| px] | MCP reply (UTC) | received |
|---|---|---|---|---|---|---|---|
| S-P1 | tap top-left 2 % | `{"x":20,"y":11}` | 655, 645 | 20.5, 11.8 | 26, 4 (9) | 19:37:06 error `write /dev/hidg0 … os error 108` | none |
| S-P3 | tap top-right 2 % | `{"x":980,"y":11}` | 32112, 645 | 1003.5, 11.8 | 648, 4 (355) | same error | none |
| S-P9 | tap bottom-right 2 % | `{"x":980,"y":548}` | 32112, 32122 | 1003.5, 588.2 | 654, 298 (454) | same error | none |
| S-P7 | tap bottom-left 2 % | `{"x":20,"y":548}` | 655, 32122 | 20.5, 588.2 | 1, 295 (294) | same error | none |
| S-P5 | tap centre | `{"x":500,"y":280}` | 16384, 16413 | 512.0, 300.5 | 331, 147 (238) | same error | none |
| S-P2 | tap top edge, middle | `{"x":500,"y":11}` | 16384, 645 | 512.0, 11.8 | 336, 4 (176) | same error | none |
| S-P6 | tap right edge, middle | `{"x":980,"y":280}` | 32112, 16413 | 1003.5, 300.5 | 651, 147 (384) | same error | none |
| S-P8 | tap bottom edge, middle | `{"x":500,"y":548}` | 16384, 32122 | 512.0, 588.2 | 326, 296 (346) | same error | none |
| S-P4 | tap left edge, middle | `{"x":20,"y":280}` | 655, 16413 | 20.5, 300.5 | 14, 146 (154) | 19:37:12 same error | none |

### 8.2 `region=[1300,950,4050,2592]` (last screenshot before: F, 1000×767; after: G)

| ID | action | MCP args | expected digitizer | expected panel px (a) | (b) point shown [\|a−b\| px] | MCP reply (UTC) | received |
|---|---|---|---|---|---|---|---|
| R-P1 | tap top-left 2 % | `{"x":20,"y":15}` | 655, 641 | 20.5, 11.7 | 313, 129 (316) | 19:37:36 error `write /dev/hidg0 … os error 108` | none |
| R-P3 | tap top-right 2 % | `{"x":980,"y":15}` | 32112, 641 | 1003.5, 11.7 | 1016, 132 (121) | same error | none |
| R-P9 | tap bottom-right 2 % | `{"x":980,"y":752}` | 32112, 32126 | 1003.5, 588.3 | 1015, 595 (14) | same error | none |
| R-P7 | tap bottom-left 2 % | `{"x":20,"y":752}` | 655, 32126 | 20.5, 588.3 | 329, 617¹ (310) | same error | none |
| R-P5 | tap centre | `{"x":500,"y":384}` | 16384, 16405 | 512.0, 300.4 | 678, 371 (180) | same error | none |
| R-P2 | tap top edge, middle | `{"x":500,"y":15}` | 16384, 641 | 512.0, 11.7 | 674, 131 (201) | same error | none |
| R-P6 | tap right edge, middle | `{"x":980,"y":384}` | 32112, 16405 | 1003.5, 300.4 | 1016, 366 (67) | same error | none |
| R-P8 | tap bottom edge, middle | `{"x":500,"y":752}` | 16384, 32126 | 512.0, 588.3 | 681, 606¹ (170) | same error | none |
| R-P4 | tap left edge, middle | `{"x":20,"y":384}` | 655, 16405 | 20.5, 300.4 | 322, 377 (311) | same error | none |
| R-W1 | swipe right → left over the Magnifier card | `{"x1":700,"y1":600,"x2":300,"y2":600,"duration_ms":400}` | 22937,25633 → 9830,25633 | 716.8,469.4 → 307.2,469.4 | 822,506 → 535,513 (111 / 232) | same error | none |
| R-L1 | long press (hold 900 ms) on the Magnifier card | `{"x":730,"y":580,"hold_ms":900}` | 23920, 24778 | 747.5, 453.7 | 843, 493 (103) | 19:37:43 same error | none |

¹ Slightly below the panel (y > 600): the region detection's bottom-left corner lies
a little outside the whole-LCD quad, which is within the corner jitter.

Not run (planned in 5.3 but dropped to keep the session short once the first call
showed that nothing could arrive): the exact-edge taps E1–E4, the default-hold tap
T0 as a separate row, and the vertical swipe W2. They would have failed the same way.

## 9. Results: keyboard

All calls were made after screenshot F (04:37:33 JST) and before G (04:38:09). The
AM62P showed the start page before and after. Received events: **none** on event0–2
for every row (the AM62P has no keyboard input device from the gadget). Expected
values are those of 6.1/6.2.

| ID | action | MCP args | expected usage + modifier | expected `KEY_*` | MCP reply (UTC) | received events | modifier seen | lost/stuck | before/after |
|---|---|---|---|---|---|---|---|---|---|
| Y1 | type text, 19 characters | `{"text":"Hello, World! 123 ~"}` | per 6.1 (19 press/release pairs, 4 with 0x02) | per 6.1 | 19:37:43 error `write /dev/hidg1 (is the USB cable plugged into a host?): Cannot send after socket shutdown (os error 108)`; no `typed N of M` | none | – | nothing received; no stuck key on the host (no device) | F / G |
| K1 | Enter | `{"key":"enter"}` | 0x28, 0x00 | `KEY_ENTER` | same error | none | – | as Y1 | F / G |
| K2 | Backspace | `{"key":"backspace"}` | 0x2A, 0x00 | `KEY_BACKSPACE` | same error | none | – | as Y1 | F / G |
| K3 | Tab | `{"key":"tab"}` | 0x2B, 0x00 | `KEY_TAB` | same error | none | – | as Y1 | F / G |
| K7 | Up | `{"key":"up"}` | 0x52, 0x00 | `KEY_UP` | same error | none | – | as Y1 | F / G |
| K6 | Down | `{"key":"down"}` | 0x51, 0x00 | `KEY_DOWN` | same error | none | – | as Y1 | F / G |
| K5 | Left | `{"key":"left"}` | 0x50, 0x00 | `KEY_LEFT` | same error | none | – | as Y1 | F / G |
| K4 | Right | `{"key":"right"}` | 0x4F, 0x00 | `KEY_RIGHT` | same error | none | – | as Y1 | F / G |
| K12 | Shift+A (harmless modifier combo) | `{"key":"a","modifiers":"shift"}` | 0x04, 0x02 | `KEY_LEFTSHIFT`+`KEY_A` | same error | none | not seen | as Y1 | F / G |
| K8 | Ctrl+A | `{"key":"a","modifiers":"ctrl"}` | 0x04, 0x01 | `KEY_LEFTCTRL`+`KEY_A` | 19:37:48 same error | none | not seen | as Y1 | F / G |

Not run: K9 (Shift+Tab), K10 (`"A"` as a key name, H4) and K11 (Ctrl+Shift+A), for the
same reason as in 8.2. No key that can quit the demo or switch VT was sent.

## 10. Lost or stuck events

**Counts on the AM62P.** `evtest` ran on event0, event1 and event2 (no grab) with
`dmesg -w`, from 19:33:44 to 19:38:20 UTC (04:33:44–04:38:20 JST), covering all 31 calls.

| | Sent (MCP calls) | Received on the AM62P |
|---|---|---|
| touch (`tap` ×19 incl. one 900 ms hold, `swipe` ×1), `screen=2` and region | 20 calls, all returned an error | 0 `BTN_TOUCH` down, 0 up, 0 ABS events |
| keyboard (`type_text` ×1, `press_key` ×10) | 11 calls, all returned an error | 0 key press, 0 release, 0 `MSC_SCAN` |
| new USB/HID/input devices (5 s poll) | – | 0 (55 polls, always `lsusb=3 hid=0`, event0–2) |
| kernel lines (`dmesg -w`) in the window | – | 37, all `wlan: … SCAN` lines; 0 USB/HID lines |

**Stuck state.** None on the AM62P: there is no tailvision input device there that
could hold a touch or a key. On the Pi side, the old code (`63de719` `Gadget::tap`,
`swipe`, `key`, `type_text`) returns on the first failed write with `?`. With the UDC
`not attached`, f_hid rejects the very first write (ESHUTDOWN), so nothing is queued
and no down/press can be left behind. This cannot be proved from user space
(`/dev/hidg*` and debugfs are root-only).

**Why ESHUTDOWN, and what changed since the earlier attempt.** An earlier attempt of
this item (2026-12-17 01:13–01:32 JST; its result was not merged) saw the UDC
`configured` and every write failing with **EAGAIN (os error 11)**: dwc2 refuses IN
requests while the link is not active (bus suspended, or no SOFs). The Pi's kernel log
then has `dwc2 20980000.usb: new device is full-speed` twice at 2026-12-17 10:57 JST,
with no `new address` after it: a bus reset or disconnect with no enumeration. Since
then the UDC reads `not attached` and f_hid returns **ESHUTDOWN (os error 108)**
because its endpoint is disabled. On the AM62P (rebooted since then) nothing about it
shows. Together:

* the last enumeration of the Pi by any host was 2026-12-14 17:27 JST (`new address 11`);
* the AM62P booted ≈ 35 min before this run, and a host port would have
  enumerated the Pi again then: the Pi logged nothing;
* `lsusb` on the AM62P has never shown `1d6b:0104` in any run (2026-12-14, 2026-12-17,
  2026-12-21).

So the Pi's USB data port is **not on an active host port of this AM62P**: it is
unplugged, on a power-only port or cable, or on the Verdin's OTG port. Which of these
cannot be told without a look at the cable; this task had no physical access.

**Not run, and why:**

* Received ABS/KEY values, `BTN_TOUCH` timing, the long-press duration, the swipe
  report count, the mapping error measured in px, the fuzz effects (H3), the modifier
  order (H6): nothing arrived (see above).
* `lsusb -v` of the gadget, the AM62P's view of the report descriptors
  (`/sys/bus/hid/devices/*/report_descriptor`) and the bound driver: the device does not
  exist on the AM62P, so there was nothing to read. The expected descriptors in
  section 3 stay unconfirmed on hardware.
* Returning the demo to its start screen by taps: not needed, because the demo never
  left it (screenshots A, F, G).

### 10.1 Mapping error summary

| Method | Points | Received | Mean error px | Max error px |
|---|---|---|---|---|
| `screen=2`, measured | 9 (P1–P9) | 0 | **not measurable** (no event received) | **not measurable** |
| `region=[1300,950,4050,2592]`, measured | 9 (P1–P9) + W1, L1 | 0 | **not measurable** | **not measurable** |
| `screen=2`, predicted from geometry, P1–P9 (\|(a)−(b)\| of 8.1) | – | – | 268 px (prediction) | 454 px (P9) (prediction) |
| region, predicted from geometry, P1–P9 (8.2) | – | – | 188 px (prediction) | 316 px (P1) (prediction) |

The two "predicted" rows are not measurements. They are the errors that the
whole-display scaling of H1 would cause on this rig today. They come from the
corners detected in screenshots E and F and in the `capture_debug` frame. Both
are large because neither method today crops the whole LCD (section 7, geometry
caveats). Only points near a corner that the crop shares with the LCD come
close: `screen=2` P1 (9 px), region P9 (14 px).

**Durations.** Total device session 04:31:24–04:38:43 JST (7 min 19 s). The 9
`screen=2` taps took 6 s, the 11 region taps, swipe and long press 8 s, and the 11
keyboard calls 5 s (each call fails at once). The 5 screenshots and 1 `capture_debug`
took ≈ 230 s together, 20–35 s per screenshot.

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
   *Status 2026-12-23: fixed in `src/gadget.rs` (single characters go to `ascii_to_usage`
   unchanged; named keys stay case-insensitive). Tests:
   `gadget::tests::key_name_uppercase_letter_keeps_shift`, `hid_tests::single_character_keys`.
   Host tests only, not run on a board: no Pi Zero is free.*
5. **H5: `type_text` skips `\r`, `\b`, ESC and DEL silently**, only the count in the reply
   shows it. `\b` could map to Backspace and `\r` to Enter. Static, not yet seen on
   hardware.
   *Status 2026-12-23: fixed in `src/gadget.rs`: `ascii_to_usage` maps `\b` to Backspace
   (0x2A), `\r` to Enter (0x28), ESC to Escape (0x29) and DEL to Delete (0x4C), and the
   new `text_to_usages` makes `\r\n` one Enter; the reply counts both characters as typed.
   Tests: `gadget::tests::control_characters_map_to_their_keys`,
   `gadget::tests::crlf_is_one_enter_and_lone_cr_is_enter`,
   `sequence_tests::type_text_maps_backspace_and_crlf` (report sequence for `"a\bb\r\n"`).
   Host tests only, not run on a board: no Pi Zero is free. Handoff for `src/main.rs`
   (held by #582): the `type_text` tool description ("newline = Enter, tab = Tab; other
   characters are skipped") and the server instructions ("\\n is Enter, \\t is Tab,
   anything else is skipped") are now incomplete; add backspace, CR/CRLF, ESC, DEL.*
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

**Status of H1–H7 after the device session (2026-12-21):** none of them could be
confirmed or refuted on hardware, because no report reached the AM62P (section 10).
They stay static findings. For H1, the size of the error on this rig was computed
from the camera geometry, not measured (8.1, 8.2, 10.1). A `screen=2` tap would
land 268 px off on average and 454 px at most on the 1024×600 panel; a tap with
the region of this plan would land 188 px off on average and 316 px at most. The
region is affected too because today's region box does not hold the whole LCD.

Device-found faults, seen on the Oct-18 binary (`fdc5edf6…`). The same code is in
`b1dd22d` (`src/gadget.rs` `send`, `tap`, `key` are unchanged); none of this was
run on main:

* **D1: one error text for different gadget states (`src/gadget.rs`,
  `Gadget::send`).** Evidence: on 2026-12-17 all calls returned
  `write /dev/hidg0 (is the USB cable plugged into a host?): Resource temporarily unavailable (os error 11)`
  while the UDC state read `configured`. On 2026-12-21 all 31 calls returned the same
  hint with `Cannot send after socket shutdown (os error 108)` while the UDC read
  `not attached`. The hint fits the second case but is wrong for the first: there
  the host had suspended the bus, or stopped polling it, and the cable was not the
  cause. Proposal: read `/sys/class/udc/<udc>/state` (world-readable; `pi` could read
  it here) and put it in the error. Map `EAGAIN` to "host has suspended or is not
  polling the gadget" and `ESHUTDOWN` to "no USB host attached". Optionally report
  the UDC state in a status tool, so that an agent learns before it taps that input
  cannot arrive.
* **D2: no release after a failed write (`Gadget::tap`, `swipe`, `key`, `type_text`).**
  Each function returns with `?` on the first failed report. If a down/press report
  is accepted and a later move/up/release report fails, nothing ever sends the
  release, and the host keeps a stuck touch or a held key with its modifier. That
  happens when the link suspends or detaches in the middle of a call; a host reset
  like the one at 2026-12-17 10:57 JST is enough. Not triggered in this run, because
  the first write already failed every time (section 10). So this is a code path
  that the hardware conditions seen here can reach, not an observed stuck key.
  Proposal: on an error after a successful down/press, try one best-effort all-zero
  report (touch tip=0, keyboard all zero) before returning the error.
* **D3: a success reply means "accepted by the UDC", not "seen by the host".**
  Evidence from the earlier plan-#489 run (2026-12-14 16:27 JST, same binary): `tap`
  and `type_text` replied success while the AM62P had no tailvision device and got
  0 events. Nothing in the unit tells which host it is attached to. Proposal: document
  that a success reply is no proof of delivery (the tool text already asks for a
  screenshot after each action).
* **D4 (for `src/touch.rs` / `src/main.rs` `point()`, with H1): the partial-crop
  error is real on this rig.** Evidence: the `capture_debug` of 04:36 JST (section 7)
  shows the default detection finding the whole LCD, while `screen=2` returned two
  different partial crops 2 minutes apart, and the region crop lacks the top and
  the left of the panel. Every `tap` after such a screenshot is scaled to the whole
  display (5.1), so the predicted landing error is 9–454 px (10.1). A fix would map
  screenshot pixels through the crop's corners and the whole-panel corners (the
  `frame_coords` homography already exists), or warn in the reply when the crop is
  not the default detection.

Not a code fault, for the farm/rig owner (not #520): the Pi's USB data port is not
connected to an active host port of verdin-am62p (section 10). Until that is fixed
on site, no end-to-end gadget test can run on this pair. The region box of the
resource description (`[1300,950,4050,2592]`) also needs updating: it cuts off the
top of the LCD, which today starts at y ≈ 807.

## Notes for the planner

* The checking of `63de719` against the binary is by symptoms only; the binary's
  build tree is not on this host. A read-only `strings` check on the Pi is the one extra
  confirmation (section 1).
* Main's HID path equals the old one, so a hardware result for the old binary also
  describes the HID path of `b1dd22d`; the claim that `b1dd22d` runs correctly on the unit
  needs a swap, which needs root on the Pi and is not part of this check.

---

## Appendix: earlier board check on the same Oct-18 binary (2026-12-14)

Kept from main (it had landed in this file before the host-prep text); it is a device run, not part of the expected values above.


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
`unavailable: connecting to serial-am62p.example-tailnet.example.invalid:35933 timed out`, so no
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
- **Status: §1-§4 are expected values derived from the code. §5 holds the
  board session of 2026-12-21 04:56-04:59 JST (item gadget-board), which was
  BLOCKED: the AM62P had no USB host session with the gadget.** Its only OTG
  port is in device role, the Pi's UDC reads `not attached`, and every
  tap/swipe/type_text/press_key failed on the Pi with ESHUTDOWN (os error
  108). The host-side checks are NOT RUN. The gadget-side configfs values
  were read and match §2 byte for byte. Details and verdicts are in §5; the
  rig handoff is in §5.11. §5.13 keeps the summary of the earlier device
  session of the same day (item gadget-run, plan #534), whose full record is
  part 1, sections 7–10.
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

- Session: 2026-12-21 04:56:49-04:59:37 JST (2026-12-20 19:56-19:59 UTC),
  item gadget-board of plan #547, workspace on main `47cd4b0`. Installed
  binary sha256 `fdc5edf60aa100c54a4ac334714285c34be6946af0c2483c265b1dfdfabdf63e`.
- Units: `tailvision-am62p` (Pi Zero W, ssh `pi`, its MCP server) and
  `verdin-am62p` (ssh `torizon`: `Linux verdin-am62p-08641335 6.6.138-7.6.1
  #1-Torizon SMP PREEMPT Fri May 8 07:27:41 UTC 2026 aarch64`, Torizon OS
  `7.6.1+build.38 (scarthgap)`). The AM62P had been up 1 h 01 min at the
  start, so it booted at about 18:56 UTC.
- An earlier attempt of this item (2026-12-19 19:25-19:32 JST, with a
  recheck at 20:18 JST after an AM62P reboot; branch
  `connected/01a28fad-…`, not merged) found the same state as this session.
  Its findings are summed up in §5.10.

**Outcome in one line: BLOCKED. The AM62P had no USB host session with the
gadget.** The AM62P's only OTG port (`USB_1`, `31000000.usb`) sits in
*device* role with VBUS off and its link `Disconnected`, and the Pi's UDC
reads `not attached`. Every gadget write failed on the Pi with `Cannot send
after socket shutdown (os error 108)`, so no HID report left the Pi and none
of the host-side checks could run. The Pi's own gadget (configfs) matches §2
byte for byte. Both devices and the demo screen were left as found.

### 5.0 Before (step 0)

Pi (`ssh pi@tailvision-am62p`, read only), 04:56:49 JST:

| Item | Value |
|---|---|
| `/usr/local/bin/tailvision` | 5 377 608 bytes, mtime `2026-10-18 01:59:07.152308910 +0900`, sha256 `fdc5edf60aa100c54a4ac334714285c34be6946af0c2483c265b1dfdfabdf63e` |
| `systemctl show tailvision -p MainPID,ActiveEnterTimestamp,NRestarts` | `MainPID=704`, `NRestarts=0`, `ActiveEnterTimestamp=Thu 2026-10-29 09:58:10 JST` (up 52 days 18:58) |
| `/sys/class/udc/20980000.usb/state` | **`not attached`** (`current_speed` `full-speed`, left over from the last bus reset) |
| configfs `UDC` file | `20980000.usb`: the gadget is still bound to the UDC |
| Last `dwc2` lines in `dmesg` | `[4001324.559218] … new address 11` (2026-12-14, the last enumeration by any host), then `[4237137.156200]` / `[4237137.277313] … new device is full-speed` (2026-12-17, two bus resets with no address). Nothing since, and nothing at the AM62P's boot an hour earlier |
| `ls -A ~` | `.bash_logout .bashrc .profile .ssh glt glt2` |
| `ls -A /tmp` | `q3d.jpg q3d2.jpg tailvision` + three `systemd-private-*` dirs (none from this session) |

AM62P (`ssh torizon@verdin-am62p`), 19:56:52 UTC:

| Item | Value |
|---|---|
| `id` | `uid=1000(torizon)`, groups include `input` (so `/dev/input` is readable), `sudo` and `docker`. `sudo -n` was used only for read-only debugfs reads (§5.1) |
| Demo | docker container `slint-fx-demo` (image `slint-fx-am62p:test`, process `/app/shader-effects`, PID 1203), up about an hour. No weston or other compositor process: the demo drives the display itself |
| Current VT | `/sys/class/tty/tty0/active` → `tty1` |
| Display | `/sys/class/drm/card0-LVDS-1/modes` → `1024x600` |
| `lsusb` | only `1d6b:0002` root hub, `0424:2744` Microchip hub, `0424:2740` its hub controller |
| `/proc/bus/input/devices` | 3 devices: `gpio-keys`, `tps65219-pwrbutton`, `ilitek_ts` (the LCD's own touch panel) |
| `/sys/bus/hid/devices` | empty |
| Tools present | `evtest`, `usbhid-dump`, `udevadm`, `od`, `hexdump`. **No `libinput`** binary |

Before picture: `take_screenshot region=[1300,950,4050,2592]` (output_width
1000) → **1000x765**, corners (Auto) TL=(1834,1027) TR=(3391,1121)
BR=(3269,2376) BL=(1669,1992), fills 15 %. It caught only the right two
columns of cards (Glow, Pixelate, CRT, Magnifier), not the whole LCD: the
camera has moved since the December survey, and the region box no longer
frames the LCD alone. The manual corners the earlier attempt read off
`capture_debug`, `manual_corners=[[1290,806],[3392,889],[3187,2484],[1083,1885]]`
with `output_width=1024 output_height=600`, still frame the whole LCD
(fills 24 %):

> Slint **"Shader Effects"** page: the title and the line "WGSL fragment
> shaders sample Slint elements. Hover or touch the ripple and the lens, and
> see the page through the glass bar." Six cards in two rows: Ripple,
> **Glow (with its glowing green frame)**, Pixelate on top; Transition, CRT,
> Magnifier below (labels cut by the bottom edge). The glass bar with the
> **Intensity slider at about 75 %** overlaps the bottom centre. No dialog,
> no text field, no focus marker.

### 5.1 Host descriptors (lsusb -v, dmesg): NOT RUN on the host

The AM62P never enumerated the gadget. There was no `1d6b:0104` device for
`lsusb -v -d 1d6b:0104`, no hid-generic binding, and no input nodes for
`udevadm info`.

The cause, read on the AM62P (read only; debugfs through `sudo -n cat`):

```text
/sys/class/udc/                                  31000000.usb   (state: not attached)
/sys/kernel/debug/usb/31000000.usb/mode          device
/sys/kernel/debug/usb/31000000.usb/link_state    Disconnected
/sys/kernel/debug/gpio:
  gpio-578 (SODIMM_161 |id                 ) in  hi
  gpio-689 (SODIMM_155 |regulator-usb0-vbus) out lo
/sys/class/usb_role/*/role                       (none: no role attribute)
dmesg | grep -iE 'usb|hid'                       only the boot-time hub enumeration (10.9-11.9 s)
```

The earlier attempt also read the device tree: `usb@31000000` has
`dr_mode otg`, the connector is `gpio-usb-b-connector` labelled `USB_1`,
and the host bus `usb@31100000` (`dr_mode host`) carries the on-board
USB2744 hub. So `USB_1`, the AM62P's only OTG port, is a USB **device**:
the ID pin is high (no OTG adapter seen) and VBUS is off. A Pi gadget
cabled into `USB_1` faces another peripheral. A Pi cabled into one of the
hub's host ports would have enumerated and shown up in `lsusb`. Which
connector the Pi's cable goes to cannot be seen: the camera sees only the
LCD and part of the desk.

Gadget side instead (Pi configfs, read only,
`/sys/kernel/config/usb_gadget/tailvision`). This session re-read `UDC`,
the IDs, the serial, the `c.1` links and both report descriptors; the other
rows are from the earlier attempt's read of the same configfs, which has not
been rebuilt since (the service has not restarted):

| Field | Read | §2.1 expected | |
|---|---|---|---|
| idVendor:idProduct | `0x1d6b:0x0104` | `1d6b:0104` | match |
| bcdDevice / bcdUSB | `0x0100` / `0x0200` | same | match |
| bDeviceClass | `0x00` | per interface | match |
| manufacturer | `Signal Slot Inc.` | same | match |
| product | `tailvision` | same | match |
| serialnumber | `tailvision-am62p` | hostname | match |
| configuration / MaxPower | `touch + keyboard` / `500` | same | match |
| functions linked in `c.1` | `hid.keyboard`, `hid.touch` (2) | 2 HID | match |
| hid.touch | protocol 0, subclass 0, report_length 5 | 0/0/5 | match |
| hid.keyboard | protocol 1, subclass 1, report_length 8 | 1/1/8 | match |
| `max_speed` | `super-speed-plus` (the configfs default; tailvision does not write it) | not in §2 | note only |

These are the values the unit *offers*. The host's view (enumerated strings,
interface numbers, endpoint addresses, speed, udev ID_INPUT_* properties)
could not be observed.

### 5.2 HID report descriptors as read: gadget side only

`od -An -tx1 -v …/functions/hid.{touch,keyboard}/report_desc` on the Pi,
this session:

```text
touch (45 bytes):
05 0d 09 04 a1 01 09 22 a1 02 09 42 15 00 25 01 75 01 95 01 81 02 95 07 81 03
05 01 09 30 26 ff 7f 75 10 95 01 81 02 09 31 81 02 c0 c0
keyboard (63 bytes):
05 01 09 06 a1 01 05 07 19 e0 29 e7 15 00 25 01 75 01 95 08 81 02 95 01 75 08
81 03 95 05 75 01 05 08 19 01 29 05 91 02 95 01 75 03 91 03 95 06 75 08 15 00
25 65 05 07 19 00 29 65 81 00 c0
```

Both are byte-identical to §2.2. The touch descriptor has `95 07 81 03`
after the tip switch (no "In Range", so the `0961fc4` fix is in) and no MT
usages, and the keyboard is the 63-byte boot keyboard. So the live gadget is
the one the §1 code writes (post-`0961fc4`, consistent with the Oct-18
tree, and the same as main). The host's copy (`usbhid-dump`,
`/sys/class/hidraw/*/device/report_descriptor`) could not be read: there is
no HID device on the AM62P.

### 5.3 Touch: corners and centre: NOT RUN

The taps went to the 1024x600 manual-corner screenshot (§5.0). Each failed
on the Pi before any report left it:

| Call (04:57:53-54 JST) | Reply |
|---|---|
| `tap(512, 300)` (centre) | error `write /dev/hidg0 (is the USB cable plugged into a host?): Cannot send after socket shutdown (os error 108)` |
| `tap(0, 0)` (top-left corner) | the same error |
| `tap(1100, 300)` | error `(1100, 300) is outside the 1024x600 screenshot` (the §3.1 range check works) |

The error replies carry no digitizer values, so even the Pi-side mapping
could not be compared with §3.2. (Plan #489's run on 2026-12-14, when the
UDC was still `configured`, did compare it: `tap(1225,866)` on 2450x1732 →
`digitizer (16384, 16384)`, as predicted.) The other three corners were not
sent, because the result could only be the same error. The AM62P display
resolution for the mapping is `1024x600` (`/sys/class/drm/card0-LVDS-1/modes`).

### 5.4 Touch: tap: NOT RUN

No report reached the host (§5.3). `evtest --grab` needs an input node, and
there was none.

### 5.5 Touch: swipe: NOT RUN

`swipe(100,300 → 900,300)` → `write /dev/hidg0 (is the USB cable plugged
into a host?): Cannot send after socket shutdown (os error 108)`.

### 5.6 Keyboard: type_text: NOT RUN

`type_text("a")` → `write /dev/hidg1 (…): Cannot send after socket shutdown
(os error 108)`. `type_text("é")` → `typed 0 of 1 characters`: a skipped
non-ASCII character writes nothing, so the call "succeeds", as §4.3 says.
The 95 printable characters, `\n` and `\t` were not sent: each call would
fail on its first write. Keys received: 0 of 97; missing, wrong or stuck:
not measurable.

### 5.7 Keyboard: press_key and modifiers: NOT RUN

| Call | Reply |
|---|---|
| `press_key("esc")` | error `write /dev/hidg1 (…): Cannot send after socket shutdown (os error 108)` |
| `press_key("f13")` | error `unknown key "f13"` (matches §4.4) |
| `press_key("a", modifiers="hyper")` | error `unknown modifier "hyper"` (matches §4.2) |

The validation errors come before any write, so they test the Pi side only.
No named key and no modifier combination reached the host, and none of the
dangerous combinations (ctrl+alt+F*, ctrl+alt+backspace/delete, alt+sysrq)
was sent, because there was no grab.

### 5.8 LCD effect (take_screenshot region=[1300,950,4050,2592]): NOT RUN

Nothing arrived, so nothing on the LCD could react to the gadget. Host-side
monitoring during all the calls:

- `timeout 90 udevadm monitor --kernel --subsystem-match=usb
  --subsystem-match=hid --subsystem-match=input` on the AM62P
  (19:57:48-19:59:18 UTC) printed **0 uevents**.
- A 5 s poll of the Pi's UDC state read `not attached` 18 times out of 18
  (04:57:49-04:59:15 JST).
- The AM62P's `dmesg` gained only `wlan: … SCAN` lines.
- The Pi's journal logged each failed call as `WARN … response error …
  os error 108` (ids 4, 5, 7, 8, 10) and the three validation errors (ids
  6, 11, 12).

`libinput debug-events` was not available (there is no `libinput` binary on
the AM62P). The region screenshot no longer frames the whole LCD (§5.0), so
the after picture uses the same manual corners as the before picture.

### 5.9 Restore proof

Nothing reached the AM62P, so there was nothing to undo on the demo.

| | Before (04:56:49 JST / 19:56:52 UTC) | After (04:59:34 JST / 19:59:37 UTC) |
|---|---|---|
| Pi sha256 | `fdc5edf60aa100c54a4ac334714285c34be6946af0c2483c265b1dfdfabdf63e` | same |
| Pi binary size / mtime | 5 377 608 / 2026-10-18 01:59:07.15 | same |
| Pi service | MainPID 704, NRestarts 0, since 2026-10-29 09:58:10 JST | same, `ActiveState=active` |
| Pi UDC | `not attached` | `not attached` |
| Pi `ls -A ~` / `/tmp` | as in §5.0 | identical lists (no new files) |
| AM62P `lsusb` lines / HID devices / input devices | 3 / 0 / 3 | 3 / 0 / 3 |
| AM62P demo | `slint-fx-demo` up | `slint-fx-demo` up, not restarted |
| AM62P leftover processes | none | `pgrep -a 'evtest\|libinput\|udevadm\|dmesg'` → none (the `udevadm monitor` ended by its `timeout`) |
| LCD (manual corners, 1024x600) | Shader Effects page, Glow card framed, Intensity slider at about 75 %, no dialog | same page, same Glow frame, slider in the same place. Only the animated cards differ (sparks on Transition, the Magnifier lens elsewhere), which is the demo's own animation |

Nothing was written on either device: no file, config, sysfs, configfs or
debugfs write, no restart, no package. The only root use was `sudo -n cat`
of `/sys/kernel/debug/usb/31000000.usb/{mode,link_state}` and
`/sys/kernel/debug/gpio` on the AM62P. Caps Lock was never pressed.

### 5.10 Not run

- **Every host-side check**: lsusb -v of `1d6b:0104`, the hid-generic
  binding, udev ID_INPUT_*, the report descriptors as the host read them,
  evtest/od of the gadget's event nodes, corners and centre, tap, swipe, the
  95 ASCII characters, `\n`, `\t`, the named keys, the modifiers, and the
  LCD effect. The AM62P has no USB host session with the gadget (§5.1). This
  is the fourth run that found it so:
  - 2026-12-14, plan #489: Pi `configured`, but nothing on the AM62P;
  - 2026-12-17, gadget-run: EAGAIN;
  - 2026-12-19, the earlier attempt of this item: `not attached` and
    ESHUTDOWN, unchanged after an AM62P reboot at about 20:15 JST, which did
    not even cause a bus reset on the Pi;
  - today: `not attached` and ESHUTDOWN.
- **Making a host session**: forcing `31000000.usb` into host role (a write
  to the debugfs `mode`; `/sys/class/usb_role` has no `role` attribute) or
  recabling. Neither was done: a config/sysfs write is forbidden, and there
  is no physical access.
- **evtest --grab and the ctrl+alt+F* / sysrq combinations**: there was no
  gadget node to grab, so none was sent.
- **libinput debug-events**: there is no `libinput` binary on the AM62P
  (evtest would have been used anyway).
- **Region screenshot of the whole LCD**: `region=[1300,950,4050,2592]` now
  detects only part of the LCD (§5.0). Manual corners were used instead.
- **Swap to main's binary**: `pi` has no root (pi-board-check.md:9-15, :38).
- **LicheeRV units**: their USB-C ports carry the console adapters.
- **Serial console of the AM62P**: not leased to this item.
- **Recheck 2026-12-20 22:49 UTC: still blocked** (item gadget-recheck of
  plan #547; gate only, read only, no MCP call, no tap/swipe/type_text/
  press_key sent). Raw readings:

  ```text
  Pi (ssh pi@tailvision-am62p), Mon Dec 21 07:49:26 JST 2026:
  $ cat /sys/class/udc/20980000.usb/state
  not attached
  $ cat /sys/class/udc/20980000.usb/current_speed
  full-speed
  $ dmesg | grep -i dwc2 | tail -3
  [4001324.559218] dwc2 20980000.usb: new address 11
  [4237137.156200] dwc2 20980000.usb: new device is full-speed
  [4237137.277313] dwc2 20980000.usb: new device is full-speed

  AM62P (ssh torizon@verdin-am62p), Sun Dec 20 22:49:29 UTC 2026, up 56 min:
  $ lsusb
  Bus 001 Device 001: ID 1d6b:0002 Linux Foundation 2.0 root hub
  Bus 001 Device 002: ID 0424:2744 Microchip Technology, Inc. (formerly SMSC) Hub
  Bus 001 Device 003: ID 0424:2740 Microchip Technology, Inc. (formerly SMSC) Hub Controller
  $ lsusb -d 1d6b:0104
  (no output, rc=1)
  $ sudo -n cat /sys/kernel/debug/usb/31000000.usb/mode
  device
  $ sudo -n cat /sys/kernel/debug/usb/31000000.usb/link_state
  Disconnected
  $ cat /sys/class/udc/31000000.usb/state
  not attached
  ```

  Same state as §5.1. The AM62P had rebooted again (at about 21:53 UTC) and
  the Pi's last `dwc2` line is still the 2026-12-17 bus reset, so that boot
  did not reach the Pi either. The full check (step 2) was not run; the
  rig handoff in §5.11 item 1 still stands.
- **Recheck 2026-12-21 01:00 UTC (10:00 JST): still blocked** (item
  gadget-recheck2 of plan #547; read-only gate; tap, swipe, type_text and
  press_key were not sent; the only MCP call was one `take_screenshot`).
  Pi: UDC `20980000.usb` reads `not attached` (`current_speed`
  `full-speed`), and the last `dwc2` line is still
  `[4237137.277313] … new device is full-speed` (2026-12-17). sha256 is
  `fdc5edf6…df63e`, with `MainPID=704`, `ActiveState=active` and
  `NRestarts=0`. AM62P (up 55 min): `lsusb` shows only `1d6b:0002`,
  `0424:2744` and `0424:2740`; `lsusb -d 1d6b:0104` prints nothing (rc=1).
  debugfs reads `mode` `device` and `link_state` `Disconnected`, and
  `/sys/class/udc/31000000.usb/state` reads `not attached`. In
  `/sys/kernel/debug/gpio`, `SODIMM_161 |id` is `in hi` and
  `regulator-usb0-vbus` is `out lo`. `31000000.usb-role-switch` has no
  `role` attribute. `/sys/bus/hid/devices` is empty, and the input devices
  are still only `gpio-keys`, `tps65219-pwrbutton` and `ilitek_ts`.
  `dmesg` has USB lines only for the boot-time hubs (10.9-11.9 s). The LCD
  (manual corners of §5.0, 1024x600) shows the Shader Effects page as it
  did in §5.0: Glow is framed and Intensity is at about 75 %. This is the
  same state as §5.1, so §5.11 item 1 (rig) still stands.
- **Recheck 2026-12-21 07:29 UTC (16:29 JST): no host** (item
  gadget-recheck3 of plan #547; read-only gate; tap, swipe, type_text and
  press_key were not sent, no MCP call at all). Pi: UDC `20980000.usb`
  reads `not attached`; `/dev/hidg0` and `/dev/hidg1` exist. verdin (up
  1 h 45 min): `lsusb` shows only `Bus 001 Device 001: ID 1d6b:0002 Linux
  Foundation 2.0 root hub`, `0424:2744` and `0424:2740`; `lsusb -d
  1d6b:0104` prints nothing (rc=1), so 1d6b:0104 is absent. `dmesg` has USB
  lines only for the boot-time hubs (about 11.7 s). USB_1 (31000000.usb):
  debugfs `mode` `device`, `link_state` `Disconnected`, `SODIMM_161 |id`
  `in hi`, `regulator-usb0-vbus` `out lo`, and
  `/sys/class/udc/31000000.usb/state` `not attached`. The full check
  (step 2b) was not run; §5.11 item 1 (rig) still stands.

### 5.11 Handoffs

No code fault was found, so there is nothing for plan #520 (`src/gadget.rs`,
`src/touch.rs`) and no failing-test sketch: every verdict is NOT RUN, none
is FAIL. The gadget-side values that could be read match §2 exactly.

1. **Rig (someone with physical access, or the farm owner): the gadget has
   no USB host.**
   - Symptom: tap/swipe/type_text/press_key fail on the Pi with `os error
     108` (12-19, 12-21) or `os error 11` (12-17), or "succeed" with
     nothing arriving on the AM62P (12-14). No host has enumerated the Pi
     since 2026-12-14.
   - Evidence (§5.1): the Pi's UDC is `not attached`. The AM62P's `USB_1`
     (OTG, `gpio-usb-b-connector`) is in `device` mode, with the ID pin
     high, the VBUS regulator off and the link `Disconnected`. The AM62P's
     host bus shows only its on-board hub.
   - Next step, one of:
     - plug the Pi's USB data port (the Zero W's "USB", not "PWR IN") into
       a **host** port of the Dahlia carrier (the USB2744 hub's Type-A
       ports);
     - or, if it must stay on `USB_1`, use a cable or adapter that grounds
       the ID pin (an OTG host adapter), so the connector driver switches
       `31000000.usb` to host and turns VBUS on.

     Then re-run this section unchanged, after first checking that the Pi's
     UDC reads `configured` and the AM62P's `lsusb` lists `1d6b:0104`.
   - Also fix the screenshot region: the camera has moved, and
     `region=[1300,950,4050,2592]` now frames only part of the LCD. The
     manual corners in §5.0 frame all of it.
2. **Observation for plan #520 (not a fault, no test needed):** the error
   reply of `tap`/`swipe` does not include the digitizer values it
   computed, so with no host the mapping cannot be checked from the reply.
   The reply's hint "is the USB cable plugged into a host?" is also
   misleading here: the cable may be plugged in, into a port that is not a
   host. An optional cheaper pre-check would read
   `/sys/class/udc/<udc>/state` before writing and reply "USB host not
   attached (UDC state: not attached)".

### 5.12 Verdicts

- Descriptors on the host (1d6b:0104, manufacturer, serial = hostname, two HID interfaces): **NOT RUN**. The AM62P did not enumerate the gadget. The gadget-side configfs matches: 1d6b:0104, `Signal Slot Inc.`, serial `tailvision-am62p`, hid.touch 0/0/5 + hid.keyboard 1/1/8.
- HID report descriptors: **NOT RUN** on the host. The gadget-side bytes match §2.2 exactly (45-byte touch without In Range, 63-byte boot keyboard).
- Touch corners and centre mapping: **NOT RUN**. `tap` → `os error 108` on the Pi. An out-of-range point is rejected, as expected.
- Single-finger tap: **NOT RUN**. No report left the Pi.
- Continuous swipe: **NOT RUN**. `swipe` → `os error 108`.
- All 95 printable ASCII characters under a US layout, with shift: **NOT RUN**. `type_text("a")` → `os error 108`. Non-ASCII is skipped (`typed 0 of 1`).
- press_key named keys: **NOT RUN**. `press_key("esc")` → `os error 108`. `f13` is rejected, as expected.
- Modifiers: **NOT RUN**. An unknown modifier is rejected, as expected. No combination reached the host.
- LCD effect: **NOT RUN**. Nothing arrived: 0 uevents, 0 USB/HID kernel lines.
- Restore: **PASS**. On the Pi, sha256, PID 704 and NRestarts 0 are unchanged and there are no new files. The AM62P demo is on the same page in the same state, and no process of this session is left.

### 5.13 Earlier session the same day (plan #534, item gadget-run)

This summary was §5 of the gadget-run result (2026-12-21 04:31–04:39 JST),
kept here beside the later board session above. Its section numbers refer
to its own subsections, listed below in bold.

Filled in by the device session of 2026-12-21 04:31–04:39 JST (item `gadget-run`,
plan #534). The full record is in part 1 of this file, sections 7–10 and
Handoffs. Summary per subsection:

**5.1 Host descriptors (lsusb -v, dmesg).**

The device is **not on the AM62P's bus**. `lsusb` shows `1d6b:0002`, `0424:2744`
and `0424:2740` only; there is no `1d6b:0104`, so `lsusb -v -d 1d6b:0104` had nothing
to print. `dmesg` has USB lines only for the on-board hubs at boot. On the Pi
(read-only) `/sys/class/udc/20980000.usb/state` = `not attached`.

**5.2 HID report descriptors as read.**

Not read: `/sys/bus/hid/devices` is empty on the AM62P.

**5.3 Touch: corners and centre.**

The tap calls failed on the Pi with `os error 108`, and the AM62P recorded 0 events
(part 1, 8.1 and 8.2: 18 taps at 2 % insets, the centre and the edge mid-points, via
`screen=2` and via region). Exact-edge taps were not run (part 1, 8.2).

**5.4 Touch: tap.**

The default tap and a 900 ms hold were sent; both failed on the Pi, and the AM62P
recorded 0 events.

**5.5 Touch: swipe.**

One swipe of 400 ms was sent. It failed on the Pi, and the AM62P recorded 0 events.

**5.6 Keyboard: type_text.**

`"Hello, World! 123 ~"` failed with `write /dev/hidg1 … os error 108`. There was no
`typed N of M` reply, and the AM62P recorded 0 key events.

**5.7 Keyboard: press_key and modifiers.**

Enter, Backspace, Tab, the four arrows, Shift+A and Ctrl+A all failed on the Pi.
The AM62P recorded 0 events.

**5.8 LCD effect (take_screenshot region=[1300,950,4050,2592]).**

None: the demo stayed on its start page (part 1, section 7, screenshots A, F, G).
Today the region box cuts off the top and the left of the LCD (part 1, section 7,
geometry caveats).

**5.9 Restore proof.**

The final screenshot G matches the reference A. On the unit the sha256 is still
`fdc5edf60aa100c54a4ac334714285c34be6946af0c2483c265b1dfdfabdf63e`, with
`MainPID=704` and `NRestarts=0` before and after. Nothing was changed on either
device. The evtest, dmesg and poll processes the session started on the AM62P were
stopped (`pgrep` found none afterwards).

**5.10 Not run.**

The descriptor comparison, all received-value checks, the timing checks, the 95
printable characters, `alt`/`gui` and the other named keys: the gadget is not
attached to the AM62P (part 1, section 10).

**5.11 Handoffs.**

See part 1, Handoffs: D1–D4 for #520, and the rig fault (USB data port not on an
active host port of verdin-am62p) for the farm owner.

## Scope check (c3)

Criterion c3: the plan changed nothing under `src/`, `deploy/`, `lichee/`,
`case/`, `tests/`, no `Cargo.*` and no `README*`. This section lists every
commit of plans #532/#534 and shows that none touched a forbidden path.
No commit of this plan touched a forbidden path (no exception).

Commits were found with
`git log --format='%h %ad %s' --date=short --name-only -- docs/pi-gadget-check.md docs/pi-gadget-check/`
plus a message search over `b1dd22d..HEAD` for pi-gadget-check, gadget-run,
gadget-expect, am62p-enum, gadget-code-review, hid-keycode-map and
gadget-recheck. `git log --merges b1dd22d..HEAD` is empty: history is linear,
so there are no merge commits to judge. Every commit has one parent.

| sha | date | subject | files changed | forbidden-path count |
|---|---|---|---|---|
| 7f9b255 | 2026-12-14 | docs: Pi Zero W gadget/input/RSS board check (installed Oct 18 binary) | docs/pi-gadget-check.md | 0 |
| 640c2b8 | 2026-12-17 | docs: AM62P-side gadget survey (am62p-enum) | docs/pi-gadget-check/am62p-enumeration.md | 0 |
| c762665 | 2026-12-17 | docs: static review of gadget.rs and touch.rs (gadget-code-review) | docs/pi-gadget-check/code-review.md | 0 |
| d5287b7 | 2026-12-17 | docs(pi-gadget-check): add HID usage-to-evdev map (hid-keycode-map) | docs/pi-gadget-check/hid-keycode-map.md | 0 |
| fe8a45d | 2026-12-20 | docs/pi-gadget-check.md: expected HID values for the Oct-18 binary (gadget-expect) | docs/pi-gadget-check.md | 0 |
| 5ea6337 | 2026-12-20 | docs/pi-gadget-check.md: expected host-side values for the AM62P gadget check | docs/pi-gadget-check.md | 0 |
| 246a1a1 | 2026-12-20 | docs/pi-gadget-check.md: board session 2026-12-21, blocked | docs/pi-gadget-check.md | 0 |
| 638bae5 | 2026-12-20 | docs: pi-gadget-check.md, device run 2026-12-21 (gadget-run) | docs/pi-gadget-check.md | 0 |
| 5d9d684 | 2026-12-20 | docs/pi-gadget-check.md §5.10: recheck 2026-12-20 22:49 UTC | docs/pi-gadget-check.md | 0 |
| 31abc37 | 2026-12-21 | docs/pi-gadget-check.md §7.1: recheck 2026-12-21 00:25 UTC (gadget-recheck) | docs/pi-gadget-check.md, docs/pi-gadget-check/recheck/{am62p-after,am62p-before,am62p-poll,pi-after,pi-before}.txt | 0 |
| 4717b73 | 2026-12-21 | docs/pi-gadget-check.md §5.10: recheck 2026-12-21 01:00 UTC | docs/pi-gadget-check.md | 0 |

For each of these, `git show --name-only --format=%h <sha>` lists only paths
under `docs/`, and the per-commit check

```
git show --name-only --format= <sha> -- src deploy lichee case tests Cargo.toml Cargo.lock 'README*' | wc -l
```

printed `0` for all eleven commits (7f9b255, 640c2b8, c762665, d5287b7,
fe8a45d, 5ea6337, 246a1a1, 638bae5, 5d9d684, 31abc37, 4717b73).

**Plain range result.** The literal check
`git diff --name-only b1dd22d..HEAD -- src deploy lichee case tests Cargo.toml Cargo.lock 'README*' | wc -l`
printed 199 in the plan's evaluation (207 when re-run at the tip this section
was written on, because other plans keep merging). It counts every file
changed by all commits between `b1dd22d` and the tip (hundreds of commits),
which come from other plans, not from #532/#534. None of the 11 commits above
is among the causes. Other plans' commits were not altered or reverted.

## Gates at the integration tip (c5)

This section is evidence only. It changes no README, test, source or Cargo file.

### Result at this tree (`b8a75c5`, main tip when this section was written)

| Gate | Result |
| --- | --- |
| `cargo fmt --check` | exit 0 |
| `cargo clippy --all-targets -- -D warnings` | exit 0 |
| `cargo test` | every test binary `ok`, 0 failed (`readme_record_parity`: 7 passed, 0 failed, 2 ignored) |

The two release cross-builds were not re-run for this section.

An earlier integration tip, with the README sync commit `b8a75c5` missing, failed `cargo test --test readme_record_parity` with 4 failed (`code_blocks_are_identical`, `parameter_names_are_named_in_both`, `numbers_match`, `urls_and_paths_match`). `b8a75c5` fixes that, so on a tree that contains it c5 holds.

### First commit that fails

Walked `git log --format='%h %s' b1dd22d..HEAD -- README.md README.ja.md tests/readme_record_parity.rs` (11 commits) and ran `cargo test --test readme_record_parity` at each commit that changes a README or the test:

| Commit | Result |
| --- | --- |
| `057a03b` tests: README record sections stay in step (EN/JA parity) | 9 passed |
| `df33bad` README: mark recording as planned (drops record rows) | 2 failed (`http_table_row_for_record_matches`, `tools_table_lists_record_in_both`); fixed by `7a7ba2b`, which ignores both tests |
| `7a7ba2b`, `641e9a9`, `cab3472` | 7 passed, 2 ignored |
| **`28890d6`** | **4 failed**, 3 passed, 2 ignored |
| `b8a75c5` | 7 passed, 2 ignored |

The first commit of the four failures is:

- `28890d6592b8b21356c275359f9b6c9164a843eb`
- subject: `docs: record tool, /record.mp4, /recordings, --record-dir and record mode are implemented; Lichee ttyGS0 handler, patch-s25wifimod`
- author date: 2026-12-21 07:30:18 +0000 (Tasuku Suzuki)

Reproduce with `git checkout 28890d6 && cargo test --test readme_record_parity`.

The side that drifted is README.md (Recording section), which was updated without README.ja.md (録画 section). The test prints:

```
code_blocks_are_identical:        expected the example call and reply
parameter_names_are_named_in_both: README.md lacks crop=1
numbers_match:                    only in README.md: ["1..60"]; only in README.ja.md: ["60"]
urls_and_paths_match:             README.md lacks /recordings/<name>.mp4
```

Parity stayed broken until `b8a75c5` ("sync the recording sections").

### This plan did not touch either README

`git log --format='%h %s' b1dd22d..HEAD -- README.md README.ja.md tests/readme_record_parity.rs` lists only `b8a75c5`, `28890d6`, `cab3472`, `641e9a9`, `7a7ba2b`, `df33bad`, `057a03b`, `7252731`, `8453a8a`, `e509438`, `ba56b5f` (`ba56b5f` is a deploy commit that also touches README). No `docs/pi-gadget-check*` commit is among them.

### Handoff for the README owner

On any tree that lacks `b8a75c5`, the Recording section of README.md and the 録画 section of README.ja.md must carry the same example call and reply code blocks, the parameter names `crop=1` and `reuse=1`, the path `/recordings/<name>.mp4`, and the number range `1..60` (README.ja.md had only `60`). Cherry-pick `b8a75c5`, or make the same edit in both files. Do not ignore the tests. On the current main tip nothing needs to change.

### Note on c3 and c5

c3 and c5 can pass only after a person limits them to this plan's commits, or another plan fixes the README (on main `b8a75c5` already does).
