# M5Stack fill-white firmware

<!-- SPDX-License-Identifier: MIT -->

A minimal sketch for the M5Stack Core Basic (ESP32, ILI9342C 320x240 LCD,
40.8 x 30.6 mm active area) that lights the whole panel, so that tailvision-02's
camera can see the four corners of the *panel* and not of its black bezel.

Why: the M5Stack in the rig shows a dark UI on a black background inside a
black bezel. Its LCD edge is not a visible step in the frame (`tests/fixtures/tv02_rig.md`,
"m5stack (uncertainty 3.5 px per corner; DERIVED, not seen)"), so its truth corners
were constructed from the front face and the UI instead of measured. With the panel
lit white and its outermost pixel row and column drawn in red, both the corners and
the detector's 2 px criterion have something to be measured against.

**This is not a device item.** Nothing here flashes anything. Flashing the M5Stack
belongs to the item `m5-lit-truth`, and it must happen only while that item holds an
exclusive lease on the device: the M5Stack is shared with the embedded-charts project,
and flashing it takes its firmware away from that project until it is restored.

Everything below is written for a person or an agent at a machine that can reach the
M5Stack's USB serial port. The task machine that wrote this had no such port and did
not run any of these commands.

## What it draws

| picture | `M5_FILL_PICTURE` | PlatformIO env | what the panel shows |
|---|---|---|---|
| 0 | `0` | `white` | all 320x240 pixels white |
| 1 | `1` | `border` | white, plus a 1-pixel red border on the outermost row and column |
| 2 | `2` | `border-black` | black, plus the same 1-pixel red border |

There is no backlight call to make: M5GFX's board data for the Core Basic
(`board_M5Stack`, `M5GFX/src/board_detect/m5/generated/esp32_d0wdq6_board_data.hpp`,
`namespace stack`) wires no backlight pin and no backlight expander, so the
backlight is on whenever the board is. The sketch calls
`M5.Display.setBrightness(255)` anyway: it is a no-op on this panel and the
right call on the M5Stacks that do have one.

Picture 0 is the one the corner truth is measured from: it is the biggest, brightest,
most uniform thing in the frame, and its edge against the black bezel is a step of
close to full contrast, which is what the corner measurement looks for.

Picture 1 is the geometry check. If the driver's origin, rotation or size is wrong,
the red border does not sit on the panel edge and the picture says which way:

* border on three sides and none on the fourth -> the picture is shifted or a strip
  of the panel is not addressed;
* border running up the long side and across the short side -> the picture is
  rotated 90 or 270 degrees;
* border exactly on the panel edge, all four sides -> pixels (0,0) to (319,239)
  are the panel, and picture 0's white area is the panel.

Picture 2 is only for seeing how much of a border survives on a dark background;
do not measure corners with it (a black fill against a black bezel is the very
problem this firmware exists to remove).

At run time, on the Core Basic's own buttons (M5Unified's per-board map):

* **A** next picture, **B** previous picture, **C** redraw the current one;
* each press prints the picture and what the driver reports to the serial port
  (115200 8N1), e.g.

      picture 1: white + 1px red border
      board 1, panel 320x240, rotation 0, colour depth 16 bit

  (`board 1` is `board_M5Stack`, M5GFX's id for the original Core. The exact
  numbers above are what the sketch prints; they have **not** been seen on the
  device - see "What was and was not run" below.)

  A `WARNING: panel is WxH, expected 320x240` line means the driver's idea of the
  panel is not 320x240 and picture 1's border is not the panel edge.

## The firmware and why it is written this way

`src/main.cpp` is about a hundred lines and does not touch the ILI9342C registers.
Rotation, the column/row offsets, the ILI9342C inversion bit and the panel size
all come from M5GFX's own `Panel_ILI9342`/`Panel_M5Stack` for the Core Basic
(`M5GFX/src/M5GFX.cpp`: CS 14, RST 33, memory and panel 320x240, and a GPIO 33
probe that tells an ILI9342C from the ILI9342E some Cores shipped with). The
drawing calls go through it:

    lcd.fillScreen(TFT_WHITE);                             // 0,0 to w-1,h-1
    lcd.drawFastHLine(0, 0,     lcd.width(),  TFT_RED);    // top row
    lcd.drawFastHLine(0, h - 1, lcd.width(),  TFT_RED);    // bottom row
    lcd.drawFastVLine(0, 0,     lcd.height(), TFT_RED);    // left column
    lcd.drawFastVLine(w - 1, 0, lcd.height(), TFT_RED);    // right column

Hand-rolling the init sequence would be a second, independent way to be off by
one pixel, and it could not be checked without the hardware; delegating it to
the driver means the only thing left to be wrong about is visible in picture 1.

The border is drawn from `width()`/`height()` rather than from the literals 320
and 240, so if the driver's panel is a different size the border lands on *its*
edge and the size mismatch is reported over serial instead of being drawn past
the end of the glass.

`M5.begin()` initialises the panel, the buttons and the serial console for the
board it detects. The sketch flips the rotation only if the driver comes up
portrait (`width() < height()`), the same idiom M5Unified's own example uses,
rather than naming a rotation number that a library release could change.
Nothing in the sketch writes to flash, touches NVS or Wi-Fi, or resets anything,
so the firmware that is restored afterwards finds its own settings as it left
them.

## Build

Needs [PlatformIO Core](https://platformio.org) (or `arduino-cli` with the
Espressif core; the PlatformIO route is the one described and tested here).

    pip install --user platformio      # or: python3 -m venv ... && pip install platformio
    cd tools/m5stack-fill
    pio run                            # builds all three pictures
    pio run -e border                  # picture 1 only
    pio run -e border-black            # picture 2 only

The first run downloads the `espressif32` platform, the Arduino-ESP32 core and
the M5Unified library into `~/.platformio` - 1.6 GB measured on 2026-12-18 with
`espressif32@~6.9.0`, `framework-arduinoespressif32 3.20017.241212`,
`M5Unified 0.2.29` (which pulls `M5GFX 0.3.1`). The binaries land in
`.pio/build/<env>/firmware.bin` (487 kB each, 37 % of the 4 MB flash); only
`firmware.bin` matters for flashing, `pio` writes the bootloader, partition
table and app itself.

`.pio/` is gitignored; no build output is committed.

## Before touching the device: lease, and a backup

The M5Stack is a shared farm device and it runs somebody else's firmware
(the embedded-charts project's UI). Two rules:

1. **Take an exclusive lease on the device first.** Another agent or person may
   be using it; flashing under a shared lease is how the other project's screen
   goes blank.
2. **Back up the whole flash before writing anything, and keep the backup file
   somewhere that survives the session** (not in `/tmp` of a task machine).

Find the port. On Linux the Core's USB-serial bridge shows up as
`/dev/ttyUSB0` (or `/dev/ttyACM0` on a board whose bridge is CDC):

    ls -l /dev/serial/by-id/          # stable names, if udev rules exist
    esptool.py --chip esp32 -p "$PORT" flash_id

Record the whole output. It gives the chip (`ESP32-D0WDQ6` or similar), the
crystal frequency and the flash:

    Manufacturer: 20 68 ef 60 ...
    Detected flash size: 4MB          <- this is the size to back up

Then the chip's MAC, which is what identifies *this* M5Stack if there is more
than one around:

    esptool.py --chip esp32 -p "$PORT" read_mac

    Chip is ESP32-D0WDQ6 (revision v1.1)
    MAC: aa:bb:cc:dd:ee:ff

Back up everything, from address 0 to the end of the flash. Use the size
`flash_id` reported; `ALL` asks esptool for the same thing:

    esptool.py --chip esp32 -p "$PORT" -b 921600 read_flash 0 ALL m5stack-backup.bin

(add a date or the MAC to the file name if more than one backup is kept; every
command below uses `m5stack-backup.bin`.) When the size is known - 4 MB here:

    esptool.py --chip esp32 -p "$PORT" -b 921600 read_flash 0 0x400000 m5stack-backup.bin

Check the backup before going on. It must be exactly the size of the flash, and
reading a known region back a second time must give the same bytes:

    ls -l m5stack-backup.bin                       # 4194304 bytes for a 4 MB flash
    esptool.py --chip esp32 -p "$PORT" -b 921600 read_flash 0x10000 0x10000 spot.bin
    dd if=m5stack-backup.bin of=spot2.bin bs=65536 skip=1 count=1
    cmp spot.bin spot2.bin && echo "backup reads back the same"
    sha256sum m5stack-backup.bin                   # write this down too

If the read fails or the file is the wrong size, do not flash. A backup that
cannot be read back cannot restore.

## Flash

Build the picture wanted, then - always with `-e` and `--upload-port`, because
`pio run` with no `-e` builds three environments and would upload three times,
and because PlatformIO's port search guessed a host UART (`/dev/ttyS0`) when it
was run on the machine that wrote this:

    pio run -e white        -t upload --upload-port "$PORT"    # picture 0, all white
    pio run -e border       -t upload --upload-port "$PORT"    # picture 1
    pio run -e border-black -t upload --upload-port "$PORT"    # picture 2

`pio` runs esptool itself and verifies what it wrote. It erases only the sectors
it writes, so NVS and the other project's data partitions survive - which is
also why the full backup above is still required.

For esptool by hand, this is the command PlatformIO 6.2.0 / espressif32 6.9.0
built for the `border` environment (captured from `pio run -t upload -vvv` on
2026-12-18; the offsets and the flags are what that platform version uses):

    esptool.py --chip esp32 --port "$PORT" --baud 460800 \
      --before default_reset --after hard_reset \
      write_flash -z --flash_mode dio --flash_freq 80m --flash_size 4MB \
      0x1000  .pio/build/border/bootloader.bin \
      0x8000  .pio/build/border/partitions.bin \
      0xe000  "$HOME/.platformio/packages/framework-arduinoespressif32/tools/partitions/boot_app0.bin" \
      0x10000 .pio/build/border/firmware.bin

Other platform versions lay the images out differently; `pio run -t upload -vvv`
prints the exact command, and that output is the one to copy.

Watch the panel: it should go all white within a couple of seconds, and stay
white. If it goes white and then reboots into a loop, the serial console at
115200 says why.

Then let tailvision-02 take its frames (`m5-lit-truth`'s job) before restoring.

## Restore

    esptool.py --chip esp32 -p "$PORT" -b 921600 write_flash 0 m5stack-backup.bin
    esptool.py --chip esp32 -p "$PORT" -b 921600 verify_flash 0 m5stack-backup.bin

`write_flash` at address 0 replaces the bootloader, partition table, app and
everything else from the backup, so the device comes back exactly as it was.
`verify_flash` reads the flash back and compares; it must print `Verifies`
and no mismatch. Then power-cycle (unplug, or press RESET) and check the screen
shows the UI that was there before - the embedded-charts picture, not white.

Belt and braces, if the verify output is not trusted:

    esptool.py --chip esp32 -p "$PORT" -b 921600 read_flash 0 ALL restored.bin
    sha256sum restored.bin m5stack-backup.bin     # identical hashes

And confirm it is the same machine as before, from the MAC recorded earlier:

    esptool.py --chip esp32 -p "$PORT" read_mac

Record in the item's report what was flashed, from which backup file, and what
the screen showed after the restore.

## Troubleshooting

* `pio run` cannot find the board - the platform did not finish downloading;
  run it again and watch for `Toolmanager`/`Resolving` lines.
* Upload fails with `Failed to connect to ESP32` - the port is busy (a serial
  monitor or another process holds it), or the board is in a weird state: hold
  the reset button, start the upload, release reset when it says "Writing".
* Upload works, screen stays dark - the boot lines on serial prove
  `M5.begin()` ran and what panel size it found; if they say 320x240 the panel
  is lit and the problem is the cable or the camera, not the sketch.
* Nothing at all on serial - wrong port, or the sketch crashed before
  `Serial.printf`; `pio device monitor -b 115200`.
* `TimeoutError: Could not automatically find serial port` or
  `Auto-detected: /dev/ttyS0` - pass `--upload-port` explicitly (see Flash).

## What was and was not run

This directory was written and built on a task machine with no M5Stack attached
and no serial device of any kind (`/dev/ttyUSB*`, `/dev/ttyACM*` and
`/dev/serial` did not exist).

Run there: `pio run` for all three environments - all succeed; the three
`firmware.bin` files differ, so the picture flag reaches the binary.

Not run, and not runnable there: every `esptool` command, every flash, every
backup and restore, and the sketch itself. So the panel size, the rotation, the
buttons and the exact serial lines are read from the library sources and from
the board manifest, **not** observed. The first thing to do on the device is
read the two boot lines and check they say `panel 320x240`; if they do not, the
border picture will show why and the numbers here need correcting.

## Files

| | |
|---|---|
| `platformio.ini` | board `m5stack-core-esp32`, framework arduino, M5Unified, one env per picture (`white`, `border`, `border-black`) |
| `src/main.cpp` | the sketch: fill, border, buttons, serial report |
| `.gitignore` | `.pio/`, `build/`, `*.bin` - no build output is committed |

MIT, like tailvision, with an SPDX line in each file.