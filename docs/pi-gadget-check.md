# Gadget check on the AM62P host: what it should see

- Written 2026-12-19, host-only, from the source at main `b1dd22d` and git
  history. Nothing here was run on a device.
- Unit: `tailvision-am62p`, the Raspberry Pi Zero W camera unit running
  tailvision (its MCP server), with its USB gadget plugged into
  `verdin-am62p` (target:am62p), the USB host. The earlier survey of the unit
  is [pi-board-check.md](pi-board-check.md) (2026-12-13).
- **Status: expected values only; observations pending (board session).**
  Every value below is derived from the code, not from the rig. The board
  session fills in the empty sections of §5 and records every deviation as a
  handoff (§5.11).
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

Everything below is to be filled in by the board session
(plan #534, item gadget-run). Record commands, raw output and screenshots;
mark anything not run in §5.10. Every deviation from §1-§4 goes to §5.11 as
a handoff with a failing-test sketch.

### 5.1 Host descriptors (lsusb -v, dmesg)

_Record: `lsusb -v` for 1d6b:0104 (device, configuration, both interfaces,
endpoints, both HID report descriptors), the enumeration lines from `dmesg`,
`cat /proc/bus/input/devices` and the `udevadm info` ID_INPUT properties of
both input devices. Compare with §2.1-§2.3._

### 5.2 HID report descriptors as read

_Paste both report descriptors byte for byte as the host read them and their
lengths; compare with §2.2 (45 bytes touch / 63 bytes keyboard, no In Range,
no MT usages)._

### 5.3 Touch: corners and centre

_Run: take_screenshot (region=[1300,950,4050,2592] or the best current
detection), read WxH from its reply, tap the four corners and the centre per
§3.2 (a few pixels inside is fine), with evtest running. Record: the tool
reply digitizer values and the evtest ABS_X/ABS_Y for each; whether the AM62P
display shows the touch at the matching spot._

### 5.4 Touch: tap

_Record: one tap with default hold_ms and one with a long hold (800+); the
evtest sequence (BTN_TOUCH transitions, timing ≈ hold_ms); the reply text._

### 5.5 Touch: swipe

_Record: one swipe with default duration_ms over the evtest log: number of
reports, interval, monotonic path from `from` to `to`, BTN_TOUCH 1
throughout; the reply text. Note whether the AM62P scrolled/dragged
continuously._

### 5.6 Keyboard: type_text

_Record: type a string covering lower case, upper case, digits and
punctuation — at least a sample of every class in §4.3 (letters both cases,
digits, the symbol pairs, one `\n` and one `\t` if safe on the focused
widget); the reply's typed/total counts; evtest KEY_* events for the sample
against §4.3._

### 5.7 Keyboard: press_key and modifiers

_Record: a few named keys (enter, esc, arrows, f1..f12 sample) and modifier
combos (ctrl+c, ctrl+shift+…, alt+…, gui+…) with their replies and the
evtest events against §4.2/§4.4. Note what the AM62P did with them._

### 5.8 LCD effect (take_screenshot region=[1300,950,4050,2592])

_Record: before/during/after screenshots of the AM62P LCD showing the effect
of the tap/swipe/type_text (the Slint demo on the LCD reacts to touch and
focus — pi-board-check.md:67). The corners/centre taps should visibly land
at the matching display positions._

### 5.9 Restore proof

_Record: the demo screen back as it was (final screenshot), and that nothing
was changed on either device: the unit's binary sha256 still
`fdc5edf60aa100c54a4ac334714285c34be6946af0c2483c265b1dfdfabdf63e`, service
still active with the same PID, no new files; the AM62P unchanged apart from
the demo screen's own state, which was restored._

### 5.10 Not run

_List anything from the plan that was not run, and why._

### 5.11 Handoffs

_Write confirmed faults here, each with a failing-test sketch (what was sent,
what the host saw, what §1-§4 said should happen, and the smallest test that
reproduces it). Unexplained deviations go here too, even if they turned out
to be rig noise._