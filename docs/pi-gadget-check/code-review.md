# Static review of src/gadget.rs and src/touch.rs (for the Pi gadget check)

Prepared for plan #534 (item gadget-code-review), host only, no hardware used.

## Scope

- **Reviewed:** `main` at `b1dd22d`: `src/gadget.rs` (1028 lines), `src/touch.rs`
  (305 lines) and their callers: the MCP handlers `tap`, `swipe`, `type_text`,
  `press_key` and `point()` in `src/main.rs`, and the geometry that
  `src/pipeline.rs` (`take_screen`, `resolve_corners`) and `src/screen.rs`
  (`rectify`, `with_margin`, `detect_in`) hand to `ScreenGeometry`.
- **The hardware runs the Oct-18 binary, not this tip.** The unit's installed
  binary (sha256 `fdc5edf6…`) is most likely built from `63de719` (2026-10-18,
  "Several screens in view: screen=N / region") or its parent `41b510c`
  (2026-10-17). The last commit touching `src/gadget.rs` before them is
  `4f70b79` (10-14) and for `src/touch.rs` `9317ab2` (10-07).
- **Differences between the Oct-18 candidates and `b1dd22d`**
  (`git diff 63de719 b1dd22d -- src/gadget.rs src/touch.rs`; `41b510c` has the
  same two files as `63de719`):
  - Everything on the HID path is byte-identical: `TOUCH_REPORT_DESC`,
    `KEYBOARD_REPORT_DESC`, `send`, `touch_report`, `tap`, `swipe`, `key_report`,
    `key`, `type_text`, `ascii_to_usage`, `key_name_to_usage`, `parse_modifiers`,
    and the `point()` / `tap` / `swipe` / `press_key` handlers in `src/main.rs`
    (defaults 60 ms hold, 300 ms swipe, same clamps).
  - `src/touch.rs`: only `to_digitizer` changed (`touch.rs:92-95`): it now clamps
    to 0..1 before scaling. Oct-18 had `(u*32767).round() as u16` with no clamp.
    Both callers (`screenshot_to_screen`, `frame_to_screen`) already clamp, so
    values on the wire are the same; `touch_report` (`gadget.rs:542-545`) also
    clamps with `.min(TOUCH_MAX)` in both versions. The rest of the touch.rs
    diff is tests.
  - `src/gadget.rs`: gadget construction only (`Extra` replacing the `usb_ethernet`
    bool, console function, LicheeRV OTG role, rebuild of half-built trees,
    `other_gadget_on`). It touches no report path. One enumeration side effect
    to know: the configuration string is built by `Extra::configuration`, same
    text ("touch + keyboard") for the no-extras case.
  - `src/main.rs` / `src/pipeline.rs` / `src/screen.rs`: the multi-screen code
    (`screen=N`, `region`) is already in `63de719`. Later changes are timing tests,
    `libcamera` and board code; none alters the mapping.
  - **Conclusion: every fault below applies equally to the Oct-18 binary**, unless
    a fault says otherwise. (If the binary is really `41b510c`, `screen=N` and
    `region` are not in it at all: the `region` / `screen` parameters would be
    rejected or ignored. Check the tool schema from `tools/list` first.)
- **Line numbers** are at `b1dd22d`. Oct-18 line numbers differ (the file was
  rewritten around setup), but the quoted code is the same.
- **Not covered:** the configfs build, which the host tests already cover, and
  detection quality.

## Interpretation used for the expected values

- A tap `(x, y)` is in pixels of the **last take_screenshot image** (default) or of
  the capture_debug frame with `frame_coords=true`.
- The screenshot is the *rectified* screen, `output_size` = the detected quad's
  size unless `output_width/height` are given. It is **not** the panel's native
  size. To make "1920x1080 panel" mean something, the session should request
  `output_width=1920, output_height=1080`, or else scale the table below by the
  size reported in the take_screenshot note (`screen WxH from ...`).
- `region=[x0,y0,x1,y1]` and `screen=N` only choose which quad is detected
  (`pipeline.rs:126-141`). They do not scale taps. The tap maps through the detected
  quad. The expected values for the region box below therefore assume the
  *interpretation* "the detected quad is exactly the region box, axis aligned"
  with `frame_coords=true`. In reality the quad differs by detection error, so
  gadget-run should take the real corners from the take_screenshot note
  (`TL=(..) TR=(..) BR=(..) BL=(..)`) and recompute (formula under "Expected values").

## Suspected faults

Severity: **H** = wrong or lost input, or a stuck input; **M** = wrong in a
corner case a test can hit; **L** = design or cosmetic. "evtest" means
`evtest /dev/input/eventN` on the AM62P for the node of the tailvision touchscreen
(or keyboard).

### 1. [M] Pixel-to-fraction uses W, not W-1: the last pixel never reaches 32767
`src/touch.rs:66` (`px / w0`, `py / h0`), against `src/screen.rs:1475-1480`
(`rectify` puts the quad's corners at pixel 0 and `out_w-1`).
The rectified image spans corner to corner over pixels 0..W-1, but the mapping
divides by W. The top-left pixel (0,0) maps to 0 correctly. The last pixel
(W-1) shows the quad's far edge but maps to (W-1)/W, which is short of full scale.
Only x = W exactly (which `screenshot_to_screen` accepts: `0.0..=ow`, `touch.rs:42`) gives 32767.
- **Prediction:** on a 1920x1080 screenshot a tap at x=1919 gives ABS_X=**32750**
  (not 32767) and at y=1079 ABS_Y=**32737** (not 32767); x=1920 gives 32767.
  That is 17 / 30 digitizer units short, about 1 screenshot pixel (0.05%/0.09%).
- **Observe:** tap the bottom-right pixel; `evtest` shows `ABS_X 32750`, `ABS_Y 32737`.
  Compare with a tap at (1920,1080) = 32767/32767.

### 2. [L] Pixel *edges*, not pixel centres: a systematic half-pixel bias
`src/touch.rs:66`. Pixel x is sent as `x/W`, i.e. the pixel's left edge; a host
that maps `X/32768*W` lands the click at the left edge of that panel pixel, so
the bias is about -0.5 px (about 8.5 digitizer units on a 1920 panel) plus fault 1 at the far edge.
- **Prediction:** tap at x=960 of 1920 gives ABS_X=**16384**; a pixel-centre
  convention (`960.5/1920`) would give 16392. Expected to be invisible in practice;
  recorded as a design observation.

### 3. [M] `margin_ratio` is not undone in the geometry
`src/pipeline.rs:166-171` stores the raw detected `corners`;
`src/screen.rs:1461` shrinks them (`with_margin`) before rectifying, and
`ScreenGeometry` has no margin field (`touch.rs:9-17`).
With `margin_ratio=m` the screenshot shows only the inner `(1-m)` of the quad about its centroid, but
`screenshot_to_screen` maps it onto the whole quad.
- **Prediction:** `take_screenshot margin_ratio=0.1` then `tap` at the screenshot's
  top-left pixel (0,0) sends ABS_X=ABS_Y=**0**; the correct value is about
  `0.05*32767 = 1638`. Centre is right (16384); the error grows linearly to the edges
  (5% of the axis at the corners, 1638 units, about 96 px on a 1920 panel).
  Same at x=W: gives 32767, should be about 31129.
- **Observe:** one tap at (0,0) with margin_ratio=0.1. Not applicable if the default 0 is used.

### 4. [M] The geometry is whatever the *last take_screenshot* saw; nothing marks it stale
`src/pipeline.rs:166` is the only place geometry is set (`take_screen`).
`take_debug` (capture_debug, `pipeline.rs:197`) and `raw=true` do not set it.
`point()` (`main.rs:507-521`) has no age or camera-moved check.
- **Prediction (a):** after `capture_debug` (which may pick a different `screen=`
  or `region`), a tap with `frame_coords=true` is still mapped through the quad of the
  *previous* take_screenshot, not the one just drawn in green. A point outside that
  old quad (beyond 2%) is rejected with `outside the detected screen` and **no HID
  traffic** reaches the AM62P; a point inside it silently lands at the wrong place.
- **Prediction (b):** moving the camera between the screenshot and the tap
  gives a wrong position with no error (the mapping is not validated against a
  fresh frame).
- **Observe:** take_screenshot (screen A), capture_debug screen=B, tap
  frame_coords=true on a point of B. `evtest` shows either nothing or a position computed
  from A's quad.
- Each take_screenshot with `screen=N`/`region` replaces the geometry, so the *last*
  call wins. If gadget-run alternates `screen=2` and `region=...`, taps use whichever ran last.

### 5. [M] `frame_coords` accepts up to 2% outside the quad and clamps silently
`src/touch.rs:84`: `(-0.02..=1.02)` is accepted, then clamped to 0..1.
A frame point outside the screen but within 2% of its width is turned into an edge tap.
The frame bounds check (`touch.rs:72`) is `0..=fw` (inclusive), so a point at x=fw is allowed.
For a `region` that reaches the frame edge (`y1=2592` = frame bottom, if the frame is
4608x2592) a screen partly outside the frame is detected, but a tap below the
frame is rejected (`bail!` "outside the frame"), while one 1-2% below the quad but inside the frame
is clamped.
- **Prediction:** with the exact-region quad (see Interpretation) and `frame_coords=true`,
  tap at `(x0-20, y)` (that is 0.7% left of the box): ABS_X=**0**, not an error;
  `(x0-80, y)` (2.9%): error, no event. Taps at `x > 4608` or `y > 2592`: error, no event.

### 6. [H] No release on a failed or blocked write: touch and keys can stay down
`src/gadget.rs:549-554` (`tap`: press, sleep, release with `?` after the press),
`:557-571` (`swipe`), `:582-588` (`key`), `:590-604` (`type_text`). Any error after the
press returns at once and leaves the tip switch / key set on the host; nothing releases
on drop, on an error path, or when the call is cancelled.
`send()` (`:528-538`) opens `/dev/hidgN` **without O_NONBLOCK**, opening and closing it for every report.
- **When the host is not polling** (cable out, AM62P suspended or not configured, input node not
  opened), `write()` to `f_hid` on a full request queue **blocks without
  timeout**, or fails with `EAGAIN` / `ESHUTDOWN` / `ENODEV` depending on the kernel
  and gadget state. A blocked write holds the `Mutex` (`gadget.rs:85`) and a
  `spawn_blocking` thread, so all later `tap` / `type_text` / `press_key` calls queue
  behind it and the MCP call never returns.
- **Prediction:** an error on the *release* write leaves `BTN_TOUCH 1` as the last state; a
  following tap's press is then a no-change report (ABS only) and the next release fixes it.
  A key whose release failed stays pressed and the host autorepeats it
  (evtest shows `value 1` then `value 2` repeats, no `value 0`).
- **Hardware check without breaking anything:** only observable on a unit with the cable
  unplugged, which the session must not do. So the check is: **confirm in normal operation
  that every `BTN_TOUCH 1` has a `BTN_TOUCH 0` and every key `value 1` has a `value 0`**
  (count them over all actions). Any imbalance is the evidence.

### 7. [M] `press_key` lowercases the key name, so `"A"` and `"!"`-style shifted letters differ
`src/gadget.rs:664` (`name.trim().to_ascii_lowercase()`) then `:689-694`
(single character path to `ascii_to_usage`). An upper-case single-character key
becomes the lower-case one: no Shift. The tool description says "a single character".
Also `trim()` turns `" "` into `""`, which returns `None` ("unknown key"), so a literal space needs `"space"`.
- **Prediction:** `press_key key="A"` sends modifiers 0x00, usage 0x04: evtest shows
  `KEY_A 1/0` with **no KEY_LEFTSHIFT**, and the host types `a`. `press_key key="!"` (and
  `"@"`, `"{"` ...) works: `KEY_LEFTSHIFT` + `KEY_1`. `press_key key=" "` returns "unknown key ' '".
  The success text is `pressed A (modifiers 0x00)` (`main.rs:610`).
  `type_text "A"` is correct (see 9).

### 8. [L] The special-key table is incomplete and has no modifier-only presses
`src/gadget.rs:663-698`. Present: enter/return, esc/escape, backspace, tab, space, capslock,
printscreen, insert, home, pageup, delete/del, end, pagedown, arrows, f1-f12.
Missing: `pgup`/`pgdn`/`page_up` aliases, `numlock`, `scrolllock`, `pause`, `menu`/`app`,
keypad keys, `f13`+, and the modifiers as keys (`shift`, `ctrl`, `alt`, `gui` give
"unknown key"), so Alt-tap, Win-tap and Shift-click are not possible. The keyboard
descriptor's usage range stops at 0x65 (`:73-78`: logical and usage max 0x65), so
Menu/Application (0x65) is the highest code the host accepts anyway.
- **Prediction (table check, evtest keycodes):** enter=0x28 (`KEY_ENTER`), esc=0x29
  (`KEY_ESC`), backspace=0x2A (`KEY_BACKSPACE`), tab=0x2B (`KEY_TAB`), space=0x2C
  (`KEY_SPACE`), capslock=0x39, printscreen=0x46 (`KEY_SYSRQ`), insert=0x49,
  home=0x4A, pageup=0x4B, delete=0x4C, end=0x4D, pagedown=0x4E, right=0x4F, left=0x50,
  down=0x51, up=0x52, f1..f12=0x3A..0x45 (`KEY_F1..KEY_F12`). `press_key key="f13"`,
  `"pgup"`, `"shift"`, `"menu"` give an error and send nothing.
  I found no wrong entry in the table; every listed usage matches the USB HID Usage Tables.

### 9. [L] Shift travels in the same report as the key; no separate modifier-down step
`src/gadget.rs:572-580` and `:590-604`. Each character is one report
`[mod, 0, key,0,0,0,0,0]` then one all-zero report. Shift-down and key-down arrive in the
same HID report (and so the same evdev SYN frame) and are released together; a modifier is
never held across characters, so `type_text "A!"` is two shifted presses with a full release between.
Linux decodes modifier bits first, so order is correct. A host whose input method or
VNC-like layer needs the modifier to be seen first (some Android or Windows stacks) may drop the shifted
character.
- **Prediction:** `type_text "A!"` gives, per character, one SYN frame
  `KEY_LEFTSHIFT 1, KEY_A 1` (and `KEY_LEFTSHIFT 1, KEY_1 1` for `!`), then one frame
  `KEY_LEFTSHIFT 0, KEY_A 0`. That is **LeftShift (0x02)** only, never RightShift.
  Lower-case `a` gives `KEY_A` alone.
- Printable ASCII is covered completely (all 95 characters, including `"`, `|`, `~`, `_`, `{`, `}`);
  I found no wrong usage in `ascii_to_usage` (`gadget.rs:613-660`).

### 10. [L] `type_text` silently drops what it cannot type
`src/gadget.rs:593-597` (`continue`): non-ASCII, `\r`, `\x1b`, control characters.
The reply says `typed n of m characters` where m counts Unicode chars (`main.rs:584`).
- **Prediction:** `type_text "a\r\né"` gives `typed 2 of 4`: KEY_A, KEY_ENTER (from `\n`),
  nothing for `\r` and nothing for `é`. A CRLF input yields one Enter, not two.

### 11. [L] Fixed timing: tap 60 ms, key 20 ms, text 12+12 ms per character, swipe 16 ms steps
- `tap`: default `hold_ms` 60 (`main.rs:531`), cap 10 000 ms; press and release are separate reports
  written back to back with `thread::sleep(hold)` between (`gadget.rs:552`). The host sees
  the interval within one USB poll (f_hid default interval: 1 ms at high speed, 10 ms at full speed).
- Long press: no special code, it is `tap` with a larger `hold_ms` (the tool text says
  "800+").
- `swipe` (`gadget.rs:558-571`): `steps = clamp(duration_ms/16, 4, 120)`, each step sleeps
  `duration/steps`, then a **fixed extra 30 ms** hold at the end before release, so the real gesture
  lasts duration + 30 ms. There is no dwell after the first press before the first move. Defaults
  (300 ms): 18 steps of 16.7 ms, **1 press + 18 move reports + 1 release**. At 50 ms (the minimum): 4
  steps of 12.5 ms. At 10 000 ms: 120 steps of 83 ms. A zero-length swipe still sends 4+ identical reports.
- `key`: press, 20 ms, release (`:583-588`). `type_text`: 12 ms hold + 12 ms gap, about 41 characters/s.
- **Prediction (evtest timestamps, tolerance about ±10 ms for USB polling and
  scheduler):** tap default `BTN_TOUCH 1` to `BTN_TOUCH 0` = 60 ms; `hold_ms=800` = 800 ms; swipe
  default = the first ABS event to the last ABS event about 300 ms (from the 19 moves, 16.7 ms
  apart), `BTN_TOUCH 0` 30 ms after the last position; `key` 1 to 0 = 20 ms; `type_text` between
  successive key-down events about 24 ms.
  On a Zero W the tool call itself takes much longer (the screenshot, not the HID path).

### 12. [L] The release report repeats the last position; the swipe's last move may duplicate
`gadget.rs:554, 571`. The release carries the same X/Y, so the host's evdev frame holds
only `BTN_TOUCH 0` (the input core drops unchanged ABS values), and the last swipe step
(`t = 1.0`) lands exactly on `to`, so there is no extra ABS event after it.
- **Prediction:** press frame = `BTN_TOUCH 1` + `ABS_X` + `ABS_Y` (their order depends on
  the kernel's report parse, not on this code); release frame = `BTN_TOUCH 0` alone.
  The input core drops an unchanged ABS value, so two consecutive taps at the same point
  give **no** ABS events on the second press, only `BTN_TOUCH 1/0`. That is expected, not a
  lost event.

### 13. [L] Descriptor: single-touch, no In Range, no Contact ID, no report ID, no physical size
`src/gadget.rs:45-69`: Touch Screen / Finger / Tip Switch (1 bit) + 7 bits padding, X and Y
16-bit, logical 0..32767, report length 5, no Report ID, no Physical Min/Max or Unit,
no In Range, Contact Identifier or Contact Count.
Deliberate (see the comment at `:38-44`): Linux must see a touchscreen, not a touchpad.
- **Prediction (AM62P; part of am62p-enum's job, listed so the two sessions agree):**
  the node has `INPUT_PROP_DIRECT`, `EV_ABS` with `ABS_X` and `ABS_Y` min 0 max 32767 (resolution
  0), `EV_KEY` with `BTN_TOUCH` only (no `BTN_TOOL_FINGER`), no `ABS_MT_*`, so no multitouch
  and no hid-multitouch binding. The 5-byte report is `[tip, xl, xh, yl, yh]`; coordinates
  are little endian. The keyboard node is the 8-byte boot keyboard, LED output report
  present, `EV_LED` bits for Num/Caps/Scroll/Compose/Kana.
- Consequence: no second finger, no pinch; hosts that want a physical size (some Android
  versions) scale to the display.

### 14. [L] `parse_modifiers` / modifier bits are left-hand only
`src/gadget.rs:608-611, 701-720`. `ctrl`=0x01 (LeftCtrl), `shift`=0x02, `alt`=0x04,
`gui`=0x08. No right-hand modifiers, no AltGr. An empty or `"+"`-only spec parses to 0 without error;
an unknown word is an error (`invalid_params`, nothing sent).
- **Prediction:** `press_key key="c" modifiers="ctrl"`: one frame `KEY_LEFTCTRL 1, KEY_C 1`,
  release 20 ms later. `modifiers="ctrl+shift"` gives LEFTCTRL and LEFTSHIFT. `modifiers="ctrl+foo"`
  gives an error and no events.
- `press_key key="A" modifiers="shift"` does give Shift+A (see 7).

### 15. [L] A Mutex panic poisons the gadget for good
`src/gadget.rs:550, 558, 583, 591` use `self.lock.lock().unwrap()`. A panic inside a
critical section (none known in the HID code itself) would make every later call panic.
No hardware prediction; recorded for completeness.

## Expected values

All numbers are `round(f32(x)/f32(W) * 32767)` in f32 (the code's arithmetic, evaluated in
scratch Python emulating f32; rounding is half away from zero, so a centre at
`16383.5` becomes 16384). Fractions are computed by `screenshot_to_screen`
(`touch.rs:40-66`) or `frame_to_screen`; digitizer values by `to_digitizer` (`touch.rs:92`).

### A. 1920x1080 screenshot (rotation 0, no flips, margin 0)
Tap pixel (x,y) in the screenshot; the expected values are `(ABS_X, ABS_Y)`.

| point | pixel | ABS_X | ABS_Y |
|---|---|---|---|
| top-left | (0,0) | 0 | 0 |
| top-right (last pixel) | (1919,0) | 32750 | 0 |
| bottom-left (last row) | (0,1079) | 0 | 32737 |
| bottom-right (last pixel) | (1919,1079) | 32750 | 32737 |
| centre | (960,540) | 16384 | 16384 |
| top-middle | (960,0) | 16384 | 0 |
| bottom-middle | (960,1079) | 16384 | 32737 |
| left-middle | (0,540) | 0 | 16384 |
| right-middle | (1919,540) | 32750 | 16384 |
| far corner (W,H), accepted by the range check | (1920,1080) | 32767 | 32767 |

The last-pixel values are about 1 px short of the exact edge (fault 1).
Rotated or flipped screenshots change which edge a pixel is on but not the formula:
`(x/W, y/H)` of the *un-rotated, un-flipped* image.

### B. `region=[1300,950,4050,2592]` (capture_debug frame pixels)
Interpretation: the numbers are camera/capture_debug pixels (the 2592 suggests a
4608x2592 frame). `region` only selects the detection; **it does not enter the mapping**. A
tap in screenshot pixels behaves exactly like table A on the screenshot size. For taps
with `frame_coords=true`, if the detected quad were exactly the box (width 2750,
height 1642; axis aligned), then `ABS = round(32767 * (x - 1300) / 2750)`,
`round(32767 * (y - 950) / 1642)`:

| point | frame pixel | ABS_X | ABS_Y |
|---|---|---|---|
| top-left | (1300,950) | 0 | 0 |
| top-right | (4050,950) | 32767 | 0 |
| bottom-left | (1300,2592) | 0 | 32767 |
| bottom-right | (4050,2592) | 32767 | 32767 |
| centre | (2675,1771) | 16384 | 16384 |
| top-middle | (2675,950) | 16384 | 0 |
| bottom-middle | (2675,2592) | 16384 | 32767 |
| left-middle | (1300,1771) | 0 | 16384 |
| right-middle | (4050,1771) | 32767 | 16384 |

For real taps the quad is the detected one; for a (rotated) quad
`Q = [TL,TR,BR,BL]`, `(u,v)` is the projective map taking `TL,TR,BR,BL` to the unit square (a
homography, not bilinear). Fault 1 does not apply to `frame_coords`: the quad's
corners map to exactly 0 and 32767. Expected
screenshot-pixel taps for the region/`screen=2` screenshots use table A with the
reported `screen WxH`.
- Where the screen is cut off by the frame (the region's bottom `y1 = 2592` is the frame
  edge), the detected quad corners can be at or beyond the frame bottom; a tap below the
  frame returns an error and sends nothing (fault 5).

### C. Typing and keys (US layout), usage IDs

| action | expected report(s) | evtest key events |
|---|---|---|
| `type_text "a"` | `00 00 04` then zeros | `KEY_A 1`, `KEY_A 0` |
| `type_text "A"` | `02 00 04` then zeros | `KEY_LEFTSHIFT 1`, `KEY_A 1`, then both `0` |
| `type_text "A!"` | `02 00 04`, zeros, `02 00 1E`, zeros | LEFTSHIFT+A down/up, LEFTSHIFT+1 down/up |
| `type_text "09 -=[]\;'`,./"` | unshifted usages 27, 26, 2C, 2D, 2E, 2F, 30, 31, 33, 34, 35, 36, 37, 38 | KEY_0, KEY_9, KEY_SPACE, KEY_MINUS, KEY_EQUAL, KEY_LEFTBRACE, KEY_RIGHTBRACE, KEY_BACKSLASH, KEY_SEMICOLON, KEY_APOSTROPHE, KEY_GRAVE, KEY_COMMA, KEY_DOT, KEY_SLASH, none shifted |
| `type_text "_+{}\|:\"~<>?"` | shifted 2D, 2E, 2F, 30, 31, 33, 34, 35, 36, 37, 38 | LEFTSHIFT with MINUS, EQUAL, LEFTBRACE, RIGHTBRACE, BACKSLASH, SEMICOLON, APOSTROPHE, GRAVE, COMMA, DOT, SLASH |
| `type_text "!@#$%^&*()"` | shifted 1E..27 | LEFTSHIFT with KEY_1..KEY_0 |
| `type_text "\n"` / `"\t"` | `28` / `2B` | KEY_ENTER / KEY_TAB |
| `press_key enter` | `00 00 28`, 20 ms, zeros | KEY_ENTER 1, 0 |
| `press_key c`, modifiers `ctrl` | `01 00 06`, zeros | LEFTCTRL+KEY_C |
| `press_key A` | `00 00 04` (no shift, fault 7) | KEY_A only |
| `press_key f5` | `00 00 3E` | KEY_F5 |
| `press_key f13`, `pgup`, `shift` | none | no events, tool error |

### D. Touch gestures

| action | expected |
|---|---|
| `tap` default | 1 press report `01 xl xh yl yh`, 60 ms, 1 release report `00 xl xh yl yh` |
| `tap hold_ms=800` | the same, release 800 ms later (cap 10 s) |
| `swipe` default 300 ms | press at `from`, 18 moves 16.7 ms apart ending exactly at `to`, 30 ms more, release at `to` |
| `swipe duration_ms=50` | press, 4 moves 12.5 ms apart, release (50 is the minimum) |
| two taps at the same point | second press has no ABS events (unchanged), only `BTN_TOUCH` |

## Handoffs (draft for plan #520)

For the owner of `src/gadget.rs` and `src/touch.rs`. Priority order; each item says
what to change and the hardware evidence (from the gadget-run session) that backs it.
Fill the "confirmed on hardware" column from `docs/pi-gadget-check.md` when it lands.
The files were not changed in this item.

1. **Release on every error path (fault 6, `gadget.rs:549-604`).** Wrap the press in a guard that
   sends a best-effort release (all-zero keyboard report, `tip=0` touch report) on
   `Err` and on drop; open the hidg nodes `O_NONBLOCK` (or poll with a timeout) so a host that is not
   polling returns an error in bounded time instead of blocking the mutex and a
   blocking-pool thread forever. Return a clear error ("host is not reading the gadget").
2. **Scale by W-1 / H-1 (fault 1, `touch.rs:47-49`)** so the last pixel of the screenshot reaches
   32767, or decide for the pixel-centre convention (`(x+0.5)/W`) and document it. Add a unit test for
   `screenshot_to_screen(W-1, H-1)` and `to_digitizer`. Confirmed on hardware: 32750/32737 at the
   far corner of a 1920x1080 screenshot (gadget-run to confirm).
3. **Account for `margin_ratio` in `ScreenGeometry` (fault 3)**: store the margin (or the shrunk quad)
   in `pipeline.rs:166`, or reject taps while a margin is in force.
4. **Make the geometry's life explicit (faults 4, 5)**: set it from `capture_debug` too (or
   clear it), say in the error which screenshot the mapping belongs to, and either tighten or document the 2%
   tolerance in `frame_to_screen`.
5. **`press_key`: keep the case of a single character (fault 7)**: do not lowercase before
   `ascii_to_usage`; do not `trim()` away a space. Add `shift`/`ctrl`/`alt`/`gui` as key names, and
   `pgup`/`pgdn`, `numlock`, `scrolllock`, `pause`, `menu` (fault 8).
6. **Report how many characters were skipped by `type_text` (fault 10)** and which, rather than
   `typed n of m` alone.
7. **Consider a modifier-first report for shifted characters (fault 9)** (modifier down, key down,
   key up, modifier up) for hosts that need to see Shift first; keep as is if hardware shows no loss.
8. **Descriptor extras (fault 13)**: add Physical Maximum/Unit and, if multi-touch is wanted
   later, Contact ID/Count with a Report ID; not needed for the current single-touch goal.
9. **Tests to add**: `key_name_to_usage("A")` returns shift; `tap` with a failing writer sends a release
   (inject the `send` function); `swipe` step count and last-report values
   for 50, 300 and 10 000 ms.

Status of the above against the old binary: all of them apply to Oct-18 unchanged, since
nothing on the report path or in the mapping changed between `63de719` and `b1dd22d`
except the `to_digitizer` clamp (no effect on values).
