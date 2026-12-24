# Board check: tailvision on the AM62P-watching Pi (tailvision-am62p)

- Date: 2026-12-13, 21:05–21:16 JST
- main commit tested: `2df4f03` ("LicheeRV Nano: autofocus that finds the focus")
- Unit: `tailvision-am62p`, a Pi with a camera that watches several screens; the
  AM62P board's LCD is the screen of interest ("screen 2").

**Outcome in one line:** the read-only survey and the old-binary baseline were
run; the binary swap (step 2) was **not run**, because the `pi` account on this
unit has no passwordless sudo (`sudo -n true` → "a password is required"), and
the check does not type or ask for passwords. The new build was copied to the
Pi's home directory, ran `--version` / `--help` there as `pi` (no service,
camera or network involved), and was deleted. The installed binary and the
service were never touched: same sha256, same main PID (704) since
2026-10-29 before and after.

## 1. Survey (read-only)

| Item | Result |
|---|---|
| Model | `Raspberry Pi Zero W Rev 1.1` (ARMv6, 512 MB) |
| OS | `Raspbian GNU/Linux 13 (trixie)`, Debian 13.6 |
| Kernel | `Linux tailvision-am62p 6.18.50+rpt-rpi-v6 #1 Raspbian 1:6.18.50-1+rpt1 (2026-09-11) armv6l` |
| Unit file | `/etc/systemd/system/tailvision.service`, identical to `deploy/tailvision.service` at `2df4f03` |
| ExecStart | `/usr/local/bin/tailvision --device /dev/video0` (`RUST_LOG=info`, `Restart=always`, `RestartSec=3`) |
| Stop handling | `TimeoutStopUSec=1min 30s` (systemd default), `KillMode=control-group` |
| Service state | `active (running) since Thu 2026-10-29 09:58:10 JST`, main PID 704, `NRestarts=0`, CPU 4d 17h over 45 days |
| Installed binary | `/usr/local/bin/tailvision`, 5 377 608 bytes, mtime 2026-10-18 01:59, `tailvision 0.1.0` |
| sha256 | `fdc5edf60aa100c54a4ac334714285c34be6946af0c2483c265b1dfdfabdf63e` |
| Older copies already on the unit | `tailvision.prev` (Oct 14, `00e27a37…`), `tailvision.prev-20261009` (Oct 9, `eb0a708b…`); no `tailvision.orig` |
| Camera | `0 : imx708_wide [4608x2592 10-bit RGGB]` (Camera Module 3 Wide), modes 1536x864@120, 2304x1296@56, 4608x2592@14.35 |
| config.txt | `camera_auto_detect=1`, `[all] dtoverlay=dwc2,dr_mode=peripheral` |
| Gadget modules | `dwc2`, `libcomposite` (used by `usb_f_hid`) loaded |
| Gadget | `/sys/kernel/config/usb_gadget/tailvision`, functions `hid.keyboard` + `hid.touch` in `configs/c.1`, `UDC=20980000.usb` |
| UDC state | `/sys/class/udc/20980000.usb/state: configured` → a USB host (the AM62P) is attached and has enumerated the gadget |
| LED | `/sys/class/leds/ACT`: trigger `[none]`, brightness 255 (tailvision owns it; steady on) |
| Journal | volatile, today only; no errors or warnings. One screenshot every ~11 min from another client, e.g. `screenshot capture_ms=5595 decode_ms=2409 detect_ms=12381 warp_encode_ms=10837 source=Auto` (≈ 30 s per screenshot on the Zero W) |
| sudo for `pi` | `pi` is in group `sudo`, but no NOPASSWD rule (`/etc/sudoers.d`: `010_at-export 010_dpkg-threads 010_global-tty 010_proxy README`) |

## 2. Build

- Host: `cargo build --release --target arm-unknown-linux-musleabihf` at
  `2df4f03`, linked with rust-lld: finished in 3m 46s.
- Result: 6 897 248 bytes, sha256
  `ac569bc1812050e52e7562838250bd6d1a33fd81b71fa67f332b4ca2853bbaf5`,
  `ELF 32-bit LSB executable, ARM, EABI5, statically linked, stripped`.
- On the Pi, as `pi`, from the home directory: `./tailvision.new --version` →
  `tailvision 0.1.0`, rc 0. So it runs on the Zero W's ARMv6 core.
  (Copying to `/tmp/tailvision.new` worked, but running it from there failed
  with "Permission denied" because scp had dropped the exec bit. `scp -p` plus
  `chmod 755` into `~` fixed it.) The file was deleted afterwards. Neither
  `~` nor `/tmp` holds a copy.
- `--help`, old vs new: the new build adds `--csi-still`, `--csi-hang-limit-s`,
  `--usb-console` and `--usb-console-file`, and rewords three help texts. It
  removes nothing. The unit's `--device /dev/video0` works with both, so the
  new binary would start under the unit file as installed.

## 3. Checks: old binary vs new binary

The old binary is the one installed (Oct 18 build). The "new" column is empty
for every runtime check because the swap could not be made (see the
reason above).

| Check | Old binary (installed, `fdc5edf6…`) | New binary (`2df4f03`, `ac569bc1…`) | Run / not run |
|---|---|---|---|
| take_screenshot screen=2 | Works: 800x648, `corners (Auto) TL=(2933,1076) TR=(3909,1103) BR=(3880,1950) BL=(2846,1798)`, fills 7 %, `screen 2 of 2 in view`. The crop is the bright "Pixelate" card on the right half of the AM62P LCD, not the whole LCD (see Handoffs). One later call failed with `screen 2 not found: 1 screen(s) in view, numbered 1..1`; the next call returned the same card again | – | old: run (3 calls); new: **not run**, no root to swap the binary |
| take_screenshot region | `region=[1300,950,4050,2592]` → 800x577, the whole AM62P LCD (Slint "Shader Effects" demo), corners TL=(1598,1044) TR=(3960,1109) BR=(3764,2836) BL=(1437,2204), fills 29 %. BR lies below the frame (y 2836 > 2592), so the bottom-right corner is slightly cut off | – | old: run; new: **not run**, no swap |
| capture_debug | 4608x2592 (output_width is ignored, as documented: debug is the frame), 937 KB. One yellow outline around the AM62P LCD, labelled "1". The green default pick is a large false quad over the desk and cables (TL=(1114,0) TR=(4128,701) BR=(3523,2582) BL=(509,1862), fills 51 %) | – | old: run; new: **not run**, no swap |
| list_formats | `imx708_wide [4608x2592 10-bit RGGB]`, the three SRGGB10_CSI2P modes, the same as `rpicam-still --list-cameras` | – | old: run; new: **not run**, no swap |
| /shot.jpg | HTTP 200 in 8.4 s, 994 380 bytes, 4608x2592 JPEG with Exif: the raw (uncorrected) camera frame of the desk with the AM62P LCD lower right | – | old: run (fetched over the tailnet); new: **not run**, no swap |
| /debug.jpg | HTTP 200 in 67 s, 1 077 663 bytes, 4608x2592: the lens-corrected frame with the same outlines as capture_debug (yellow LCD "1", green false quad) | – | old: run; new: **not run**, no swap |
| (/screen.jpg, extra) | HTTP 200 in 39 s, 467 018 bytes, 3120x1977: the default-detection crop, i.e. the false 51 % quad | – | old: run; new: **not run** |
| Screen numbering | Unstable: capture_debug/debug.jpg draw 1 screen. take_screenshot screen=2 reports "2 of 2" twice and "1 screen(s) in view" once, a few minutes apart, with the camera fixed and only the demo's animation changing | – | old: run; new: **not run**, no swap |
| Lens correction | Active: every reply says `corrected for the Camera Module 3 Wide lens`, and debug.jpg shows the corrected (pincushioned edge) frame. The old binary's reply text reads `from a 4608x2592 CSI? frame`; the string `CSI?` no longer exists in `src/` at `2df4f03` | – | old: run; new: **not run**, no swap |
| Camera timeout / SIGTERM | Not observable without a restart. The journal holds no stop since the boot of 2026-10-29 (`NRestarts=0`) | – (the new build adds `--csi-hang-limit-s`, default 60, and the SIGTERM handler in `main.rs`) | **not run** for both: `systemctl restart` needs root |
| LED | ACT trigger `[none]`, brightness 255: steady on, held by tailvision (read from sysfs; the LED itself is not in the camera's view) | – | old: run (sysfs); new: **not run**, no swap |
| Gadget | Configured: `hid.keyboard` + `hid.touch`, UDC `20980000.usb` in state `configured` (host attached). tap/type were not sent, so the AM62P's screen was not changed for other users | – | old: run (sysfs, read-only); new: **not run**, no swap |

## 4. Swap timeline

| Time (JST) | Event |
|---|---|
| 21:05:51 | Survey started (service up since 2026-10-29 09:58:10, PID 704) |
| ~21:08–21:10 | Old-binary MCP baseline and /shot.jpg, /debug.jpg, /screen.jpg fetched |
| 21:10 | `sudo -n true` → password required: swap **not started** |
| 21:11:07 | New build ran `--version`/`--help` as `pi`, then deleted; installed binary unchanged |
| 21:12:00 | Final state read: same sha256, `active`, PID 704 |

Downtime: **none**. The service was never stopped or restarted.

## 5. Restore proof

No swap was made, so there was nothing to restore. The unit is as found:

- sha256 of `/usr/local/bin/tailvision` before (21:05): `fdc5edf60aa100c54a4ac334714285c34be6946af0c2483c265b1dfdfabdf63e`
- sha256 after (21:12): `fdc5edf60aa100c54a4ac334714285c34be6946af0c2483c265b1dfdfabdf63e` (equal; size 5 377 608, mtime 2026-10-18 01:59 unchanged)
- `systemctl is-active tailvision` → `active`, MainPID 704, ActiveEnterTimestamp `Thu 2026-10-29 09:58:10 JST` (unchanged)
- take_screenshot screen=2 at the end: worked, 800x637, `screen 2 of 2 in view`, corners TL=(2936,1076) TR=(3911,1104) BR=(3883,1942) BL=(2840,1797). The call just before it returned "screen 2 not found" (see the numbering row)
- No `tailvision.orig` was created; `tailvision.prev` and `tailvision.prev-20261009` were left as found; no `tailvision.new` remains in `/tmp` or `~pi`

## 6. What would let the swap run

Any one of these makes step 2 possible: a NOPASSWD sudo rule for `pi` that
covers `install` and `systemctl` (a file in `/etc/sudoers.d/`), or a farm login
that already has root on this unit. Then the procedure is the one from the plan:
`cp -p` to `.orig`, `install -m 755`, `daemon-reload`, `restart`, the checks
above, restore.

## Handoffs

No code fault was confirmed on the main tip, because the new binary could not be
run as the service. Two old-binary (Oct 18 build) observations should be
re-checked on main by the plan that owns the code:

1. **#712 (src/screen*, src/pipeline.rs): unstable screen numbering, and
   "screen 2" is a card inside the LCD.**
   - Symptom: with the camera fixed, take_screenshot screen=2 returned "2 of 2"
     twice and once "screen 2 not found: 1 screen(s) in view". When it worked,
     "screen 2" was the bright Pixelate card in the right half of the AM62P LCD
     (fills 7 %), not the whole LCD. capture_debug and /debug.jpg drew only one
     screen ("1", the whole LCD). So the numbering take_screenshot uses does not
     match the numbering capture_debug draws. Also, the default pick (no
     screen/region) is a false quad covering 51 % of the frame (desk and
     cables), so take_screenshot without arguments would return junk on this
     rig.
   - Evidence: the corner lists in the table above. The LCD shows an animated
     Slint "Shader Effects" demo with a bright glare spot on the left half.
   - Workaround users have now: `region=[1300,950,4050,2592]` gives the whole LCD.
   - Next step: reproduce on main with a raw 4608x2592 frame from this rig
     (`/shot.jpg`) as a fixture.
2. **#712 (src/lens.rs or src/pipeline.rs), minor: a region detection puts a corner
   outside the frame.** BR=(3764,2836) on a 2592-high frame. The LCD's corner
   is near the frame edge, so this may be correct extrapolation. Check on main
   whether the warp clamps it or samples black. Low priority.
   - Result (host only, nothing claimed for a board): on main a detected corner
     outside the frame is handled in `fit_to_frame` (src/pipeline.rs) before it
     is cached or warped: within 2 % of the frame size it is clamped onto the
     edge, further out the request fails with a message naming the corner. The
     reported BR=(3764,2836) is 244 px (9.4 %) out, so take_screenshot now
     refuses it instead of warping a black wedge. Where a quad still reaches
     past the frame (manual corners, the lens's few pixels), `screen::rectify`
     fills those samples with the nearest edge pixel, not black. A region
     whose screen runs off the frame gives a corner outside the frame at or
     on the edge, the requested output size and no black pixel; pinned by
     `region_with_a_screen_past_the_frame_edge_outputs_without_a_black_wedge`,
     next to the `out_of_frame_*` tests. No code change was needed.

Nothing for #714, #718 or #722 was found. The gadget, LED and camera
listing looked healthy on the old binary.
