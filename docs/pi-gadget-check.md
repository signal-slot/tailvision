# Gadget check on the AM62P host: what it should see

- Written 2026-12-19, host-only, from the source at main `b1dd22d` and git
  history. Nothing here was run on a device.
- Unit: `tailvision-am62p`, the Raspberry Pi Zero W camera unit running
  tailvision (its MCP server), with its USB gadget plugged into
  `verdin-am62p` (target:am62p), the USB host. The earlier survey of the unit
  is [pi-board-check.md](pi-board-check.md) (2026-12-13).
- **Status: §1-§4 are expected values derived from the code; §5 holds the
  board session of 2026-12-19 19:25-19:32 JST (item gadget-board), which was
  BLOCKED: the AM62P never had a USB host session with the gadget** (its
  only OTG port is in device role, the Pi's UDC is `not attached`, every
  tap/swipe/type_text/press_key failed on the Pi with ESHUTDOWN). The
  host-side checks are NOT RUN; the gadget-side configfs values were read and
  match §2 byte for byte. Details and verdicts in §5.
- Constraint for the session (plan #534): change no file, binary or config on
  either device. The `pi` account on the unit has no root, so there is no
  binary swap (pi-board-check.md:9-15,38); the check runs against the
  installed binary and the gadget exactly as they are.

## 1. Which code is on the unit

The installed binary is `/usr/local/bin/tailvision`, 5 377 608 bytes, mtime
2026-10-18 01:59, sha256 `fdc5edf6…`, and it reports only `tailvision 0.1.0`
(pi-board-check.md:28-29). The service has been up since the boot of
2026-10-29 with `NRestarts=0` (pi-board-check.md:27). configfs lives in RAM,
so the gadget the host sees today was **built fresh by this binary at that
boot**: its strings, serial and descriptors are what this code writes, not
what an older run left behind. The gadget holds only `hid.keyboard` +
`hid.touch`, UDC `20980000.usb`, state `configured` (pi-board-check.md:34-35),
and the service runs `tailvision --device /dev/video0` with no gadget flags
(pi-board-check.md:25) — so neither the Ethernet nor the console function is
in play (the unit has no `usb-ethernet`/`usb-console` marker file either; the
December survey would have seen a third function).

### 1.1 Commits the binary contains

The last changes to `src/gadget.rs` / `src/touch.rs` before 2026-10-18 are:

| Commit | Date | What it changed | Host-visible? |
|---|---|---|---|
| `0961fc4` | 2026-10-09 | Touch descriptor: dropped the "In Range" usage (49 → 45 bytes), tip switch only; setup now refreshes stale descriptors of a gadget left by an earlier run | **Yes** — this is the ID_INPUT_TOUCHPAD fix (see §1.3). Included. |
| `b5eca7b` | 2026-10-14 | Unbind writes a bare newline, not an empty string | Indirectly: re-enumeration actually happens on serial/descriptor changes. Included. |
| `4f70b79` | 2026-10-14 | The serial number (the hostname) follows the board; a changed serial rewrites and re-enumerates | **Yes** — serial = this board's hostname. Included. |

Both HID report descriptors, the USB ids, the strings, the key tables
(`ascii_to_usage`, `key_name_to_usage`, `parse_modifiers`), the report layouts
and every timing constant are **byte-identical** between `41b510c`
(2026-10-17, the last commit before the build date) and main `b1dd22d`
(verified by diffing the two trees). The tap/swipe/type_text/press_key tool
code and their reply strings in `src/main.rs` are identical too.

The binary also contains the `take_screenshot` `screen=N` / `region=`
features: they worked with it in the December survey (pi-board-check.md:66-67).
Those landed in `63de719`, committed 2026-10-18 04:02 — *after* the binary's
mtime of 01:59 — so the binary was built from a working tree that was
committed later. **The date alone cannot pin the exact commit**; it is a tree
anywhere between `41b510c` and the 2026-10-18 04:05 tip (`48ab862`). This
does not matter for the gadget: none of `6891ad8`, `63de719`, `d82e297`,
`6aa3e02`, `48ab862` touch `src/gadget.rs` or `src/touch.rs`, and `63de719`'s
`src/main.rs` change is only the `screen`/`region` parameters of
`take_screenshot`, not the touch/keyboard tools.

### 1.2 Changes since 2026-10-18 that the unit's binary lacks

| Commit | Date | Change | Host-visible effect if it were present | In the binary? |
|---|---|---|---|---|
| `eea03c4` | 2026-12-10 | LicheeRV Nano: OTG role switch via `/proc/cviusb/otg_role`, refusal when another gadget holds the UDC, `/device_key` MAC fallback | None on a Pi Zero W: it keeps the `modprobe dwc2` path (`src/gadget.rs:120-139`, same in both trees) | No |
| `e469f9d` | 2026-12-12 | `--usb-console`: a CDC ACM function (`acm.gs0`) and the configuration name can become "touch + keyboard + console" | A third interface and a different configuration string, but only with the flag or marker file — this unit runs without either | No |
| `b4fa7be` | 2026-12-13 | Host tests for gadget setup/teardown | None (tests) | No |
| `9d59837` (touch.rs) | 2026-12-13 | `to_digitizer` clamps u,v to 0..1 (`src/touch.rs:92-95`) | None for valid points: `screenshot_to_screen` (`src/touch.rs:66`) and `frame_to_screen` (`src/touch.rs:87`) already clamp | No |
| `0cddbae` | 2026-12-14 | Rebuild a half-built gadget; a failed fresh build removes what it made (`src/gadget.rs:285-335`) | Recovery paths only; a healthy running gadget looks the same | No |

None of these changes a descriptor byte, a string, the serial, the contact
count, the key table or a timing on this unit's configuration. So §2-§4 give
the same expected values for the installed Oct-18 binary and for main.

### 1.3 What would tell the versions apart on the host

Since the descriptors and strings are identical between the Oct-18 tree and
main, the host can only tell apart *older* code, and the one thing worth
checking is the touch descriptor's age:

- **Touch HID report descriptor** (§2.2): 45 bytes, containing `95 07 81 03`
  (7-bit padding) after the tip switch → the `0961fc4` fix, 2026-10-09 or
  later. The pre-fix descriptor is 49 bytes and instead carries
  `09 32 81 02 95 06 81 03` (an "In Range" usage) after the tip switch.
- **udev classification**: with the fix, the touch input device gets
  `ID_INPUT_TOUCHSCREEN=1` and no `ID_INPUT_TOUCHPAD`; with the old
  descriptor, Linux maps In Range to BTN_TOOL_FINGER and udev calls a device
  with BTN_TOOL_FINGER but no INPUT_PROP_DIRECT a touchpad, so libinput drops
  short taps and turns moves into relative motion (`0961fc4` commit message;
  the comment at `src/gadget.rs:38-44`). Check with
  `udevadm info -q property -n /dev/input/eventN | grep ID_INPUT`.
- **Interface count**: 2 (touch + keyboard). A third HID/ACM interface would
  mean the console function (December code + flag), which this unit does not
  have.
- BTN_TOOL_FINGER (325) appearing in evtest output would likewise indicate a
  pre-Oct-9 descriptor in the live gadget — which should be impossible (the
  gadget was rebuilt at the 2026-10-29 boot by the fixed binary, and even an
  older gadget would have been refreshed by `0961fc4`'s descriptor-update
  logic). If it appears, record it and hand off.

## 2. Expected descriptors

### 2.1 Device, configuration and interfaces

All values from `Gadget::build`, `src/gadget.rs:338-374` (identical at
`41b510c:181-235`), with the product/serial arguments from
`src/main.rs:914-924`:

| Field | Expected value | Source |
|---|---|---|
| idVendor:idProduct | `1d6b:0104` (Linux Foundation, "Multifunction Composite Gadget") | `src/gadget.rs:340-341` |
| bcdUSB | `0x0200` (2.00) | `src/gadget.rs:343` |
| bcdDevice | `0x0100` (1.00) | `src/gadget.rs:342` |
| iManufacturer | `Signal Slot Inc.` | `src/gadget.rs:346` |
| iProduct | `tailvision` | `PRODUCT_NAME`, `src/main.rs:51`, passed at `src/main.rs:924` |
| iSerial | `tailvision-am62p` — the hostname from `/etc/hostname` | `src/main.rs:914-916`; kept board-derived by `4f70b79` |
| Configuration | value 1, string `touch + keyboard` (no ethernet/console on this unit) | `src/gadget.rs:227-236`, `349-353` |
| MaxPower | 500 mA | `src/gadget.rs:354` |
| Interface 0 | HID, subclass `0`, protocol `0` — the touch digitizer | `src/gadget.rs:356-361`; linked first at `src/gadget.rs:370-372` |
| Interface 1 | HID, subclass `1`, protocol `1` — the boot-protocol keyboard | `src/gadget.rs:363-368` |
| Endpoints | one interrupt-IN per HID function; report lengths 5 (touch) and 8 (keyboard) | `src/gadget.rs:70`, `79`, `360`, `367` |

Notes:

- Interface order: `build()` links `hid.touch` before `hid.keyboard`
  (`src/gadget.rs:370-372`), so interface 0 = touch is expected. The host may
  number them as it likes; what identifies each interface is its report
  descriptor (§2.2), not the number.
- Endpoint addresses and max packet sizes are assigned by configfs/dwc2 on
  the unit and by the host's enumeration; expected `0x81` (touch) and `0x82`
  (keyboard) at full speed. Read the actual values with `lsusb -v`.
- The device class fields (bDeviceClass etc.) are the composite gadget's
  defaults (per-interface); `lsusb -v` shows the actual bytes — record them.
- The unit re-enumerates only when it rewrites the serial, a descriptor or
  the function links (`src/gadget.rs:402-477`). The service has been running
  untouched since 2026-10-29, so **no re-enumeration is expected during the
  session**; a disconnect/reconnect in dmesg mid-session is a finding.

### 2.2 HID report descriptors

Both descriptors are identical on main and in the likely Oct-18 build
(diffed `41b510c` vs `b1dd22d`); the line references below are main's, with
the Oct-17 ones in parentheses where they differ.

#### Touch digitizer — 45 bytes (`src/gadget.rs:45-70`; `41b510c:36-61`)

```text
05 0D 09 04 A1 01 09 22 A1 02 09 42 15 00 25 01
75 01 95 01 81 02 95 07 81 03 05 01 09 30 26 FF 7F
75 10 95 01 81 02 09 31 81 02 C0 C0
```

Decoded:

| Bytes | Item | Meaning |
|---|---|---|
| `05 0D` | Usage Page (Digitizers, 0x0D) | |
| `09 04` | Usage (Touch Screen) | |
| `A1 01` | Collection (Application) | |
| `09 22` | Usage (Finger) | |
| `A1 02` | Collection (Logical) | |
| `09 42` | Usage (Tip Switch) | → BTN_TOUCH on the host |
| `15 00 25 01 75 01 95 01 81 02` | Input, logical 0..1, 1 bit, Data/Var/Abs | the tip bit |
| `95 07 81 03` | Input, 7 bits, Const | padding — **no "In Range" usage** (dropped by `0961fc4`; comment at `src/gadget.rs:38-44`) |
| `05 01` | Usage Page (Generic Desktop) | |
| `09 30` | Usage (X) | → ABS_X |
| `26 FF 7F` | Logical Maximum (32767) | minimum defaults to 0 → logical range 0..32767 (`TOUCH_MAX`, `src/gadget.rs:36`) |
| `75 10 95 01 81 02` | Input, 16 bits, Data/Var/Abs | X |
| `09 31 81 02` | Usage (Y), Input 16 bits | → ABS_Y, same range |
| `C0 C0` | End Collection ×2 | |

- No Contact Count, no Contact Identifier, no MT tip usages → **single
  finger**; the host sees plain ABS_X/ABS_Y, never ABS_MT_*
  (README.md:285-290 says the same).
- Input report, 5 bytes (`TOUCH_REPORT_LEN`, `src/gadget.rs:70`):
  `[tip bit | 7-bit padding, X lo, X hi, Y lo, Y hi]`, X and Y little-endian,
  each clamped to 32767 before sending (`touch_report`,
  `src/gadget.rs:541-546`).

#### Boot keyboard — 63 bytes (`src/gadget.rs:73-79`; `41b510c:64-70`)

```text
05 01 09 06 A1 01 05 07 19 E0 29 E7 15 00 25 01
75 01 95 08 81 02 95 01 75 08 81 03 95 05 75 01
05 08 19 01 29 05 91 02 95 01 75 03 91 03 95 06
75 08 15 00 25 65 05 07 19 00 29 65 81 00 C0
```

Decoded:

| Bytes | Item | Meaning |
|---|---|---|
| `05 01 09 06 A1 01` | Generic Desktop / Keyboard / Collection (Application) | |
| `05 07 19 E0 29 E7 15 00 25 01 75 01 95 08 81 02` | Usage Page (Keyboard), usages 0xE0..0xE7 (LeftControl..RightGUI), Input 8 bits, logical 0..1 | the modifier byte; bit0 Ctrl, bit1 Shift, bit2 Alt, bit3 Gui |
| `95 01 75 08 81 03` | Input, 8 bits, Const | reserved byte (always 0) |
| `95 05 75 01 05 08 19 01 29 05 91 02` | Output, 5 bits, LEDs page usages 0x01..0x05 (NumLock..Kana) | LED report — the unit never reads it |
| `95 01 75 03 91 03` | Output, 3 bits, Const | LED padding |
| `95 06 75 08 15 00 25 65 05 07 19 00 29 65 81 00` | Input, 6 key codes, 8 bits each, logical 0..0x65, Keyboard page, Data/Array | the six key slots (6KRO) |
| `C0` | End Collection | |

- Input report, 8 bytes (`KEYBOARD_REPORT_LEN`, `src/gadget.rs:79`):
  `[modifiers, 0x00, key1..key6]` (`key_report`, `src/gadget.rs:572-579`).
  The unit never sends more than one key code plus modifiers.

### 2.3 What the host's logs should say

On the AM62P (Linux), at enumeration (already done at the 2026-10-29 boot —
plugging in fresh is the only way to see it):

- A new-device line for `1d6b:0104` (record whether full- or high-speed).
- Both HID interfaces bound by usbhid/hid-generic, and two input devices
  registered (`input: … as /devices/…/input/inputN`). Their names derive from
  the product string, so expect something containing `tailvision`
  (`cat /proc/bus/input/devices`, `evtest --list` give the exact names).
- No descriptor/read errors — `device descriptor read/64, error -71` or
  similar would be a fault (§5.11).

## 3. Expected touch mapping

### 3.1 From screenshot pixels to digitizer coordinates

1. Each `take_screenshot` stores the geometry of the image it returns: the
   detected corners (in frame pixels), the frame size, and `output_size` =
   the size of the returned JPEG (`src/pipeline.rs:166`,
   `src/pipeline.rs:187`, `src/pipeline.rs:215`). The reply starts with
   `screen WxH from a …` (`describe`, `src/pipeline.rs:223-243`) — read W and
   H from there.
2. `tap`/`swipe` map the point with `point()` (`src/main.rs:507-521`):
   - screenshot pixels (default) → `screenshot_to_screen`
     (`src/touch.rs:40-67`): undoes `rotation_degrees`/flips if any were
     passed, then `u = x/W`, `v = y/H`, each clamped to 0..1. With the
     defaults (rotation 0, no flips — the unit never guesses orientation,
     README.md:71-76) this is the plain fraction of the image.
   - `frame_coords=true` → `frame_to_screen` (`src/touch.rs:70-88`): the
     detected-corner homography on raw `capture_debug` frame pixels, clamped
     to 0..1 with a 2 % tolerance outside the quad.
3. `to_digitizer` (`src/touch.rs:92-95`): `x = round(u · 32767)`,
   `y = round(v · 32767)`, both clamped to 0..32767.
4. The report sends those two u16 values verbatim, little-endian
   (`src/gadget.rs:541-546`), so **the ABS_X/ABS_Y values evtest shows must
   equal the digitizer numbers in the tool reply exactly**.

### 3.2 Corner and centre points

The accepted input range is `0..=W`, `0..=H` of the returned image; outside
it the tool errors with "… is outside the WxH screenshot"
(`src/touch.rs:42-48`). For the region screenshot the December survey got
(`region=[1300,950,4050,2592]` → 800x577, pi-board-check.md:67) and the
defaults (rotation 0, no flips):

| Screenshot point (px) | u, v | Digitizer (x, y) |
|---|---|---|
| (0, 0) — top-left corner | (0, 0) | **(0, 0)** |
| (800, 0) — top-right corner | (1, 0) | **(32767, 0)** |
| (0, 577) — bottom-left corner | (0, 1) | **(0, 32767)** |
| (800, 577) — bottom-right corner | (1, 1) | **(32767, 32767)** |
| (400, 288.5) — centre | (0.5, 0.5) | **(16384, 16384)** |

- 0.5 · 32767 = 16383.5, which rounds to 16384 (`to_digitizer` test,
  `src/touch.rs:303`). Integer pixels near the centre give (400, 288) →
  (16384, 16355) and (400, 289) → (16384, 16412).
- Points a few pixels inside a corner give slightly smaller values, e.g.
  (10, 10) → (410, 568). The board session should use the **actual** WxH of
  the screenshot it receives (detection can differ between calls — the
  December survey saw 800x648, 800x637 and 800x577) and the formula above,
  not this table's numbers.
- On the AM62P side, the raw 0..32767 values are what evtest shows; the
  mapping onto the AM62P display itself is done by the host's input stack
  (libinput maps a touchscreen's absolute range onto the display extent).
  The visual check that corners land on the display corners is §5.8.

### 3.3 What evtest should show

This descriptor carries no multitouch usages, so expect:

- `EV_ABS` **ABS_X** (code 0) and **ABS_Y** (code 1), range 0..32767.
- `EV_KEY` **BTN_TOUCH** (330): value 1 with the down report, 0 with the up
  report.
- **No** ABS_MT_SLOT / ABS_MT_TRACKING_ID / ABS_MT_POSITION_* (those would
  mean an MT descriptor) and **no** BTN_TOOL_FINGER (325) — that usage comes
  from the "In Range" bit the `0961fc4` fix removed (§1.3).
- The up report repeats the final coordinates, so ABS_X/ABS_Y appear again
  with the same values at release. Whether the kernel re-emits an unchanged
  BTN_TOUCH value with every held report is host-kernel behaviour; record
  what evtest prints. The checks are: the coordinate values, the first tip
  ↓ and the last tip ↑, and the path in between.

**Tap** (`hold_ms` default 60, capped at 10000, `src/main.rs:531`): exactly
two reports (`Gadget::tap`, `src/gadget.rs:549-554`): down at (x, y), then
after ~`hold_ms` the up at the same (x, y). No intermediate events. The tool
returns after the finger lifts.

**Swipe** (`duration_ms` default 300, clamped to 50..10000,
`src/main.rs:557`): `steps = (duration_ms / 16)` clamped to 4..120
(`src/gadget.rs:559`). The sequence (`src/gadget.rs:557-570`):

1. one down report at `from`;
2. `steps` move reports, the i-th at the linear interpolation
   `from + (to − from) · i/steps`, rounded, each after a
   `duration/steps`-millisecond sleep; the last one equals `to` exactly;
3. a 30 ms pause (`src/gadget.rs:568`), then the up report at `to`.

| duration_ms | steps | reports | interval (duration/steps) | wall time ≈ |
|---|---|---|---|---|
| 50 (min) | 4 | 6 | 12.5 ms | ~80 ms |
| 300 (default) | 18 | 20 | 16.7 ms | ~330 ms |
| 1000 | 62 | 64 | 16.1 ms | ~1030 ms |
| 10000 (max) | 120 (clamped) | 122 | 83.3 ms | ~10.03 s |

So a swipe is a **continuous drag**: BTN_TOUCH stays 1 throughout and
ABS_X/ABS_Y walk the straight line from `from` to `to` in ~16.7 ms steps
(default). The unit holds a mutex across each gesture, so a swipe is never
interleaved with a tap (`src/gadget.rs:84-85`, `550`, `558`).

### 3.4 What the tool replies report

- `tap` → `tapped (x, y) → digitizer (X, Y), held H ms`, where x, y are the
  screenshot pixels as passed and X, Y the digitizer values actually sent
  (`src/main.rs:536-541`).
- `swipe` → `swiped (x1, y1) → (x2, y2) over D ms`, both pairs in digitizer
  coordinates (`src/main.rs:562-565`).
- Both need a `take_screenshot` first ("call take_screenshot first so the
  screen position is known", `src/main.rs:508-512`) and an active gadget
  (`src/main.rs:498-505`).

The board agent compares the reply's digitizer values with evtest's first
(down) and last (up) ABS_X/ABS_Y: they must be equal.

## 4. Expected keyboard

### 4.1 Report layout and timing

- Report: `[modifiers, 0x00, key1..key6]`, 8 bytes (`key_report`,
  `src/gadget.rs:572-579`). The unit sends at most one key code plus the
  modifier byte.
- `press_key` → one `Gadget::key` call: press report with modifiers and the
  code, **20 ms**, all-zero release report (`src/gadget.rs:582-587`). So a
  modifier is held down only ~20 ms together with the key.
- `type_text` → per character: press report, **12 ms**, release report,
  **12 ms** (~24 ms per character plus writes) (`src/gadget.rs:590-604`).
  Characters with no US-layout mapping are silently skipped; the reply is
  `typed N of M characters` with N the number actually sent
  (`src/main.rs:583-586`).
- Replies: `press_key` → `pressed <key> (modifiers 0xMM)` where MM is the
  combined modifier bits (`src/main.rs:609-612`); `type_text` as above.
- On the host each report becomes EV_KEY events: the modifier byte produces
  the modifier key events around the key code, so for a shifted character
  evtest shows, e.g., for `A`: KEY_LEFTSHIFT (42) ↓, KEY_A (30) ↓, KEY_A ↑,
  KEY_LEFTSHIFT ↑. The mapping below was verified end-to-end on a Linux PC
  by `0961fc4` ("typed text arrived").

### 4.2 Modifier names (`parse_modifiers`, `src/gadget.rs:701-717`)

Joined with `+`, case-insensitive; empty parts are ignored; an unknown part
is the error `unknown modifier "…"`. Bits: `MOD_CTRL`..`MOD_GUI`,
`src/gadget.rs:607-610`.

| Name(s) | Bit | evtest shows (US layout) |
|---|---|---|
| `ctrl`, `control` | 0x01 | KEY_LEFTCTRL (97) |
| `shift` | 0x02 | KEY_LEFTSHIFT (42) |
| `alt`, `option` | 0x04 | KEY_LEFTALT (56) |
| `gui`, `meta`, `super`, `win`, `cmd` | 0x08 | KEY_LEFTMETA (125) |

### 4.3 Printable ASCII (95 characters 0x20..0x7E, plus `\n` and `\t`)

From `ascii_to_usage`, `src/gadget.rs:613-658` (identical at
`41b510c:387-435`). "Shift" = the report's modifier byte is 0x02. KEY codes
and names are what evtest prints under a US layout
(include/uapi/linux/input-event-codes.h).

| Char | Code | HID usage | Shift | evtest KEY_* | Code |
|---|---|---|---|---|---|
| (space) | 0x20 | 0x2C | – | KEY_SPACE | 57 |
| ! | 0x21 | 0x1E | yes | KEY_1 | 2 |
| " | 0x22 | 0x34 | yes | KEY_APOSTROPHE | 40 |
| # | 0x23 | 0x20 | yes | KEY_3 | 4 |
| $ | 0x24 | 0x21 | yes | KEY_4 | 5 |
| % | 0x25 | 0x22 | yes | KEY_5 | 6 |
| & | 0x26 | 0x24 | yes | KEY_7 | 8 |
| ' | 0x27 | 0x34 | – | KEY_APOSTROPHE | 40 |
| ( | 0x28 | 0x26 | yes | KEY_9 | 10 |
| ) | 0x29 | 0x27 | yes | KEY_0 | 11 |
| * | 0x2A | 0x25 | yes | KEY_8 | 9 |
| + | 0x2B | 0x2E | yes | KEY_EQUAL | 13 |
| , | 0x2C | 0x36 | – | KEY_COMMA | 51 |
| - | 0x2D | 0x2D | – | KEY_MINUS | 12 |
| . | 0x2E | 0x37 | – | KEY_DOT | 52 |
| / | 0x2F | 0x38 | – | KEY_SLASH | 53 |
| 0 | 0x30 | 0x27 | – | KEY_0 | 11 |
| 1 | 0x31 | 0x1E | – | KEY_1 | 2 |
| 2 | 0x32 | 0x1F | – | KEY_2 | 3 |
| 3 | 0x33 | 0x20 | – | KEY_3 | 4 |
| 4 | 0x34 | 0x21 | – | KEY_4 | 5 |
| 5 | 0x35 | 0x22 | – | KEY_5 | 6 |
| 6 | 0x36 | 0x23 | – | KEY_6 | 7 |
| 7 | 0x37 | 0x24 | – | KEY_7 | 8 |
| 8 | 0x38 | 0x25 | – | KEY_8 | 9 |
| 9 | 0x39 | 0x26 | – | KEY_9 | 10 |
| : | 0x3A | 0x33 | yes | KEY_SEMICOLON | 39 |
| ; | 0x3B | 0x33 | – | KEY_SEMICOLON | 39 |
| < | 0x3C | 0x36 | yes | KEY_COMMA | 51 |
| = | 0x3D | 0x2E | – | KEY_EQUAL | 13 |
| > | 0x3E | 0x37 | yes | KEY_DOT | 52 |
| ? | 0x3F | 0x38 | yes | KEY_SLASH | 53 |
| @ | 0x40 | 0x1F | yes | KEY_2 | 3 |
| A | 0x41 | 0x04 | yes | KEY_A | 30 |
| B | 0x42 | 0x05 | yes | KEY_B | 48 |
| C | 0x43 | 0x06 | yes | KEY_C | 46 |
| D | 0x44 | 0x07 | yes | KEY_D | 32 |
| E | 0x45 | 0x08 | yes | KEY_E | 18 |
| F | 0x46 | 0x09 | yes | KEY_F | 33 |
| G | 0x47 | 0x0A | yes | KEY_G | 34 |
| H | 0x48 | 0x0B | yes | KEY_H | 35 |
| I | 0x49 | 0x0C | yes | KEY_I | 23 |
| J | 0x4A | 0x0D | yes | KEY_J | 36 |
| K | 0x4B | 0x0E | yes | KEY_K | 37 |
| L | 0x4C | 0x0F | yes | KEY_L | 38 |
| M | 0x4D | 0x10 | yes | KEY_M | 50 |
| N | 0x4E | 0x11 | yes | KEY_N | 49 |
| O | 0x4F | 0x12 | yes | KEY_O | 24 |
| P | 0x50 | 0x13 | yes | KEY_P | 25 |
| Q | 0x51 | 0x14 | yes | KEY_Q | 16 |
| R | 0x52 | 0x15 | yes | KEY_R | 19 |
| S | 0x53 | 0x16 | yes | KEY_S | 31 |
| T | 0x54 | 0x17 | yes | KEY_T | 20 |
| U | 0x55 | 0x18 | yes | KEY_U | 22 |
| V | 0x56 | 0x19 | yes | KEY_V | 47 |
| W | 0x57 | 0x1A | yes | KEY_W | 17 |
| X | 0x58 | 0x1B | yes | KEY_X | 45 |
| Y | 0x59 | 0x1C | yes | KEY_Y | 21 |
| Z | 0x5A | 0x1D | yes | KEY_Z | 44 |
| [ | 0x5B | 0x2F | – | KEY_LEFTBRACE | 26 |
| \ | 0x5C | 0x31 | – | KEY_BACKSLASH | 43 |
| ] | 0x5D | 0x30 | – | KEY_RIGHTBRACE | 27 |
| ^ | 0x5E | 0x23 | yes | KEY_6 | 7 |
| _ | 0x5F | 0x2D | yes | KEY_MINUS | 12 |
| ` | 0x60 | 0x35 | – | KEY_GRAVE | 41 |
| a | 0x61 | 0x04 | – | KEY_A | 30 |
| b | 0x62 | 0x05 | – | KEY_B | 48 |
| c | 0x63 | 0x06 | – | KEY_C | 46 |
| d | 0x64 | 0x07 | – | KEY_D | 32 |
| e | 0x65 | 0x08 | – | KEY_E | 18 |
| f | 0x66 | 0x09 | – | KEY_F | 33 |
| g | 0x67 | 0x0A | – | KEY_G | 34 |
| h | 0x68 | 0x0B | – | KEY_H | 35 |
| i | 0x69 | 0x0C | – | KEY_I | 23 |
| j | 0x6A | 0x0D | – | KEY_J | 36 |
| k | 0x6B | 0x0E | – | KEY_K | 37 |
| l | 0x6C | 0x0F | – | KEY_L | 38 |
| m | 0x6D | 0x10 | – | KEY_M | 50 |
| n | 0x6E | 0x11 | – | KEY_N | 49 |
| o | 0x6F | 0x12 | – | KEY_O | 24 |
| p | 0x70 | 0x13 | – | KEY_P | 25 |
| q | 0x71 | 0x14 | – | KEY_Q | 16 |
| r | 0x72 | 0x15 | – | KEY_R | 19 |
| s | 0x73 | 0x16 | – | KEY_S | 31 |
| t | 0x74 | 0x17 | – | KEY_T | 20 |
| u | 0x75 | 0x18 | – | KEY_U | 22 |
| v | 0x76 | 0x19 | – | KEY_V | 47 |
| w | 0x77 | 0x1A | – | KEY_W | 17 |
| x | 0x78 | 0x1B | – | KEY_X | 45 |
| y | 0x79 | 0x1C | – | KEY_Y | 21 |
| z | 0x7A | 0x1D | – | KEY_Z | 44 |
| { | 0x7B | 0x2F | yes | KEY_LEFTBRACE | 26 |
| \| | 0x7C | 0x31 | yes | KEY_BACKSLASH | 43 |
| } | 0x7D | 0x30 | yes | KEY_RIGHTBRACE | 27 |
| ~ | 0x7E | 0x35 | yes | KEY_GRAVE | 41 |
| \n (Enter) | 0x0A | 0x28 | – | KEY_ENTER | 28 |
| \t (Tab) | 0x09 | 0x2B | – | KEY_TAB | 15 |

Anything else (accents, kana, DEL 0x7F, …) has no usage and is skipped
(`ascii_to_usage` returns None; README.md:92-93, main.rs instructions).

### 4.4 Named keys (`key_name_to_usage`, `src/gadget.rs:663-698`)

The name is trimmed and lowercased. A name that is a single character goes
through `ascii_to_usage`, so it may carry Shift itself (e.g. `key="A"` →
modifiers 0x02, `key="+"` → modifiers 0x02). An unknown multi-character name
or `f13`+ is the error `unknown key "…"` (`src/main.rs:599-600`).

| Name | HID usage | evtest KEY_* | Code |
|---|---|---|---|
| `enter`, `return` | 0x28 | KEY_ENTER | 28 |
| `esc`, `escape` | 0x29 | KEY_ESC | 1 |
| `backspace` | 0x2A | KEY_BACKSPACE | 14 |
| `tab` | 0x2B | KEY_TAB | 15 |
| `space` | 0x2C | KEY_SPACE | 57 |
| `capslock` | 0x39 | KEY_CAPSLOCK | 58 |
| `printscreen` | 0x46 | KEY_PRINT | 210 |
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
| `f1` | 0x3A | KEY_F1 | 59 |
| `f2` | 0x3B | KEY_F2 | 60 |
| `f3` | 0x3C | KEY_F3 | 61 |
| `f4` | 0x3D | KEY_F4 | 62 |
| `f5` | 0x3E | KEY_F5 | 63 |
| `f6` | 0x3F | KEY_F6 | 64 |
| `f7` | 0x40 | KEY_F7 | 65 |
| `f8` | 0x41 | KEY_F8 | 66 |
| `f9` | 0x42 | KEY_F9 | 67 |
| `f10` | 0x43 | KEY_F10 | 68 |
| `f11` | 0x44 | KEY_F11 | 87 |
| `f12` | 0x45 | KEY_F12 | 88 |

The `modifiers` argument of `press_key` is OR-ed onto the key's own
modifiers (`src/main.rs:601-604`), e.g. `key="c"`, `modifiers="ctrl+shift"`
→ modifier byte 0x03, usage 0x06.

## 5. Observations (board session)

- Session: 2026-12-19, 19:25:44-19:32:10 JST (10:25-10:32 UTC), item
  gadget-board of plan #547. main `b1dd22d` (workspace `afa0c6d`); installed
  binary sha256 `fdc5edf60aa100c54a4ac334714285c34be6946af0c2483c265b1dfdfabdf63e`.
- Units: `tailvision-am62p` (Pi Zero W, ssh `pi`, its MCP server) and
  `verdin-am62p` (ssh `torizon`; `Linux verdin-am62p-08641335 6.6.138-7.6.1
  #1-Torizon SMP PREEMPT Fri May 8 07:27:41 UTC 2026 aarch64`, Torizon OS
  `7.6.1+build.38 (scarthgap)`, "Toradex Verdin AM62P WB on Dahlia Board",
  up 27 min at the start, so it was booted at about 18:58 JST).

**Outcome in one line:** blocked again: the AM62P had no USB host session
with the gadget (AM62P `USB_1` is an OTG port sitting in *device* role with
VBUS off and its link `Disconnected`; the Pi's UDC is `not attached`). Every
gadget write failed on the Pi with `Cannot send after socket shutdown (os
error 108)`, so no HID report left the Pi and none of the host-side checks
could run. The Pi's own gadget (configfs) matches §2 byte for byte. Both
devices and the demo screen were left as found.

### 5.0 Before (step 0)

Pi (`ssh pi@tailvision-am62p`, read only), 19:25:44 JST:

| Item | Value |
|---|---|
| `/usr/local/bin/tailvision` | 5 377 608 bytes, mtime `2026-10-18 01:59:07.152308910 +0900`, sha256 `fdc5edf60aa100c54a4ac334714285c34be6946af0c2483c265b1dfdfabdf63e` |
| `systemctl show tailvision -p MainPID,ActiveEnterTimestamp,NRestarts,ActiveState` | `MainPID=704`, `NRestarts=0`, `ActiveState=active`, `ActiveEnterTimestamp=Thu 2026-10-29 09:58:10 JST` |
| `/sys/class/udc/20980000.usb/state` | **`not attached`** (`current_speed` `full-speed`, a stale value) |
| configfs `UDC` file | `20980000.usb` (the gadget is still bound to the UDC) |
| Last dwc2 lines in `dmesg` | `[4001324.559218] dwc2 20980000.usb: new address 11` (= 2026-12-14 ≈17:28 JST, the last enumeration by any host), then only `[4237137.156200]` and `[4237137.277313] dwc2 20980000.usb: new device is full-speed` (= 2026-12-17 ≈10:57 JST, two bus resets without an address: no enumeration). Nothing since, so nothing at the AM62P's boot at ≈18:58 JST today |
| `ls -A ~` | `.bash_logout .bashrc .profile .ssh glt glt2` |
| `ls -A /tmp` | `q3d.jpg q3d2.jpg` (Dec 19 18:14, not from this session) + three `systemd-private-*` dirs |

AM62P (`ssh torizon@verdin-am62p`), 10:25:59 UTC:

| Item | Value |
|---|---|
| `id` | `uid=1000(torizon)`, groups include `input`, `sudo`, `docker`; `sudo -n true` → rc 0 (used only for read-only debugfs reads below) |
| Demo | docker container `slint-fx-demo` (image `slint-fx-am62p:test`, `/app/shader-effects`, PID 1219), up 27 min; no weston/compositor process (the demo drives the display itself) |
| Current VT | `/sys/class/tty/tty0/active` → `tty1` |
| Display | `card0-LVDS-1`, `modes` → `1024x600` |
| `lsusb` | only `1d6b:0002` root hub, `0424:2744` Microchip USB2744 hub, `0424:2740` its hub controller |
| `/proc/bus/input/devices` | 3 devices: `gpio-keys` (event0), `tps65219-pwrbutton` (event1), `ilitek_ts` (event2, the LCD's own touch panel) |
| `/sys/bus/hid/devices` | empty |
| Tools present | `evtest`, `usbhid-dump`, `udevadm`, `hexdump`, `od`; **no `libinput`** binary |

Before picture: `take_screenshot region=[1300,950,4050,2592]` → **1000x787**,
corners (Auto) TL=(1741,1051) TR=(3388,1193) BR=(3180,2491) BL=(1562,2076),
fills 16 %: only the middle and right cards (Glow, Pixelate, CRT, Magnifier)
of the LCD, not the whole LCD — the camera has moved since the December
survey. `capture_debug` (4608x2592, 4 screens in view, all four inside the
AM62P LCD: its quarters/cards) showed the whole LCD at about
TL(1290,806) TR(3392,889) BR(3187,2484) BL(1083,1885); a
`take_screenshot manual_corners=[[1290,806],[3392,889],[3187,2484],[1083,1885]]
output_width=1024 output_height=600` then gave the whole LCD:

> Slint **"Shader Effects"** page: title and the line "WGSL fragment shaders
> sample Slint elements. Hover or touch the ripple and the lens, and see the
> page through the glass bar." Six cards in two rows: Ripple, **Glow (with its
> glowing frame)**, Pixelate (top); Transition, CRT, Magnifier (bottom,
> labels cut by the bottom edge). The glass bar with the **Intensity slider
> at about 75 %** overlaps the bottom centre. No dialog, no text field, no
> focus marker.

### 5.1 Host descriptors (lsusb -v, dmesg) — NOT RUN on the host

The AM62P never enumerated the gadget, so there was no `1d6b:0104` device for
`lsusb -v -d 1d6b:0104`, no hid-generic binding, no input nodes for
`udevadm info`.

Why — read on the AM62P (read only; debugfs via `sudo -n cat`):

```text
/proc/device-tree/bus@f0000/usb@f900000/usb@31000000/dr_mode   otg
/proc/device-tree/bus@f0000/usb@f910000/usb@31100000/dr_mode   host   (the xHCI bus 1 with the USB2744 hub)
/proc/device-tree/connector/compatible   gpio-usb-b-connector usb-b-connector
/proc/device-tree/connector/label        USB_1
/sys/class/udc/31000000.usb/state        not attached        (current_speed UNKNOWN)
/sys/kernel/debug/usb/31000000.usb/mode       device
/sys/kernel/debug/usb/31000000.usb/link_state Disconnected
/sys/kernel/debug/gpio:
  gpio-578 (SODIMM_161 |id                 ) in  hi
  gpio-689 (SODIMM_155 |regulator-usb0-vbus) out lo
dmesg: no usb/hid lines after the boot-time hub enumeration (10-11 s)
```

So `USB_1`, the AM62P's only OTG port, is a USB **device** (ID pin high = no
host/OTG adapter detected, VBUS off), and the host-only bus (bus 1, hub
ports) has nothing new. A Pi gadget cabled into `USB_1` therefore faces
another peripheral; a Pi cabled into one of the hub's host ports would have
enumerated and shown in `lsusb`. Which connector the Pi's data cable goes to
could not be seen (the camera only sees the LCD and part of the desk).

Gadget side instead (Pi configfs, read only, `/sys/kernel/config/usb_gadget/tailvision`):

| Field | Read | §2.1 expected | |
|---|---|---|---|
| idVendor:idProduct | `0x1d6b:0x0104` | `1d6b:0104` | match |
| bcdDevice / bcdUSB | `0x0100` / `0x0200` | same | match |
| bDeviceClass | `0x00` | per-interface | — |
| manufacturer | `Signal Slot Inc.` | same | match |
| product | `tailvision` | same | match |
| serialnumber | `tailvision-am62p` | hostname (`hostname` → `tailvision-am62p`) | match |
| configuration / MaxPower | `touch + keyboard` / `500` | same | match |
| functions linked in `c.1` | `hid.keyboard`, `hid.touch` (2) | 2 HID | match |
| hid.touch | protocol 0, subclass 0, report_length 5 | 0/0/5 | match |
| hid.keyboard | protocol 1, subclass 1, report_length 8 | 1/1/8 | match |
| `max_speed` | `super-speed-plus` (configfs default, not written by tailvision) | not in §2 | note only |

These are what the unit *offers*; the host's view (enumerated strings,
interface numbers, endpoint addresses, speed) was not observable.

### 5.2 HID report descriptors as read — gadget side only

`od -An -tx1 -v …/functions/hid.{touch,keyboard}/report_desc` on the Pi:

```text
touch (45 bytes):
05 0d 09 04 a1 01 09 22 a1 02 09 42 15 00 25 01 75 01 95 01 81 02 95 07 81 03
05 01 09 30 26 ff 7f 75 10 95 01 81 02 09 31 81 02 c0 c0
keyboard (63 bytes):
05 01 09 06 a1 01 05 07 19 e0 29 e7 15 00 25 01 75 01 95 08 81 02 95 01 75 08
81 03 95 05 75 01 05 08 19 01 29 05 91 02 95 01 75 03 91 03 95 06 75 08 15 00
25 65 05 07 19 00 29 65 81 00 c0
```

Byte-identical to §2.2: the touch descriptor carries `95 07 81 03` after the
tip switch (no "In Range", the `0961fc4` fix), no MT usages; the keyboard is
the 63-byte boot keyboard. So the live gadget is the one the §1 code writes
(post-`0961fc4`, consistent with the Oct-18 tree). The host's copy
(`usbhid-dump`, `/sys/class/hidraw/*/device/report_descriptor`) could not be
read: no HID device exists on the AM62P.

### 5.3 Touch: corners and centre — NOT RUN

Taps were sent to the 1024x600 manual-corner screenshot; each failed on the
Pi before any report left it:

| Call (19:29 JST) | Reply |
|---|---|
| `tap(512, 300)` (centre) | error `write /dev/hidg0 (is the USB cable plugged into a host?): Cannot send after socket shutdown (os error 108)` |
| `tap(1024, 600)` (bottom-right corner) | same error |
| `tap(2000, 300)` | error `(2000, 300) is outside the 1024x600 screenshot` (the §3.2 range check works) |

The error replies carry no digitizer values, so even the Pi-side mapping
could not be compared with §3.2 this time (the 2026-12-14 run of plan #489
did: `tap(1225,866)` on 2450x1732 → `digitizer (16384, 16384)`, as
predicted). The other three corners were not sent: the result could only be
the same error. AM62P display resolution for the mapping: `1024x600`
(`/sys/class/drm/card0-LVDS-1/modes`).

### 5.4 Touch: tap — NOT RUN

No report reached the host (§5.3). `evtest --grab` needs an input node that
did not exist.

### 5.5 Touch: swipe — NOT RUN

`swipe(0,0 → 1024,600)` → `write /dev/hidg0 (is the USB cable plugged into a
host?): Cannot send after socket shutdown (os error 108)`.

### 5.6 Keyboard: type_text — NOT RUN

`type_text("a")` → `write /dev/hidg1 (…): Cannot send after socket shutdown
(os error 108)`. `type_text("é")` → `typed 0 of 1 characters` (a skipped
non-ASCII character writes nothing, so it "succeeds", as §4.3 says). The 95
printable characters, `\n` and `\t` were not sent: each call would fail on the
first write.

### 5.7 Keyboard: press_key and modifiers — NOT RUN

| Call | Reply |
|---|---|
| `press_key("esc")` | error `write /dev/hidg1 (…): Cannot send after socket shutdown (os error 108)` |
| `press_key("f13")` | error `unknown key "f13"` (matches §4.4) |
| `press_key("a", modifiers="hyper")` | error `unknown modifier "hyper"` (matches §4.2) |

The validation errors come before any write, so they are Pi-side only. No
named key or modifier combination reached the host.

### 5.8 LCD effect — NOT RUN

Nothing arrived, so nothing on the LCD could react to the gadget. Host-side
monitor during all calls (10:28:59-10:31:29 UTC):
`udevadm monitor --kernel --subsystem-match=usb/hid/input` printed **0
uevents**, `dmesg -w` printed only `wlan: … SCAN` lines, and a 5 s poll of the
Pi's UDC state read `not attached` 30 of 30 times (19:28:57-19:31:24 JST). The
Pi's journal logged each failed call as `WARN … response error … os error
108` (ids 5-9) and the three validation errors (ids 10, 11, 13).
`libinput debug-events` was not available (no `libinput` binary on the
AM62P).

### 5.9 Restore proof

Nothing reached the AM62P, so there was nothing to undo on the demo.

| | Before (19:25:44 JST) | After (19:31:56 JST) |
|---|---|---|
| Pi sha256 | `fdc5edf60aa100c54a4ac334714285c34be6946af0c2483c265b1dfdfabdf63e` | same |
| Pi binary size / mtime | 5 377 608 / 2026-10-18 01:59:07.15 | same |
| Pi service | active, MainPID 704, NRestarts 0, since 2026-10-29 09:58:10 JST | same |
| Pi UDC | `not attached` | `not attached` |
| Pi `ls -A ~` / `/tmp` | as in §5.0 | identical lists (no new files) |
| AM62P `lsusb` / HID devices / input devices | 3 / 0 / 3 | 3 / 0 / 3 |
| AM62P demo | `slint-fx-demo` up | `slint-fx-demo` up 32 min (not restarted) |
| AM62P leftover processes | — | `pgrep -a 'evtest|libinput|udevadm|dmesg'` → none (one `dmesg -w` of this session's monitor outlived its `timeout` and was stopped with `pkill -u torizon -x dmesg`) |
| LCD (manual corners, 1024x600) | Shader Effects page, Glow card framed, Intensity slider ≈75 %, no dialog | same page, same Glow frame, slider at the same spot; only the animated cards differ (Transition mid-transition with yellow noise, Magnifier lens at another position) — the demo's own animation |

Nothing was written on either device: no file, config, sysfs/configfs or
debugfs write, no restart, no package. The only root use was `sudo -n cat`
of `/sys/kernel/debug/usb/31000000.usb/{mode,link_state}` and
`/sys/kernel/debug/gpio` on the AM62P. (Listing configfs on the Pi shows
`configs/c.1/bmAttributes` with an mtime of 19:32 — configfs reports the
lookup time for an attribute that was never written; it was only read.)

### 5.10 Not run

- **All host-side checks** (lsusb -v of `1d6b:0104`, hid-generic binding,
  udev ID_INPUT_*, host-read report descriptors, evtest/od of the gadget's
  event nodes, corners/centre, tap, swipe, the 95 ASCII characters, `\n`,
  `\t`, named keys, modifiers, LCD effect): the AM62P has no USB host session
  with the gadget (§5.1). This is the third run that found it so
  (2026-12-14 plan #489: Pi `configured` but nothing on the AM62P;
  2026-12-17 gadget-run: EAGAIN; today: `not attached`, ESHUTDOWN).
- **Making a host session**: forcing `31000000.usb` to host role (debugfs
  `mode` write; `/sys/class/usb_role/…` has no `role` attribute) or recabling
  were not done: a config/sysfs write is forbidden and there is no physical
  access.
- **evtest --grab, ctrl+alt+F*/sysrq combos**: no gadget node to grab, so
  none were sent.
- **libinput debug-events**: no `libinput` binary on the AM62P (would have
  been the fallback anyway).
- **Swap to main's binary**: `pi` has no root (pi-board-check.md:9-15,38).
- **LicheeRV units**: their USB-C ports carry the console adapters.
- **Serial console of the AM62P**: not leased to this item.

### 5.11 Handoffs

No code fault was found, so there is nothing for plan #520 (`src/gadget.rs`,
`src/touch.rs`) and no failing-test sketch: every verdict is NOT RUN, none is
FAIL. The gadget-side values that could be read match §2 exactly.

1. **Rig (a person with physical access / the farm owner): the gadget has no
   USB host.**
   - Symptom: tap/swipe/type_text/press_key fail on the Pi with
     `os error 108` (today) or `os error 11` (12-17), or "succeed" with nothing
     on the AM62P (12-14). The Pi has not been enumerated since 2026-12-14
     ≈17:28 JST.
   - Evidence: §5.1 — Pi UDC `not attached`; AM62P `USB_1` (OTG,
     `gpio-usb-b-connector`) in `device` mode, ID pin high, VBUS regulator
     off, link `Disconnected`; the AM62P's host bus shows only its on-board
     hub.
   - Next step (one of): plug the Pi's USB data port (the Zero W's "USB",
     not "PWR IN") into a **host** port of the Dahlia carrier (the USB2744
     hub's Type-A ports); or, if it must stay on `USB_1`, use a cable/adapter
     that grounds the ID pin (OTG host adapter) so the connector driver
     switches `31000000.usb` to host and turns on VBUS. Then re-run this
     section unchanged; check first that the Pi's UDC reads `configured` and
     the AM62P's `lsusb` lists `1d6b:0104`.
2. **Observation for plan #520 (not a fault, no test needed):** the error
   reply of `tap`/`swipe` does not include the digitizer values it computed,
   so with the host absent the mapping cannot be checked from the reply.
   Optional: also a cheaper pre-check — reading
   `/sys/class/udc/<udc>/state` before writing and replying "USB host not
   attached (UDC state: not attached)" would name the real cause instead of
   "is the USB cable plugged into a host?".

### 5.11a Recheck after the AM62P reboot (20:18 JST)

The task moved to another worker and the devices were read again, read only,
at 20:18:41 JST (11:18:44 UTC). The AM62P had been rebooted about 3 minutes
earlier (`uptime` → `up 3 min`), and `slint-fx-demo` was up 2 minutes. That
reboot was not done by this session. The state did not change:

- AM62P: `lsusb` lists only the root hub, the USB2744 hub and its controller.
  `/sys/bus/hid/devices` is empty, and the input devices are still only
  `gpio-keys`, `tps65219-pwrbutton` and `ilitek_ts`. `31000000.usb` reports
  `mode` `device`, `link_state` `Disconnected`, UDC `not attached`. `dmesg`
  has only the boot-time hub enumeration.
- Pi: UDC `not attached`. The `dwc2` lines in `dmesg` end at
  `[4237137.277313]` (2026-12-17), so a fresh AM62P boot did not even cause
  a bus reset. sha256 `fdc5edf6…df63e`, MainPID 704, NRestarts 0, active.
  `~` and `/tmp` match §5.0.

This rules out a host session that might only appear at boot. The port is in
device role from power-up, so the handoff in §5.11 (recable to a host port,
or use an ID-grounding OTG adapter) stands. A software role switch would need
a root debugfs write, which this item's rules forbid. No answer came on
whether a later run may make that switch, so it was not done.

### 5.12 Verdicts

- Descriptors on the host (1d6b:0104, manufacturer, serial = hostname, two HID interfaces): **NOT RUN** — not enumerated by the AM62P; gadget-side configfs matches (1d6b:0104, `Signal Slot Inc.`, serial `tailvision-am62p`, hid.touch 0/0/5 + hid.keyboard 1/1/8)
- HID report descriptors: **NOT RUN** on the host — gadget-side bytes match §2.2 exactly (45-byte touch without In Range, 63-byte boot keyboard)
- Touch corners + centre mapping: **NOT RUN** — `tap` → `os error 108` on the Pi; out-of-range point rejected as expected
- Single-finger tap: **NOT RUN** — no report left the Pi
- Continuous swipe: **NOT RUN** — `swipe` → `os error 108`
- All 95 printable ASCII under US layout with shift: **NOT RUN** — `type_text("a")` → `os error 108`; non-ASCII skipped (`typed 0 of 1`)
- press_key named keys: **NOT RUN** — `press_key("esc")` → `os error 108`; `f13` rejected as expected
- Modifiers: **NOT RUN** — unknown modifier rejected as expected; no combo reached the host
- LCD effect: **NOT RUN** — nothing arrived; 0 uevents, 0 USB/HID kernel lines
- Restore: **PASS** — Pi sha256/PID 704/NRestarts 0 unchanged, no new files; AM62P demo on the same page and state, no leftover processes

## 6. Earlier board session (2026-12-14), kept from main

This section is the separate board check of 2026-12-14 that main already
held at this path (commit `7f9b255`); it is kept unchanged except that its
headings are two levels lower.

### Board check: Pi Zero W USB gadget, input events and RSS (tailvision-am62p → verdin-am62p)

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

#### 0. Baseline on the Pi (before and after)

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

#### 1. AM62P HID enumeration (verdin-am62p, ssh, read-only)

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

#### 2. tap / type_text / press_key with evtest running on the AM62P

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

##### Screenshot / shot.jpg after the input

| Call | Result |
|---|---|
| `take_screenshot region=[1300,950,4050,2592]` (before) | 2450×1732, 272 KB, fills 30 %: the AM62P LCD showing the Slint "Shader Effects" demo (Ripple, Pixelate, … cards), with a large glare spot on the left half |
| `take_screenshot region=… output_width=800` (after) | 800×694, 54 KB, fills 21 %. Detection drifted between the two calls (TR `x=4005` → `3242`, so the second crop cuts off the right card). Same demo, no visible reaction to the taps or to "abc" + space: there is no text field on this page. This is consistent with the input not arriving, but is not proof (the demo shows no visible effect for a tap on its title either) |
| `/shot.jpg` | HTTP 200, 1 013 036 bytes, 9.4 s, JPEG 4608×2592 (raw frame; AM62P LCD lower right, desk and cables) |
| `capture_debug` | 4608×2592, 971 KB. This time it outlined **4 screens** (1 desk/cable region above the LCD, 2 the upper half of the LCD, 3 the lower half, 4 the right cards); the green default pick has TL=(2952,1069) BR=(3911,1975), fills 7 %. The numbering differs again from the 1-screen result of the earlier survey (see `docs/pi-board-check.md` handoff 1) |

No image was committed.

#### 3. Pi tailvision RSS (`/proc/704/status`, `/proc/meminfo`)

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

#### Run on the board / Not run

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

#### Handoff

- The next step for the gadget path is a person checking the Pi's data cable
  (the Pi has said `configured` for 6.7 days without a change; the AM62P, up
  8 h, has no matching device). Until that is fixed, tap/type cannot be
  verified end to end.
- The Pi RSS numbers are the Oct 18 build's; re-measure after a swap.
