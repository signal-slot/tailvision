# Gadget check: tailvision's USB touch + keyboard on the Verdin AM62P

- Date: 2026-12-15, 22:58–23:03 JST (13:58–14:03 UTC)
- Repository commit: `b1dd22d` (main tip when the check ran)
- Rig: camera unit `tailvision-am62p` (Raspberry Pi Zero W, observation only:
  MCP calls and read-only ssh as `pi`) watching the LCD of `verdin-am62p`
  (Toradex Verdin AM62P, ssh as `torizon`). See `docs/pi-board-check.md` for the
  earlier survey of the same rig.

**Outcome in one line:** the gadget does **not** enumerate on the AM62P. The
Pi's gadget is bound and in state `configured` at high speed, so some USB host
has enumerated it, but that host is not the AM62P. The AM62P's only USB host
port shows nothing but its onboard hub, and its OTG controller reads
`not attached`. So **no tap, swipe, press_key or type_text call was sent**.
The AM62P could not have seen them, and keys such as `enter`, `ctrl+c` or
`alt+tab` would have gone to an unidentified host. Everything that could be
done without sending input was done: version and hash before and after,
gadget descriptors from the Pi side, the AM62P baseline and input devices, two
reference screenshots, and expected values for the planned calls. Nothing was
changed on either device.

## 1. Pi binary (before and after)

| Item | Start (22:58:47 JST) | End (23:01:37 JST) |
|---|---|---|
| `tailvision --version` | `tailvision 0.1.0` | (same binary, see sha256) |
| `/usr/local/bin/tailvision` | 5 377 608 bytes, mtime Oct 18 01:59 | unchanged |
| sha256 | `fdc5edf60aa100c54a4ac334714285c34be6946af0c2483c265b1dfdfabdf63e` | `fdc5edf60aa100c54a4ac334714285c34be6946af0c2483c265b1dfdfabdf63e` |
| `systemctl show tailvision` | `MainPID=704`, `NRestarts=0`, `ActiveEnterTimestamp=Thu 2026-10-29 09:58:10 JST` | `MainPID=704`, `NRestarts=0`, `ActiveEnterTimestamp=Thu 2026-10-29 09:58:10 JST` |
| UDC `20980000.usb` state | `configured` (`current_speed: high-speed`, `function: tailvision`) | `configured` |

This is the same old 2026-10-18 build that `docs/pi-board-check.md` found. Its
MCP tool schemas (read through the MCP server's tool listing) match `main` for
the four input tools: `tap {x, y, frame_coords?, hold_ms?}`,
`swipe {x1, y1, x2, y2, frame_coords?, duration_ms?}`, `type_text {text}` and
`press_key {key, modifiers?}`.

## 2. Gadget as configured on the Pi (configfs, read as `pi`)

| Item | Value |
|---|---|
| Gadget | `/sys/kernel/config/usb_gadget/tailvision`, `UDC=20980000.usb` |
| VID:PID, bcdDevice, bcdUSB | `0x1d6b:0x0104`, `0x0100`, `0x0200` |
| Strings | manufacturer `Signal Slot Inc.`, product `tailvision`, serial `tailvision-am62p` |
| Config `c.1` | `touch + keyboard`, MaxPower 500, links `hid.keyboard`, `hid.touch` (no ecm/acm) |
| `hid.touch` | protocol 0, subclass 0, report_length 5, dev 239:0 → `/dev/hidg0` |
| `hid.keyboard` | protocol 1, subclass 1, report_length 8, dev 239:1 → `/dev/hidg1` |

Touch report descriptor (45 bytes) on the Pi:

```
05 0d 09 04 a1 01 09 22 a1 02 09 42 15 00 25 01
75 01 95 01 81 02 95 07 81 03 05 01 09 30 26 ff
7f 75 10 95 01 81 02 09 31 81 02 c0 c0
```

Keyboard report descriptor (63 bytes) on the Pi:

```
05 01 09 06 a1 01 05 07 19 e0 29 e7 15 00 25 01
75 01 95 08 81 02 95 01 75 08 81 03 95 05 75 01
05 08 19 01 29 05 91 02 95 01 75 03 91 03 95 06
75 08 15 00 25 65 05 07 19 00 29 65 81 00 c0
```

Both are byte-for-byte equal to `TOUCH_REPORT_DESC` and `KEYBOARD_REPORT_DESC`
in `src/gadget.rs` at `b1dd22d`. The touch descriptor is the tip-switch-only
version without "In Range", so a host would see a touchscreen, not a touchpad.
X/Y use logical 0..32767. The descriptor sets no Physical Min/Max, so the host
reports no resolution.

## 3. AM62P baseline (what has to be restored)

| Item | Value |
|---|---|
| Kernel | `Linux verdin-am62p-08641335 6.6.138-7.6.1 #1-Torizon SMP PREEMPT Fri May 8 07:27:41 UTC 2026 aarch64` |
| OS | `Torizon OS 7.6.1+build.38 (scarthgap)`, variant Docker |
| Uptime at start | 2 min (booted ~13:56 UTC, just before the lease; not by this check) |
| Display stack | **No compositor** (no weston/wayland process). The demo draws straight to KMS. |
| Demo | Docker container `slint-fx-demo`, image `slint-fx-am62p:test`, entrypoint `/app/shader-effects` (PID 1237, under containerd-shim PID 1215), restart policy `unless-stopped`, not privileged, devices `/dev/dri` + `/dev/input`, bind `/home/torizon/slint-fx:/app:ro`, `SLINT_BACKEND=linuxkms-femtovg-wgpu` |
| Other containers | `tailscale` (`tailscale/tailscale`, containerboot + tailscaled) |
| Output | `card0-LVDS-1` connected, enabled, mode `1024x600`; `/dev/fb0` virtual size 1024,600, rotate 0 |
| Running services | avahi-daemon, bluetooth, containerd, dbus, docker, getty@tty1, ModemManager, NetworkManager, serial-getty@ttyS2, systemd-{journald,logind,networkd,resolved,timesyncd,udevd,userdbd}, udisks2, user@1000, usermount, wpa_supplicant (plus the sshd per-connection unit of this session) |
| Screen | Slint "Shader Effects" demo: a 3x2 grid of cards (Ripple, Glow, Pixelate, …) with an "Intensity" slider bar at the bottom |

Reference screenshot, start (`take_screenshot region=[1300,950,4050,2592]`):
`screen 2394x1784 from a 4608x2592 CSI? frame corrected for the Camera Module 3 Wide lens; corners (Auto) TL=(1547,1270) TR=(3620,960) BR=(3873,2726) BL=(1505,2377); fills 27% of the frame`.
It shows the whole demo, but see §8: the quad includes the top bezel and the
FPC strip above the panel, and its BR corner lies below the frame.

## 4. Input devices on the AM62P

`/proc/bus/input/devices` lists exactly three devices, none of them tailvision's:

| Node | Name | Bus | Notes |
|---|---|---|---|
| event0 | `gpio-keys` | 0x19 (host) | one key |
| event1 | `tps65219-pwrbutton` | 0x18 (I2C) | power button |
| event2 | `ilitek_ts` | 0x18 (I2C), `platform-20010000.i2c` | the panel's own touchscreen, `INPUT_PROP_DIRECT` |

`evtest` 1.36 is installed. `evtest /dev/input/event2` (the panel's own
touch, for comparison) reports BTN_TOUCH, ABS_X 0..1023, ABS_Y 0..599,
ABS_MT_SLOT 0..9, ABS_MT_POSITION_X 0..1023, ABS_MT_POSITION_Y 0..599 and
ABS_MT_TRACKING_ID 0..65535, all without resolution. `libinput` and
`evemu-describe` are not installed.

USB on the AM62P:

- `lsusb`: `1d6b:0002` root hub, `0424:2744` Microchip USB2744 hub, `0424:2740`
  hub controller. Nothing else.
- `lsusb -t`: the hub sits on xhci-hcd at `31100000.usb` (USB1, host). Hub ports
  1–3 are `not attached`, port 4 is the internal hub controller.
- USB0 (`31000000.usb`, dual-role with a Type-C connector) is a UDC in
  peripheral role: `/sys/class/udc/31000000.usb/state` = `not attached`.
- `dmesg` (via `sudo -n`, read-only): enumeration of the hub and hub
  controller only. No HID device, no `1d6b:0104`, no disconnect.

So there was no tailvision device to record with evtest. The `1d6b:0104`
descriptors, the HID report descriptor (usbhid-dump, `/sys/kernel/debug/hid`)
and the ABS ranges of the gadget's touch device could only be read on the Pi
side (§2).

### Where the Pi is plugged in

The Pi's UDC is `configured` at high speed. The Pi's kernel log shows
enumerations at address 5 and then address 11 (full-speed resets, then
high-speed: a host that resets the bus twice, as a PC BIOS and then the OS
do). The last one is timestamped "Mon Dec 14 17:27" (dmesg -T wall time,
which drifts). The AM62P rebooted at ~13:56 UTC on Dec 15, and the Pi logged
no reset or re-enumeration at that time. So the Pi's cable goes to another
USB host, not to either of the AM62P's ports. `capture_debug` (raw frame
below) shows the AM62P LCD at the lower right and several other boards and
cables. The Pi's own USB cable is not visible, so the host could not be
identified from the camera. Asking the farm (`ask_farm`) gave no record of
where the cable goes.

## 5. Calls: requested, expected, received

None of these were sent. "Expected" is computed from `src/touch.rs`
(`screenshot_to_screen` → u = x/W, v = y/H; `to_digitizer` →
round(u·32767)), with W x H = 2394 x 1784 from the start screenshot, and from
`src/gadget.rs` (`ascii_to_usage`, `key_name_to_usage`). The pixel column
assumes a host that scales the 0..32767 axis onto the 1024x600 LVDS output.
It is ready for the next run.

### Taps (planned)

| Request (screenshot px) | Expected digitizer | Expected AM62P px (1024x600) | Received | Error px |
|---|---|---|---|---|
| TL (2, 2) | (27, 37) | (0.8, 0.7) | not run | – |
| TR (2392, 2) | (32740, 37) | (1023.2, 0.7) | not run | – |
| BR (2392, 1782) | (32740, 32730) | (1023.2, 599.3) | not run | – |
| BL (2, 1782) | (27, 32730) | (0.8, 599.3) | not run | – |
| centre (1197, 892) | (16384, 16384) | (512.0, 300.0) | not run | – |
| 5x5 grid, x at 10/30/50/70/90 % = 239.4, 718.2, 1197, 1675.8, 2154.6 | X = 3277, 9830, 16384, 22937, 29490 | x = 102.4, 307.2, 512.0, 716.8, 921.6 | not run | – |
| (same grid) y at 10/30/50/70/90 % = 178.4, 535.2, 892, 1248.8, 1605.6 | Y = 3277, 9830, 16384, 22937, 29490 | y = 60, 180, 300, 420, 540 | not run | – |

### Swipes (planned)

| Request | Expected stream (from `Gadget::swipe`) | Received |
|---|---|---|
| horizontal (239,892)→(2155,892), 500 ms | down at (3277,16384); steps = clamp(500/16, 4, 120) = 31 moves; 30 ms pause; up at (29490,16384) | not run |
| vertical (1197,178)→(1197,1606), 500 ms | 31 moves, X fixed 16384, Y 3277→29490 | not run |
| diagonal (239,178)→(2155,1606), 1000 ms | 62 moves | not run |

### press_key (planned)

| Key / modifiers | Expected HID usage, modifier byte | Expected evdev | Received |
|---|---|---|---|
| enter, tab, escape, backspace, space | 0x28, 0x2B, 0x29, 0x2A, 0x2C; 0x00 | KEY_ENTER, KEY_TAB, KEY_ESC, KEY_BACKSPACE, KEY_SPACE | not run |
| up, down, left, right | 0x52, 0x51, 0x50, 0x4F | KEY_UP, KEY_DOWN, KEY_LEFT, KEY_RIGHT | not run |
| f1, f5, f12 | 0x3A, 0x3E, 0x45 | KEY_F1, KEY_F5, KEY_F12 | not run |
| a, z, 0, 9 | 0x04, 0x1D, 0x27, 0x26 | KEY_A, KEY_Z, KEY_0, KEY_9 | not run |
| c + ctrl, a + shift, tab + alt | 0x06/0x01, 0x04/0x02, 0x2B/0x04 | LEFTCTRL+C, LEFTSHIFT+A, LEFTALT+TAB | not run |
| home, end, pageup, pagedown, delete, insert | 0x4A, 0x4D, 0x4B, 0x4E, 0x4C, 0x49 | KEY_HOME, KEY_END, KEY_PAGEUP, KEY_PAGEDOWN, KEY_DELETE, KEY_INSERT | not run |

### type_text (planned)

| Text | Expected | Received |
|---|---|---|
| ``Hello, World! 0123456789 ~`!@#$%^&*()_+-=[]{}\|;':",./<>?`` | every character mapped (shifted where needed), reply `typed 56 of 56 characters` | not run |
| `"a\tb\nc"` | a, TAB, b, ENTER, c; `typed 5 of 5` | not run |
| `héllo` | `é` skipped: `typed 4 of 5` | not run |
| `日本語` | all skipped: `typed 0 of 3` | not run |
| `emoji 😀` | emoji skipped: `typed 6 of 7` | not run |

## 6. Mapping error

**Not measured.** No event reached the AM62P, so there are no received
coordinates to compare.

## 7. Run / not run

| Step | Status | Reason |
|---|---|---|
| Pi version, sha256, MainPID, UDC state, start and end | run | – |
| Pi gadget descriptors (configfs) | run | read-only as `pi` |
| AM62P baseline (uname, OS, ps, services, docker, KMS mode) | run | – |
| Reference take_screenshot (region) start and end | run | – |
| capture_debug of the rig | run | to look for the Pi's cable (not visible) |
| Find tailvision HID on the AM62P | run, **not found** | gadget not enumerated by the AM62P |
| evtest of the tailvision touch/keyboard | **not run** | no such device; `ilitek_ts` recorded for comparison |
| `lsusb -v` / usbhid-dump of `1d6b:0104` | **not run** | device absent on the AM62P bus |
| taps (corners, centre, 5x5) | **not run** | input would go to an unidentified host, not the AM62P |
| swipes | **not run** | same |
| press_key set | **not run** | same; keys such as `enter`, `ctrl+c`, `alt+tab` could act on that host |
| type_text ASCII / non-ASCII | **not run** | same |
| Fiducial / grid image on the AM62P (step 5) | **not run** | without the gadget it would measure nothing; the screen was left untouched |
| Re-plugging the Pi's USB cable into the AM62P | **not run** | needs a person at the rig; not possible over ssh/MCP |

## 8. Observation for the screen plans (not a gadget fault)

The `region=[1300,950,4050,2592]` screenshot is 2394x1784 (aspect 1.34),
while the panel is 1024x600 (1.71). The image shows the dark top bezel and
the FPC/cable strip above the panel in roughly its top tenth, and the bottom
row of the demo is cut off. BR=(3873,2726) is below the 2592-px frame, as in
the earlier survey. So once the cable is fixed, taps through this
region will land off target vertically even with a correct gadget. A
take_screenshot y of 10 % maps to digitizer 10 % (panel y ≈ 60), where the
image shows about the panel's top edge. Pinning the corners (`manual_corners`
read from capture_debug) before the tap run would separate the gadget's
error from the detection's. This belongs to the screen-detection plans
(#472/#493), not #520. It is recorded here for the next run.

Also: `capture_debug` replaces the cached geometry that taps use (its reply
picked a 5 % quad, "Pixelate"-card "screen 2"). So a take_screenshot must
come after any capture_debug and before the next tap. This is documented
behaviour ("tap coordinates are pixels of the LAST take_screenshot"), noted
only as a procedure step.

## 9. Restore proof

Nothing on the AM62P's display was changed, no container was stopped, and
no file was written on it. `evtest` ran for 2 s and was ended.

- Process list at 14:01:41 UTC, compared with the baseline at 13:58:53 UTC:
  the same processes with the same PIDs: init 1, journald 381, userdbd 417,
  udevd 428, resolved 489, timesyncd 490, ModemManager 501, dbus 502,
  logind 507, udisksd 511, networkd 516, NetworkManager 539, avahi 555,
  usermount 589, containerd 616, wpa_supplicant 680, bluetoothd 685,
  dockerd 696, tailscale shim 859 / containerboot 910 / tailscaled 944, agetty
  1077/1078, demo shim 1215, **`/app/shader-effects` 1237**. The only
  differences are the transient `systemd-userwork` workers (PIDs 484–493 →
  1445–1447) and this session's sshd/ps. No `evtest` remained.
- `docker ps`: `slint-fx-demo slint-fx-am62p:test Up 4 minutes`,
  `tailscale … Up 4 minutes` (same containers, not restarted).
- `lsusb`, `/dev/input` (event0–2), UDC `31000000.usb` `not attached`: unchanged.
- Final `take_screenshot region=[1300,950,4050,2592] output_width=1000`:
  `screen 1000x765 …; corners (Auto) TL=(1601,1262) TR=(3619,962) BR=(3869,2723) BL=(1568,2384); fills 26%`.
  It shows the same Shader Effects screen: the same six cards, the Intensity slider at
  the same position and the Glow card highlighted. Only the animation phase differs. The
  corners are within ~55 px of the start shot's (auto detection jitter).
- Pi: sha256 and MainPID 704 equal before and after (§1). Nothing was written
  on the Pi.

## Handoffs

**No fault found in src/gadget.rs or src/touch.rs.** The gadget could not be
exercised, so nothing was observed to fail. What could be compared matched
`main` (`b1dd22d`): the configfs layout, VID:PID, report lengths and both
report descriptors on the Pi are byte-identical to `src/gadget.rs`, and the
old binary's input tool schemas match `main`. No handoff to #520 is raised. Its
owners should not read this as a hardware pass of tap/swipe/keys.

To finish this check (for whoever schedules the rerun):

1. **Rig (a person):** plug the Pi Zero W's USB data port into a **host** port
   of the Verdin AM62P carrier (USB1 via the USB2744 hub; not the Type-C OTG
   port, which is in peripheral role). Success looks like `lsusb` showing
   `1d6b:0104` and `/proc/bus/input/devices` gaining two `tailvision` entries.
   Also find out which host the Pi is plugged into now. It enumerated the
   gadget as a keyboard, and the check must never type into it.
2. **Screen plans (#472/#493):** the region screenshot includes bezel and cable
   (§8). Pin `manual_corners` for the tap run, or fix the detection first.
3. Then rerun §5 as planned. The expected-value tables are ready.

## Expected values (from source)

Prepared on the host from `src/` at commit `f0b8b6e` (read-only, nothing sent to
any device). Line numbers refer to that commit. Whoever runs the recheck only has
to compare what the AM62P receives with the "expected" columns. Everything marked
*unknown* can only be settled on hardware.

### E1. HID descriptors the gadget declares

| Item | Value | Source |
|---|---|---|
| Touch function `hid.touch` | `protocol` 0, `subclass` 0, `report_length` 5, `report_desc` = `TOUCH_REPORT_DESC` | `src/gadget.rs:389-392`, `src/gadget.rs:45`, len const `:70` |
| Touch descriptor | Digitizers/Touch Screen application, Finger logical collection; Tip Switch (usage 0x42, 1 bit, logical 0..1) + 7 bits const padding; X (0x30) and Y (0x31), 16 bit each, **logical 0..32767** (`26 FF 7F`), Input (Data,Var,Abs). The Logical Minimum 0 is inherited from the Tip Switch item. No Physical Min/Max, no unit, no In Range, no Contact ID, **no Contact Count**, no Report ID. 45 bytes (asserted at `src/gadget.rs:833`) | `src/gadget.rs:45-70` |
| Touch report layout (5 bytes) | `[tip, X_lo, X_hi, Y_lo, Y_hi]`; tip is 0 or 1, X/Y little-endian, both clamped with `.min(TOUCH_MAX)` | `src/gadget.rs:83-88` |
| `TOUCH_MAX` | 32767 on both axes | `src/gadget.rs:36` |
| Touch points | single touch only (one finger, no multi-contact) | descriptor above |
| Keyboard function `hid.keyboard` | `protocol` 1 (keyboard), `subclass` 1 (boot interface), `report_length` 8, `report_desc` = `KEYBOARD_REPORT_DESC` | `src/gadget.rs:396-399`, `:73` |
| Keyboard descriptor | the standard boot-keyboard descriptor: 8 modifier bits (usages 0xE0..0xE7), 1 reserved byte, 5-bit LED output + 3-bit padding, 6 key-code bytes (0..0x65). 63 bytes (`:834`). Boot protocol layout is also the report-protocol layout, no Report ID | `src/gadget.rs:72-78` |
| Keyboard report (8 bytes) | `[modifiers, 0, k1..k6]`; only the first six keys are kept | `src/gadget.rs:91-98` |
| Modifier bits | `0x01` LeftCtrl, `0x02` LeftShift, `0x04` LeftAlt, `0x08` LeftGUI (all left-hand) | `src/gadget.rs:678-681` (`MOD_*`) |

Expected on the AM62P (*unknown until run*): `lsusb` shows `1d6b:0104`
(`docs/am62p-gadget-check.md` §2). Because there is no Contact Count or Contact
ID, the kernel will probably bind `hid-generic`/`hid-input` (a single-touch
`BTN_TOUCH` + `ABS_X`/`ABS_Y` device) rather than `hid-multitouch`. If
`hid-multitouch` does claim it, the codes will be `ABS_MT_POSITION_*` too. The
evdev ranges should then be `ABS_X` 0..32767 and `ABS_Y` 0..32767, resolution 0
(no Physical Min/Max), and `INPUT_PROP_DIRECT` should be set (the descriptor
comment at `src/gadget.rs:38-44` says this is why In Range was left out).
Record the real ones with `evtest` (§E5).

### E2. From a take_screenshot pixel to the HID value

Inputs the formula needs:

- `W x H` = size of the **last** `take_screenshot` image returned (`output_size`,
  `src/pipeline.rs:246,275`). *Unknown until run*: the screenshot size of
  `tailvision-am62p`. §3/§6 of this doc saw 2394x1784 for
  `region=[1300,950,4050,2592]` and 1000x765 for `output_width=1000`, but the size
  follows the request (`output_width`/`output_height` of `take_screenshot`), so it
  must be read from each screenshot. For a clean run pin it with `manual_corners` and
  `output_width=1024, output_height=600` (the LVDS panel's size), so one screenshot pixel is
  one panel pixel.
- `Wd x Hd` = AM62P display resolution. The repo gives 1024x600 for
  `card0-LVDS-1` (§3 above). It does not enter the formula on the Pi at all: the
  Pi only ever sends 0..32767. It only enters when you convert the received ABS to
  panel pixels (§E5).
- rotation / flip options of the screenshot (`ScreenGeometry`,
  `src/touch.rs:11-37`). Default is 0 and no flip.

Formula (`tap` / `swipe` with `frame_coords` unset):

1. Reject if `x` or `y` is outside `0 ..= W` (inclusive) or `0 ..= H`
   (`src/touch.rs:45-51`; the tool answers `invalid_params`). A negative number or NaN is rejected too.
2. Undo rotation, then the flips (`src/touch.rs:52-68`). With rotation 0 and no flip,
   `px = x`, `py = y`, `w0 = W`, `h0 = H`.
3. `u = clamp(px / w0, 0, 1)`, `v = clamp(py / h0, 0, 1)` in `f32` (`src/touch.rs:69`).
4. `ABS = round(clamp(t, 0, 1) * 32767)` as `f32`, `round()` = half away from zero
   (`to_digitizer`, `src/touch.rs:95-98`, called at `src/main.rs:547-563`).

So for the default geometry **`ABS_X = round(x / W * 32767)`,
`ABS_Y = round(y / H * 32767)`**. The extremes are inclusive: `x = 0` gives 0 and
`x = W` gives 32767 (no `W-1` correction). The centre `W/2` gives 16384
(16383.5 rounds up).

Where the camera, the lens correction and the homography enter: they only decide
**which pixels** the screenshot shows (lens undistortion, the quad of the detected
screen warped to `W x H`: `src/pipeline.rs:225`). `screenshot_to_screen` does not use the corners:
a screenshot pixel is taken to be a fraction of the screen. So the mapping is
exact *relative to the screenshot*, and any error between screenshot and panel
(wrong quad, bezel in the quad, see §8) shows up as a mapping error against the
panel that is not the gadget's. The homography is used only when
`frame_coords=true` (`frame_to_screen`, `src/touch.rs:73-91`: raw camera-frame pixels →
unit square via the 4 corners of the *last* detection, tolerance -0.02..1.02 then
clamped). Not planned in the matrix below except as an optional extra.

*Unknown until run*: the real W,H; the real mapping of the host (it should scale
ABS 0..32767 over the whole panel: `px = ABS/32767 * Wd`). A host or compositor
may instead use `Wd-1`, which the received values will show (§E5).

Worked table for an example W x H = **1920 x 1080** (nothing in the repo gives
the real values; recompute with the formula for the real W,H). The panel column
assumes the host scales onto 1024x600.

| Corner/centre | x,y | ABS_X, ABS_Y | Panel px (1024x600, `ABS/32767*Wd`) |
|---|---|---|---|
| TL | 0, 0 | 0, 0 | 0.0, 0.0 |
| TR | 1920, 0 | 32767, 0 | 1024.0, 0.0 |
| BR | 1920, 1080 | 32767, 32767 | 1024.0, 600.0 |
| BL | 0, 1080 | 0, 32767 | 0.0, 600.0 |
| centre | 960, 540 | 16384, 16384 | 512.0, 300.0 |

Note the last pixel row/column is index 1023/599, so a host that maps with
`ABS/32767 * Wd` puts the TR/BR/BL taps one pixel past the panel's last pixel
(expected, not a fault; see the check in §E5). Taps on the very edge also land on
the bezel of the real screen if the quad is off.

### E3. Planned calls and expected values

W x H = 1920 x 1080 as the example. For another size, recompute with §E2
(`ABS = round(v / size * 32767)`). Every tap is sent with defaults (`hold_ms` 60), so
the AM62P should see: one report `[1, X, Y]` (BTN_TOUCH 1, ABS_X, ABS_Y), about 60 ms
later `[0, X, Y]` (BTN_TOUCH 0). The tool replies `tapped (x, y) → digitizer (X, Y), held 60 ms`
(`src/main.rs:577-581`), which is the Pi's own view, to compare with what evtest shows.
Call `take_screenshot` first, and again after any `capture_debug` (§8).

#### Taps: 4 corners and centre

| # | MCP call (`tools/call`, name `tap`) arguments | Expected ABS_X | Expected ABS_Y |
|---|---|---|---|
| TL | `{"x": 0, "y": 0}` | 0 | 0 |
| TR | `{"x": 1920, "y": 0}` | 32767 | 0 |
| BR | `{"x": 1920, "y": 1080}` | 32767 | 32767 |
| BL | `{"x": 0, "y": 1080}` | 0 | 32767 |
| centre | `{"x": 960, "y": 540}` | 16384 | 16384 |

#### Taps: 5x5 grid at 10/30/50/70/90 % (25 taps)

x = 192, 576, 960, 1344, 1728; y = 108, 324, 540, 756, 972. Row r, column c.

| # | MCP arguments | Expected ABS_X | Expected ABS_Y |
|---|---|---|---|
| g00 (1) | `{"x": 192, "y": 108}` | 3277 | 3277 |
| g01 (2) | `{"x": 576, "y": 108}` | 9830 | 3277 |
| g02 (3) | `{"x": 960, "y": 108}` | 16384 | 3277 |
| g03 (4) | `{"x": 1344, "y": 108}` | 22937 | 3277 |
| g04 (5) | `{"x": 1728, "y": 108}` | 29490 | 3277 |
| g10 (6) | `{"x": 192, "y": 324}` | 3277 | 9830 |
| g11 (7) | `{"x": 576, "y": 324}` | 9830 | 9830 |
| g12 (8) | `{"x": 960, "y": 324}` | 16384 | 9830 |
| g13 (9) | `{"x": 1344, "y": 324}` | 22937 | 9830 |
| g14 (10) | `{"x": 1728, "y": 324}` | 29490 | 9830 |
| g20 (11) | `{"x": 192, "y": 540}` | 3277 | 16384 |
| g21 (12) | `{"x": 576, "y": 540}` | 9830 | 16384 |
| g22 (13) | `{"x": 960, "y": 540}` | 16384 | 16384 |
| g23 (14) | `{"x": 1344, "y": 540}` | 22937 | 16384 |
| g24 (15) | `{"x": 1728, "y": 540}` | 29490 | 16384 |
| g30 (16) | `{"x": 192, "y": 756}` | 3277 | 22937 |
| g31 (17) | `{"x": 576, "y": 756}` | 9830 | 22937 |
| g32 (18) | `{"x": 960, "y": 756}` | 16384 | 22937 |
| g33 (19) | `{"x": 1344, "y": 756}` | 22937 | 22937 |
| g34 (20) | `{"x": 1728, "y": 756}` | 29490 | 22937 |
| g40 (21) | `{"x": 192, "y": 972}` | 3277 | 29490 |
| g41 (22) | `{"x": 576, "y": 972}` | 9830 | 29490 |
| g42 (23) | `{"x": 960, "y": 972}` | 16384 | 29490 |
| g43 (24) | `{"x": 1344, "y": 972}` | 22937 | 29490 |
| g44 (25) | `{"x": 1728, "y": 972}` | 29490 | 29490 |

Axis values are the same on both axes here because the fractions are equal:
10 % → 3277 (3276.7), 30 % → 9830 (9830.1), 50 % → 16384 (16383.5), 70 % → 22937
(22936.9), 90 % → 29490 (29490.3).

#### Swipes

`swipe` (`src/gadget.rs:576-592`): one report down at `from`; `steps =
clamp(duration_ms / 16, 4, 120)` (integer division) moves, each after a sleep of
`duration/steps`, at `from + (to-from) * i/steps` rounded (f32, so the last one
is exactly `to`); after the last move a 30 ms pause, then up at `to`. `duration_ms`
defaults to 300 and is clamped to 50..10000 (`src/main.rs:597`). The expected stream is
BTN_TOUCH 1 + ABS at `from`, `steps` ABS updates, BTN_TOUCH 0 at `to`.

| Kind | MCP arguments | Down at | Steps | Step 1 | Mid step | Last move and up |
|---|---|---|---|---|---|---|
| horizontal | `{"x1": 192, "y1": 540, "x2": 1728, "y2": 540, "duration_ms": 500}` | (3277, 16384) | 31 | (4123, 16384) | step 15: (15961, 16384) | (29490, 16384) |
| vertical | `{"x1": 960, "y1": 108, "x2": 960, "y2": 972, "duration_ms": 500}` | (16384, 3277) | 31 | (16384, 4123) | step 15: (16384, 15961) | (16384, 29490) |
| diagonal | `{"x1": 192, "y1": 108, "x2": 1728, "y2": 972, "duration_ms": 1000}` | (3277, 3277) | 62 | (3700, 3700) | step 31: (16384, 16384) | (29490, 29490) |
| short (48x24 px) | `{"x1": 936, "y1": 528, "x2": 984, "y2": 552, "duration_ms": 100}` | (15974, 16019) | 6 | (16111, 16141) | step 3: (16384, 16384) | (16793, 16748) |

Pass criteria: the first and last values equal the table; X (or Y) is monotonic;
Y (or X) stays constant for horizontal (vertical); the number of ABS updates is
the Steps column (evdev may merge identical consecutive values: the horizontal
swipe keeps Y fixed, so only ABS_X changes after the first frame).

#### press_key

`press_key` (`src/main.rs:634-650`): `key_name_to_usage` trims, lower-cases and
looks the name up (`src/gadget.rs:734-768`); the `modifiers` string is OR-ed in
(`parse_modifiers`, `:772`, names ctrl/control, shift, alt/option,
gui/meta/super/win/cmd; unknown name → error). `Gadget::key` (`:596-602`)
sends `[mods,0,code]`, waits 20 ms, then the all-zero release report. Reply:
`pressed <key> (modifiers 0x..)`.

| Call arguments | Report sent (mods, usage) | Expected evdev (code number) |
|---|---|---|
| `{"key": "enter"}` | 0x00, 0x28 | KEY_ENTER (28) |
| `{"key": "escape"}` | 0x00, 0x29 | KEY_ESC (1) |
| `{"key": "backspace"}` | 0x00, 0x2A | KEY_BACKSPACE (14) |
| `{"key": "tab"}` | 0x00, 0x2B | KEY_TAB (15) |
| `{"key": "up"}` | 0x00, 0x52 | KEY_UP (103) |
| `{"key": "down"}` | 0x00, 0x51 | KEY_DOWN (108) |
| `{"key": "left"}` | 0x00, 0x50 | KEY_LEFT (105) |
| `{"key": "right"}` | 0x00, 0x4F | KEY_RIGHT (106) |
| `{"key": "f1"}` | 0x00, 0x3A | KEY_F1 (59) |
| `{"key": "c", "modifiers": "ctrl"}` | 0x01, 0x06 | KEY_LEFTCTRL (29) down, KEY_C (46) down, then both up |
| `{"key": "a", "modifiers": "shift"}` (Shift+A) | 0x02, 0x04 | KEY_LEFTSHIFT (42) down, KEY_A (30) down, then both up |
| `{"key": "space"}` | 0x00, 0x2C | KEY_SPACE (57) |

Modifier and key arrive in the **same** report, so evdev shows both presses
back to back (modifier first by the kernel's HID-to-input order is typical but
not guaranteed: compare as a set). Use `"a"` + `"shift"` for Shift+A. See
handoff H2 for `"A"`.

#### type_text

`type_text` (`src/gadget.rs:604-621`, `src/main.rs:613-627`) iterates `text.chars()`;
for each char `ascii_to_usage` (`:684-`) gives `(mods, usage)` or `None`.
**Non-ASCII (and any other unmapped char: `\r`, DEL, control chars, accents, kana, emoji)
is silently skipped**: no error, no composition, no panic (the loop is over `char`s, so
multi-byte UTF-8 is safe). For each typed char: report `[mods,0,usage]`, 12 ms, release
report, 12 ms. The reply is `typed N of M characters`, M = `chars().count()`
(Unicode scalar values, not bytes), so a skipped char shows up only as `N < M`.
Shifted characters carry modifier 0x02 (LeftShift) in the same report. US layout is
assumed: a host with another layout will print different glyphs for the same usage,
so set the AM62P's layout to US or compare keycodes, not glyphs.

ASCII with symbols, text `Ab1 !@#_+{}|:"<>?~\` (19 chars; JSON-escaped below, the
backslash is one character):

`{"text": "Ab1 !@#_+{}|:\"<>?~\\"}` → expected reply `typed 19 of 19 characters`.

| Char | Mods | Usage | Expected evdev |
|---|---|---|---|
| `A` | 0x02 | 0x04 | KEY_LEFTSHIFT + KEY_A |
| `b` | 0x00 | 0x05 | KEY_B |
| `1` | 0x00 | 0x1e | KEY_1 |
| `space` | 0x00 | 0x2c | KEY_SPACE |
| `!` | 0x02 | 0x1e | KEY_LEFTSHIFT + KEY_1 |
| `@` | 0x02 | 0x1f | KEY_LEFTSHIFT + KEY_2 |
| `#` | 0x02 | 0x20 | KEY_LEFTSHIFT + KEY_3 |
| `_` | 0x02 | 0x2d | KEY_LEFTSHIFT + KEY_MINUS |
| `+` | 0x02 | 0x2e | KEY_LEFTSHIFT + KEY_EQUAL |
| `{` | 0x02 | 0x2f | KEY_LEFTSHIFT + KEY_LEFTBRACE |
| `}` | 0x02 | 0x30 | KEY_LEFTSHIFT + KEY_RIGHTBRACE |
| `\|` | 0x02 | 0x31 | KEY_LEFTSHIFT + KEY_BACKSLASH |
| `:` | 0x02 | 0x33 | KEY_LEFTSHIFT + KEY_SEMICOLON |
| `"` | 0x02 | 0x34 | KEY_LEFTSHIFT + KEY_APOSTROPHE |
| `<` | 0x02 | 0x36 | KEY_LEFTSHIFT + KEY_COMMA |
| `>` | 0x02 | 0x37 | KEY_LEFTSHIFT + KEY_DOT |
| `?` | 0x02 | 0x38 | KEY_LEFTSHIFT + KEY_SLASH |
| `~` | 0x02 | 0x35 | KEY_LEFTSHIFT + KEY_GRAVE |
| `\` | 0x00 | 0x31 | KEY_BACKSLASH |

Also send once: `{"text": "a\tb\nc"}` → KEY_A, KEY_TAB, KEY_B, KEY_ENTER, KEY_C; `typed 5 of 5 characters`.

Non-ASCII, text `héllo ✓ 日本` (10 characters: h é l l o space ✓ space 日 本):

`{"text": "héllo ✓ 日本"}` → reply **`typed 6 of 10 characters`**. The AM62P should see exactly
six key presses and nothing for `é`, `✓`, `日`, `本`: KEY_H, KEY_L, KEY_L, KEY_O, KEY_SPACE,
KEY_SPACE (so typed text reads `hllo  `). No Compose, no Alt-code, no Unicode input
sequence is sent. Any other result (extra keys, an error, a dropped connection)
is a fault.

### E4. Faults found while reading (handoffs to #520)

No panic, off-by-one at the maximum, or wrong keycode was found: `TOUCH_MAX` is
used consistently (descriptor `26 FF 7F`, `x.min(TOUCH_MAX)`, `round(t*32767)`), and the
usage tables match the USB HID Usage Tables (letters 0x04-0x1D, digits
0x1E-0x27, punctuation 0x2D-0x38, F1-F12 0x3A-0x45, arrows 0x4F-0x52). Two
small input-handling faults in `press_key`, both in `key_name_to_usage`
(`src/gadget.rs:734`), plus one thing to confirm on hardware. Per plan #520 owns
`src/gadget.rs`; sketches are not added to `tests/`.

**H1. `press_key` with the key `" "` (a literal space) is rejected.** The
function does `name.trim()` first, so `" "` becomes `""`, which is neither a name
nor a single char. The tool description lists "a single character" and `type_text`
types spaces, so `press_key {"key": " "}` should send 0x2C like `"space"` does.
Workaround: `"space"`.

*Status 2026-12-23: fixed in `src/gadget.rs`. `key_name_to_usage` now takes a name
that is exactly one character before trimming, so `" "` gives `(0, 0x2C)`; padded
names such as `" enter "` still work. Tests: `gadget::tests::key_name_literal_space_is_the_space_key`
(fails on the old code with `None`) and `key_names_stay_case_insensitive_and_padding_tolerant`.
Host tests only, not run on a board: the LicheeRV units' USB ports carry console
adapters, so the keyboard could not be tested on a host.*

```rust
#[test]
fn key_name_literal_space_is_the_space_key() {
    // today: None -> press_key answers "unknown key \" \""
    assert_eq!(key_name_to_usage(" "), Some((0, 0x2C)));
}
```

**H2. `press_key` with an upper-case single character loses the Shift.**
`key_name_to_usage` lower-cases the name before the single-char fallback, so
`"A"` and `"a"` both give `(0, 0x04)`, whereas `ascii_to_usage('A')` gives
`(MOD_SHIFT, 0x04)`. The same function handles `type_text` correctly. Either the
description should say "use modifiers=shift" or `"A"` should return shift.
Same for `"?"`-style characters: those work (shift comes from `ascii_to_usage`).

*Status 2026-12-23: fixed in `src/gadget.rs`. A single-character name now goes to
`ascii_to_usage` unchanged, so `"A"` gives `(MOD_SHIFT, 0x04)`; named keys stay
case-insensitive (`"Enter"`, `"ESC"`, `"F5"`) and a single `"F"` is the letter.
Tests: `gadget::tests::key_name_uppercase_letter_keeps_shift` (fails on the old code:
`(0, 4)` instead of `(2, 4)`), `hid_tests::single_character_keys` (updated; it had
pinned the old behaviour). Host tests only, not run on a board (no USB host on the
LicheeRV units' console-adapter ports). Handoff for a later `src/main.rs` change
(held by #582): the `press_key` description says nothing about Shift, so it is not
stale; but the `type_text` description's "other characters are skipped" and the
README-style server text "anything else is skipped" (main.rs, "Keyboard. US layout.")
should now also list `\b` = Backspace, `\r`/`\r\n` = Enter, ESC = Escape, DEL = Delete.*

```rust
#[test]
fn key_name_uppercase_letter_keeps_shift() {
    // today: Some((0, 0x04)); a caller typing "A" gets "a"
    assert_eq!(key_name_to_usage("A"), Some((MOD_SHIFT, 0x04)));
}
```

**H3 (verify on hardware, not a confirmed fault). Full-scale ABS maps to one past the last pixel.**
`x = W` gives ABS 32767, which a host that scales `ABS/32767 * Wd`
turns into pixel `Wd` (one past index `Wd-1`), and a host that scales
`ABS/(32767+1) * Wd` into `Wd-1+0.99`. Whether any bias exists depends on the host
driver. If the recheck measures a systematic bias at the right and bottom edge
only, a sketch for the Pi side (the formula would have to map `x = W` to 32767 and
`x = 0` to 0 for the range, which `to_digitizer` does) would be:

```rust
#[test]
fn digitizer_extremes_and_centre() {
    assert_eq!(to_digitizer(0.0, 0.0), (0, 0));
    assert_eq!(to_digitizer(1.0, 1.0), (32767, 32767));
    assert_eq!(to_digitizer(0.5, 0.5), (16384, 16384)); // 16383.5 rounds up
}
```

That test should pass today (it documents the intended behaviour). Anything
the hardware shows beyond it is host-side scaling, not a Pi fault.

### E5. Recheck runbook

Prerequisite (a person, see Handoffs below): the Pi's USB data cable goes to a
**host** port of the AM62P so that `lsusb` lists `1d6b:0104`. Do not type into
any other host. No `sudo` on the Pi. Record the demo state first (§3) so it can
be restored exactly; the container has `/dev/input` mapped, so touches and keys
can act on the demo: grab the device during the test.

1. Identify the devices on the AM62P (ssh `torizon`):
   ```
   lsusb | grep -i 1d6b:0104
   grep -B1 -A8 -i 'Vendor=1d6b Product=0104' /proc/bus/input/devices
   ls -l /dev/input/by-id /dev/input/by-path 2>/dev/null
   ```
   The `Handlers=` line gives `eventN` for the touch (ABS) and the keyboard (KEY).
2. Capture the descriptors and ranges (evtest is installed; libinput and evemu are not):
   ```
   sudo evtest --info /dev/input/eventT 2>&1 | head -40   # ABS_X/ABS_Y min max resolution, BTN_TOUCH, props
   sudo evtest --info /dev/input/eventK | head -20
   sudo lsusb -v -d 1d6b:0104 | grep -A3 -i 'Report Descriptor\|bInterfaceProtocol\|wMaxPacket'
   ls /sys/kernel/debug/hid/*/rdesc 2>/dev/null   # then cat, to compare with E1
   ```
   Expect ABS_X/ABS_Y 0..32767 (E1). Write down the actual min/max/resolution.
3. Capture while running the calls (one terminal per device, `--grab` stops the demo from
   reacting; end with Ctrl+C):
   ```
   sudo evtest --grab /dev/input/eventT | tee touch.log
   sudo evtest --grab /dev/input/eventK | tee keys.log
   ```
   If `libinput debug-events` is available, `sudo libinput debug-events --show-keycodes`
   also shows `TOUCH_DOWN/UP` with the transformed percent and the pixel position.
4. Per call: `take_screenshot` (with `manual_corners` and `output_width=1024`,
   `output_height=600` if practical, note the returned W x H), then send the MCP call from
   §E3 to `http://tailvision-am62p/mcp` (recompute ABS for the real W,H). Note the
   tool's own reply (`digitizer (X, Y)`) and the evtest `ABS_X/ABS_Y` of the first
   frame after `BTN_TOUCH 1`. Reply digitizer ≠ evtest value = a transport fault
   (Pi → host); evtest ≠ expected-from-formula = a mapping fault (Pi side).
5. Compute the mapping error in pixels. With received `AX, AY` and the host's
   axis maxima `Amax` (from step 2, 32767) and the display `Wd x Hd`:
   - received panel position `rx = AX / Amax * Wd`, `ry = AY / Amax * Hd`
     (use `Amax` per axis; try `(Wd-1)` as well, see H3).
   - requested panel position `qx = x / W * Wd`, `qy = y / H * Hd`
     (the screenshot pixel scaled to the panel).
   - error `ex = rx - qx`, `ey = ry - qy` in panel px; report max and RMS over
     the 30 taps. With a correct gadget and `ABS = round(...)` the error is at most
     `0.5/32767 * Wd` ≈ 0.016 px, so anything above ~1 px comes from the screen
     detection or the host's scaling.
   - the same in **screenshot px**: `(AX/Amax * W - x)`.
   - To see the landing point, show a known grid or fiducial image full-screen on the
     AM62P (fb or weston; record the current demo and display mode first, §3), tap, and
     compare with `take_screenshot`. Restore the demo afterwards
     (`docker start`/`restart` of `slint-fx-demo` as it was; never leave the grid up).
6. Keys: for each §E3 key row compare the `KEY_*` events and the order (modifier
   first is typical). For `type_text` compare the sequence of KEY_ values with the
   tables, shift state, and the reply `typed N of M`. Check that the non-ASCII string
   yields exactly six presses (E3) and no events for the skipped characters.
7. Stop all `evtest`, restore the AM62P display, take a final `take_screenshot`, and write
   the received values into §5/§6 above (the "Received" and "Error px" columns).

## Raw frame (capture_debug, 14:00 UTC)

`screen 4608x2592 … corners (Auto) TL=(2754,1475) TR=(3683,1421) BR=(3785,2146) BL=(2794,2094); fills 5% of the frame …; 2 screens in view`.
Screen "1" outlines the glare-covered left part of the LCD, and screen "2"
(green, the default pick) is the Pixelate card. The whole LCD is not one
candidate. This is the instability already reported in `docs/pi-board-check.md`.

## Re-check 2026-12-20 (20:02 UTC): still not enumerated

- Date: 2026-12-20, 20:02–20:06 UTC (2026-12-21 05:02–05:06 JST)
- Repository commit: `5640897` (main tip when the re-check ran)
- Leases: `verdin-am62p` (exclusive ssh as `torizon`) and `tailvision-am62p`
  (MCP and HTTP only; no ssh, no install, no restart, no sudo on the Pi)

**Verdict: the gadget still does not enumerate on the AM62P.** `lsusb` shows
only the root hub and the onboard USB2744 hub, `/proc/bus/input/devices`
lists the same three non-tailvision devices as on 2026-12-15, and the OTG
UDC is still `not attached`. As this item requires, nothing was done to work
around it: **no tap, swipe, press_key or type_text call was sent**, no grid
image was shown, and nothing on the AM62P or the Pi was changed. §5–§7 stay
as they are ("not run", mapping error **not measured**).

### Commands on the AM62P and their output

`date -u; uname -a; uptime`:

```
Sun Dec 20 20:02:00 UTC 2026
Linux verdin-am62p-08641335 6.6.138-7.6.1 #1-Torizon SMP PREEMPT Fri May  8 07:27:41 UTC 2026 aarch64 GNU/Linux
 20:02:06 up  1:06,  1 user,  load average: 1.55, 1.28, 1.21
```

`lsusb`:

```
Bus 001 Device 001: ID 1d6b:0002 Linux Foundation 2.0 root hub
Bus 001 Device 002: ID 0424:2744 Microchip Technology, Inc. (formerly SMSC) Hub
Bus 001 Device 003: ID 0424:2740 Microchip Technology, Inc. (formerly SMSC) Hub Controller
```

`lsusb -t`:

```
/:  Bus 001.Port 001: Dev 001, Class=root_hub, Driver=xhci-hcd/1p, 480M
    |__ Port 001: Dev 002, If 0, Class=Hub, Driver=hub/4p, 480M
        |__ Port 004: Dev 003, If 0, Class=Vendor Specific Class, Driver=[none], 480M
```

`cat /proc/bus/input/devices`:

```
I: Bus=0019 Vendor=0001 Product=0001 Version=0100
N: Name="gpio-keys"
P: Phys=gpio-keys/input0
S: Sysfs=/devices/platform/gpio-keys/input/input0
U: Uniq=
H: Handlers=kbd event0 
B: PROP=0
B: EV=3
B: KEY=8000 0 0

I: Bus=0018 Vendor=0000 Product=0000 Version=0000
N: Name="tps65219-pwrbutton"
P: Phys=tps65219-pwrbutton/input0
S: Sysfs=/devices/platform/bus@f0000/bus@f0000:bus@b00000/2b200000.i2c/i2c-0/0-0030/tps65219-pwrbutton.2.auto/input/input1
U: Uniq=
H: Handlers=kbd event1 
B: PROP=0
B: EV=3
B: KEY=10000000000000 0

I: Bus=0018 Vendor=0000 Product=0000 Version=0000
N: Name="ilitek_ts"
P: Phys=
S: Sysfs=/devices/platform/bus@f0000/20010000.i2c/i2c-2/2-0041/input/input2
U: Uniq=
H: Handlers=event2 
B: PROP=2
B: EV=b
B: KEY=400 0 0 0 0 0
B: ABS=260800000000003
```

`ls -l /dev/input/by-id /dev/input/by-path; ls /dev/input` (mode/owner/date columns trimmed):

```
ls: cannot access '/dev/input/by-id': No such file or directory
/dev/input/by-path:
platform-20010000.i2c-event -> ../event2
platform-2b200000.i2c-platform-tps65219-pwrbutton.2.auto-event -> ../event1
platform-gpio-keys-event -> ../event0
---
by-path  event0  event1  event2
```

No `by-id` directory at all: no USB input device exists.

`cat /sys/class/udc/*/state /sys/class/udc/*/current_speed` (the Type-C
OTG port, peripheral role):

```
/sys/class/udc/31000000.usb/state: not attached
/sys/class/udc/31000000.usb/current_speed: UNKNOWN
```

`dmesg | grep -i -E 'hid|usb'` (dmesg was readable as `torizon` this time;
1022 lines since boot): only the bus, the USB2744 hub (`usb 1-1`,
`0424:2744`) and its hub controller (`usb 1-1.4`, `0424:2740`) at 10.3–11.9 s,
plus the `usbhid` / `hid` driver registration. Last lines of the filtered
output:

```
[   10.599751] usb 1-1: new high-speed USB device number 2 using xhci-hcd
[   10.780850] usb 1-1: New USB device found, idVendor=0424, idProduct=2744, bcdDevice= 2.21
[   10.838531] hub 1-1:1.0: USB hub found
[   11.789623] usb 1-1.4: new high-speed USB device number 3 using xhci-hcd
[   11.925869] usb 1-1.4: New USB device found, idVendor=0424, idProduct=2740, bcdDevice= 2.00
[   11.925935] usb 1-1.4: Manufacturer: Microchip Tech
```

`dmesg | grep -i -E 'disconnect|1d6b:0104|tailvision|0104'`: no match. In
66 minutes of uptime no USB device was plugged in or removed.

`docker ps`: `slint-fx-demo slint-fx-am62p:test Up About an hour`,
`tailscale tailscale/tailscale Up About an hour` (the baseline of §3; it was
only read, not touched).

### Where the gadget is attached now (Pi side, HTTP/MCP only)

- `http://tailvision-am62p/…` does not resolve from the machine that ran this
  re-check (curl `HTTP 000`); the tailnet name
  `http://tailvision-am62p.example-tailnet.example.invalid/api/state` answers `200`.
- `/api/state` (access key left out here): `"gadget":true`, tailscale
  `Running`, Wi-Fi `connected`, camera `CSI module via libcamera (4608x2592 …)`.
  `gadget: true` only says that tailvision opened `/dev/hidg0` and
  `/dev/hidg1` (`app.gadget.is_some()` in `src/web.rs`). The HTTP API does not
  report the UDC state or which host enumerated it, and reading
  `/sys/class/udc/20980000.usb/state` would need ssh to the Pi, which this
  item does not use. The last reading (§1, 2026-12-15) was `configured` at
  high speed.
- The evidence is the same as on 2026-12-15: the Pi's gadget is up, but the
  AM62P has no USB device on its host port and nothing on its OTG port, so
  the Pi's USB cable goes to some other host, or nowhere. That host would
  receive every key sent, so no input was sent.
- `take_screenshot region=[1300,950,4050,2592] output_width=1000` (20:05 UTC):
  `screen 1000x773 …; corners (Auto) TL=(1822,1035) TR=(3397,1119) BR=(3269,2381) BL=(1675,1998); fills 15% of the frame`.
  It shows the Slint Shader Effects demo (Glow, Pixelate, CRT, Magnifier
  cards and the Intensity slider), so the display is the same demo as in §3.
  The detected quad covers only part of the panel this time (§8 still
  applies).

### Run / not run on this re-check

| Step | Status |
|---|---|
| `lsusb`, `lsusb -t`, `/proc/bus/input/devices`, `/dev/input`, UDC state, `dmesg` on the AM62P | run (read-only) |
| `/api/state` and one `take_screenshot` on the Pi | run (read-only) |
| evtest / HID descriptors / ABS ranges of a tailvision device | **not run**: no such device |
| taps, swipes, press_key, type_text | **not run**: the gadget is not on the AM62P |
| grid image, display change, restore | **not run**: nothing was changed, so there is nothing to restore; `docker ps` shows the demo and tailscale containers still up |

**Still no fault found in src/gadget.rs or src/touch.rs**, and no handoff to
#520: the gadget was not exercised. What unblocks the check is the same rig
step as in "Handoffs" step 1: a person has to plug the Pi Zero W's USB data
port into a host port of the AM62P carrier (USB1 via the USB2744 hub) and
find out which host it is plugged into now.

## Re-check 2026-12-21 (00:32 UTC): still not enumerated, matrix not run

- Date: 2026-12-21, 00:32–00:36 UTC (09:32–09:36 JST)
- Repository commit: `6ad25cb` (main tip when the re-check ran)
- Leases: `verdin-am62p` (exclusive ssh as `torizon`) and `tailvision-am62p`
  (MCP and HTTP only; no ssh, no install, no restart, no sudo on the Pi)

**Verdict: the gadget is still not enumerated on the AM62P, so the input
matrix was still not run; it stays blocked on cabling.** The AM62P was
rebooted since the 2026-12-20 re-check (uptime 27 min instead of 4 h+), and
after that boot the picture is the same: `lsusb` shows only the root hub, the
USB2744 hub and its hub controller; `/proc/bus/input/devices` lists only
`gpio-keys`, `tps65219-pwrbutton` and `ilitek_ts`; there is no
`/dev/input/by-id`; the OTG UDC `31000000.usb` is `not attached`. No tap,
swipe, press_key or type_text call was sent, no grid image was shown, and
nothing on the AM62P or the Pi was changed. §5–§7 stay "not run", mapping
error **not measured**.

### Evidence on the AM62P

`date -u; uptime`: `Mon Dec 21 00:32:45 UTC 2026`, ` 00:32:45 up 27 min,  1 user,  load average: 1.24, 1.27, 1.11`
(kernel `6.6.138-7.6.1 #1-Torizon`, unchanged).

`lsusb`:

```
Bus 001 Device 001: ID 1d6b:0002 Linux Foundation 2.0 root hub
Bus 001 Device 002: ID 0424:2744 Microchip Technology, Inc. (formerly SMSC) Hub
Bus 001 Device 003: ID 0424:2740 Microchip Technology, Inc. (formerly SMSC) Hub Controller
```

`lsusb -t`:

```
/:  Bus 001.Port 001: Dev 001, Class=root_hub, Driver=xhci-hcd/1p, 480M
    |__ Port 001: Dev 002, If 0, Class=Hub, Driver=hub/4p, 480M
        |__ Port 004: Dev 003, If 0, Class=Vendor Specific Class, Driver=[none], 480M
```

Ports 1–3 of the USB2744 (the carrier's host ports) are empty; no
`1d6b:0104`.

`/proc/bus/input/devices` (names and handlers; the full entries are identical
to the 2026-12-20 listing above):

```
N: Name="gpio-keys"            H: Handlers=kbd event0   (Bus=0019 Vendor=0001 Product=0001)
N: Name="tps65219-pwrbutton"   H: Handlers=kbd event1   (Bus=0018)
N: Name="ilitek_ts"            H: Handlers=event2       (Bus=0018, ABS=260800000000003)
```

`ls /dev/input`: `by-path event0 event1 event2`;
`ls /dev/input/by-id`: `No such file or directory`.

`/sys/class/udc/31000000.usb/state: not attached`,
`/sys/class/udc/31000000.usb/current_speed: UNKNOWN`.

`dmesg` (757 lines since boot), `grep -i -E 'hid|usb' | tail`: only the hub
enumeration at boot, ending with

```
[   11.749616] usb 1-1.4: new high-speed USB device number 3 using xhci-hcd
[   11.900632] usb 1-1.4: New USB device found, idVendor=0424, idProduct=2740, bcdDevice= 2.00
[   11.900705] usb 1-1.4: Product: Hub Controller
[   11.900724] usb 1-1.4: Manufacturer: Microchip Tech
```

`dmesg | grep -i -E 'disconnect|1d6b:0104|tailvision|0104'`: only
`[0.050104] /bus@f0000/usb@f900000/usb@31000000: Fixed dependency cycle(s) with /connector`
(a boot-time device-tree message, no device). Nothing was plugged in or
removed during the 27 minutes of uptime.

`docker ps`: `slint-fx-demo slint-fx-am62p:test Up 26 minutes`,
`tailscale tailscale/tailscale Up 27 minutes` (the §3 baseline, read only).

### Pi side (HTTP/MCP only)

- `http://tailvision-am62p/api/state` still does not resolve from the task
  machine (curl `HTTP 000`); the tailnet name
  `http://tailvision-am62p.example-tailnet.example.invalid/api/state` answers `200` with
  `"gadget":true`, tailscale `Running`, Wi-Fi `connected`, camera
  `CSI module via libcamera (4608x2592 …)` (access key left out here). As
  noted on 2026-12-20, `gadget: true` only means `/dev/hidg0` and `/dev/hidg1`
  are open on the Pi; the API does not report the UDC state or the host.
- `take_screenshot region=[1300,950,4050,2592] output_width=1000` (00:35 UTC):
  `screen 1000x766 …; corners (Auto) TL=(1592,1028) TR=(3638,1121) BR=(3482,2682) BL=(1559,2106); fills 22% of the frame`.
  It shows the Slint Shader Effects demo (Pixelate, Magnifier, CRT cards, the
  Intensity slider), with a large glare spot over the left part of the panel.
  The display is the §3 baseline; nothing was changed, so nothing had to be
  restored.

### Run / not run on this re-check

| Step | Status |
|---|---|
| `lsusb`, `lsusb -t`, `/proc/bus/input/devices`, `/dev/input`, UDC state, `dmesg`, `docker ps` on the AM62P | run (read-only) |
| `/api/state` and one `take_screenshot` on the Pi | run (read-only) |
| display/demo baseline record for restore | not needed: the display was not touched |
| evtest / HID descriptors / ABS ranges of a tailvision device | **not run**: no such device |
| taps (corners, centre, 5x5), swipes, press_key, type_text | **not run**: the gadget is not on the AM62P; sending keys could reach an unknown host |
| mapping error in pixels | **not measured** |
| grid image, display change, restore | **not run**: nothing was changed |

**No fault found in src/gadget.rs or src/touch.rs, and no new handoff to
#520**: the gadget was again not exercised. The E4 sketches stay as they
are. The check stays blocked on the same rig step: a person has to plug the
Pi Zero W's USB data port (the inner micro-USB, not PWR) into a host port of
the AM62P carrier (USB1, through the USB2744 hub), after which `lsusb` on the
AM62P should list `1d6b:0104` and the E5 runbook can be followed as written.
A reboot of the AM62P alone did not change anything.

## Recheck 3 (2026-12-21, 03:15 UTC): still not enumerated; blocked on cabling

Verdict: **not enumerated**. No `1d6b:0104` and no tailvision HID device on
the AM62P. Nothing was sent through MCP (tap, swipe, press_key, type_text were
not run) and the AM62P's display was not touched, so there was nothing to
restore.

### Raw output on the AM62P (read-only, `ssh torizon@verdin-am62p`)

`date`: `Mon Dec 21 03:15:53 UTC 2026`

```
$ lsusb
Bus 001 Device 001: ID 1d6b:0002 Linux Foundation 2.0 root hub
Bus 001 Device 002: ID 0424:2744 Microchip Technology, Inc. (formerly SMSC) Hub
Bus 001 Device 003: ID 0424:2740 Microchip Technology, Inc. (formerly SMSC) Hub Controller

$ lsusb -t
/:  Bus 001.Port 001: Dev 001, Class=root_hub, Driver=xhci-hcd/1p, 480M
    |__ Port 001: Dev 002, If 0, Class=Hub, Driver=hub/4p, 480M
        |__ Port 004: Dev 003, If 0, Class=Vendor Specific Class, Driver=[none], 480M

$ ls -l /dev/input/by-id /dev/input/by-path
ls: cannot access '/dev/input/by-id': No such file or directory
platform-20010000.i2c-event -> ../event2
platform-2b200000.i2c-platform-tps65219-pwrbutton.2.auto-event -> ../event1
platform-gpio-keys-event -> ../event0

$ cat /proc/bus/input/devices      (names only; the full text was captured)
gpio-keys (event0), tps65219-pwrbutton (event1), ilitek_ts (event2, the panel's own touch)
```

dmesg lines mentioning usb/hid: only the xhci root hub, the USB2744 hub
(`1-1`) and its hub controller (`1-1.4`, 0424:2740) enumerate; the `usbhid`
driver is registered; there is no further `usb 1-1.x: new ... device` line,
so nothing is on the hub's downstream ports. The only UDC on the AM62P is
`31000000.usb` (its own device-mode controller).

### Pi side (HTTP/MCP only)

The MCP server exposes tap, swipe, press_key, type_text, take_screenshot,
capture_debug, calibrate_camera and list_formats. None reports UDC or host
state. An unauthenticated `GET /api/state` returned an empty reply this time
(earlier sessions used an access key), so the Pi's gadget state was not
re-read; the earlier record (configured, attached to another host) is the
latest evidence.

### Run / not run

Run (read-only): `lsusb`, `lsusb -t`, `/dev/input` listings,
`/proc/bus/input/devices`, dmesg grep, MCP tool listing. Not run: evtest,
descriptors/ABS ranges, the whole E3 matrix, mapping error, display change,
restore.

**No fault found in src/gadget.rs or src/touch.rs and no new handoff to
#520**: the gadget was not exercised. The E4 sketches stand. Unblocking needs
a person to plug the Pi Zero W's USB data port into a host port of the AM62P
carrier (USB1, via the USB2744 hub); then follow E5 as written.
