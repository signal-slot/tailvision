# HID usage → evdev map — tailvision USB touch/keyboard gadget

Host-only reference for decoding what the tailvision USB gadget puts on the
wire and what the device under test (DUT) should report on its evdev
interfaces. Compiled from tailvision sources and kernel/udev sources only —
**no device access** was used to produce it.

> **Which binary produced the test traffic.** The plan #534 hardware run used
> the tailvision binary installed on the Pi Zero W on **Oct 18**, *not* the
> current main tip `b1dd22d`. Every table below applies to both: all HID
> descriptors, report writers and keycode mappers in `src/gadget.rs` /
> `src/touch.rs` are byte-identical between the Oct-18 revisions (`41b510c`,
> `63de719`) and `b1dd22d` (§4). The only production difference anywhere in
> the HID path is `to_digitizer()` (§3.5, §4), which is not wire-observable.

## 1. Revisions and sources

### 1.1 tailvision revisions

| Revision | Role | `src/gadget.rs` blob | `src/touch.rs` blob |
|---|---|---|---|
| `b1dd22d` | main tip (tree of this document) | `8f1bd9af…` | `769ae299…` |
| `41b510c` | Oct-18 candidate | `b8e55e55…` | `8f6c1a3b…` |
| `63de719` | Oct-18 candidate | `b8e55e55…` (= `41b510c`) | `8f6c1a3b…` (= `41b510c`) |

Both Oct-18 candidates are present in this repository and byte-identical for
these two files (`git diff 41b510c 63de719 -- src/gadget.rs src/touch.rs` is
empty). `gadget.rs` grew from 520 lines (Oct) to 1028 (tip) and `touch.rs`
from 153 to 305, but the growth is in configfs/UDC setup, the MCP surface and
unit tests; every function that writes HID reports is byte-identical (§4).

### 1.2 Kernel and udev sources

- Linux **v6.6** (tag `v6.6`, torvalds/linux): `drivers/hid/hid-input.c`,
  `drivers/hid/hid-core.c`, `drivers/hid/hid-generic.c`, `include/linux/hid.h`,
  `include/uapi/linux/input-event-codes.h`. Line citations are v6.6 unless a
  master line is given too.
- Cross-checked against current **master**: `hid_keyboard[]` (hid-input.c:27)
  is byte-identical between v6.6 and master; master's Tip Switch case sits at
  hid-input.c:1068-1071 and the digitizer property bits at :1001-1005 — same
  behaviour. (Master `hid-core.c` was not re-fetched — rate-limited — so the
  v6.6 citations stand.)
- udev classification: `src/udev/udev-builtin-input_id.c` from **systemd
  main** (fetched 2026-12-17).

## 2. Keyboard — f_hid function `hid.keyboard`

Composite gadget: VID `0x1d6b` (Linux Foundation), PID `0x0104`; f_hid
`report_length` 8 (gadget.rs:79, written at :367-368), boot-protocol keyboard.

### 2.1 Report layout — `KEYBOARD_REPORT_DESC` (gadget.rs:73-78, 63 bytes)

Decoded item by item:

| HID items | Field | Report byte(s) | Direction |
|---|---|---|---|
| UsagePage (Key Codes 0x07), UsageMin 0xE0, UsageMax 0xE7; LogMin 0, LogMax 1; Size 1, Count 8; Input (Data,Var,Abs) | modifiers, one bit each | 0 | IN |
| Size 8, Count 1; Input (Const) | reserved | 1 | IN |
| Count 5, Size 1; UsagePage (LEDs 0x08), UsageMin 1 (NumLock), UsageMax 5 (Kana); Output (Data,Var,Abs); Count 1, Size 3; Output (Const) | LED report | — | OUT |
| Count 6, Size 8; LogMin 0, LogMax 0x65; UsagePage (Key Codes 0x07), UsageMin 0, UsageMax 0x65; Input (Data,Array) | key-code array | 2–7 | IN |

tailvision never uses the LED OUT report.

- `key_report(modifiers, keys)` (gadget.rs:572-579) writes `r[0]=modifiers`,
  `r[1]=0`, `r[2+i]=keys[i]` — at most six codes, extras dropped.
- `key(mods, code)` (:582-587): press, 20 ms, then release report `[0;8]`.
- `type_text(text)` (:590-604): per character — press, 12 ms, release, 12 ms;
  characters `ascii_to_usage` cannot map are silently skipped; the return
  value counts the characters actually typed.

### 2.2 Modifier byte (byte 0)

| Bit | Mask (`MOD_*`, gadget.rs:607-610) | Usage | evdev (US layout) |
|---|---|---|---|
| 0 | `0x01` MOD_CTRL | 0xE0 LeftControl | KEY_LEFTCTRL (29) |
| 1 | `0x02` MOD_SHIFT | 0xE1 LeftShift | KEY_LEFTSHIFT (42) |
| 2 | `0x04` MOD_ALT | 0xE2 LeftAlt | KEY_LEFTALT (56) |
| 3 | `0x08` MOD_GUI | 0xE3 LeftGUI | KEY_LEFTMETA (125) |

Bits 4–7 (right-side modifiers 0xE4–0xE7 → KEY_RIGHTCTRL 97, KEY_RIGHTSHIFT
54, KEY_RIGHTALT 100, KEY_RIGHTMETA 126) exist in the descriptor but
tailvision never sets them.

`parse_modifiers(spec)` (gadget.rs:701-717) — e.g. `"ctrl+shift+x"`: splits
on `+`, trims and lower-cases each token, ignores empty tokens, ORs the bits:

| Accepted name(s) | Bit set |
|---|---|
| `ctrl`, `control` | 0x01 |
| `shift` | 0x02 |
| `alt`, `option` | 0x04 |
| `gui`, `meta`, `super`, `win`, `cmd` | 0x08 |

Any other token fails with `unknown modifier "…"`.

### 2.3 `ascii_to_usage()` — every character (gadget.rs:613-658)

US layout. A shifted character carries MOD_SHIFT (`0x02`) in byte 0 **of the
same press report**; the release report zeroes modifier and code together.

Letters — usage `0x04 + (letter − 'a')`:

| Usage | unshifted | shifted (mods 0x02) | evdev | code |
|---|---|---|---|---|
| 0x04 | `a` | `A` | KEY_A | 30 |
| 0x05 | `b` | `B` | KEY_B | 48 |
| 0x06 | `c` | `C` | KEY_C | 46 |
| 0x07 | `d` | `D` | KEY_D | 32 |
| 0x08 | `e` | `E` | KEY_E | 18 |
| 0x09 | `f` | `F` | KEY_F | 33 |
| 0x0A | `g` | `G` | KEY_G | 34 |
| 0x0B | `h` | `H` | KEY_H | 35 |
| 0x0C | `i` | `I` | KEY_I | 23 |
| 0x0D | `j` | `J` | KEY_J | 36 |
| 0x0E | `k` | `K` | KEY_K | 37 |
| 0x0F | `l` | `L` | KEY_L | 38 |
| 0x10 | `m` | `M` | KEY_M | 50 |
| 0x11 | `n` | `N` | KEY_N | 49 |
| 0x12 | `o` | `O` | KEY_O | 24 |
| 0x13 | `p` | `P` | KEY_P | 25 |
| 0x14 | `q` | `Q` | KEY_Q | 16 |
| 0x15 | `r` | `R` | KEY_R | 19 |
| 0x16 | `s` | `S` | KEY_S | 31 |
| 0x17 | `t` | `T` | KEY_T | 20 |
| 0x18 | `u` | `U` | KEY_U | 22 |
| 0x19 | `v` | `V` | KEY_V | 47 |
| 0x1A | `w` | `W` | KEY_W | 17 |
| 0x1B | `x` | `X` | KEY_X | 45 |
| 0x1C | `y` | `Y` | KEY_Y | 21 |
| 0x1D | `z` | `Z` | KEY_Z | 44 |

Digits, control characters and symbols:

| Character | mods (byte 0) | usage | evdev | code |
|---|---|---|---|---|
| `1`–`9` | 0x00 | 0x1E–0x26 (`0x1E + c − '1'`) | KEY_1–KEY_9 | 2–10 |
| `0` | 0x00 | 0x27 | KEY_0 | 11 |
| `!` | 0x02 | 0x1E | KEY_1 | 2 |
| `@` | 0x02 | 0x1F | KEY_2 | 3 |
| `#` | 0x02 | 0x20 | KEY_3 | 4 |
| `$` | 0x02 | 0x21 | KEY_4 | 5 |
| `%` | 0x02 | 0x22 | KEY_5 | 6 |
| `^` | 0x02 | 0x23 | KEY_6 | 7 |
| `&` | 0x02 | 0x24 | KEY_7 | 8 |
| `*` | 0x02 | 0x25 | KEY_8 | 9 |
| `(` | 0x02 | 0x26 | KEY_9 | 10 |
| `)` | 0x02 | 0x27 | KEY_0 | 11 |
| newline `\n` | 0x00 | 0x28 | KEY_ENTER | 28 |
| tab `\t` | 0x00 | 0x2B | KEY_TAB | 15 |
| space | 0x00 | 0x2C | KEY_SPACE | 57 |
| `-` | 0x00 | 0x2D | KEY_MINUS | 12 |
| `_` | 0x02 | 0x2D | KEY_MINUS | 12 |
| `=` | 0x00 | 0x2E | KEY_EQUAL | 13 |
| `+` | 0x02 | 0x2E | KEY_EQUAL | 13 |
| `[` | 0x00 | 0x2F | KEY_LEFTBRACE | 26 |
| `{` | 0x02 | 0x2F | KEY_LEFTBRACE | 26 |
| `]` | 0x00 | 0x30 | KEY_RIGHTBRACE | 27 |
| `}` | 0x02 | 0x30 | KEY_RIGHTBRACE | 27 |
| `\` | 0x00 | 0x31 | KEY_BACKSLASH | 43 |
| `\|` | 0x02 | 0x31 | KEY_BACKSLASH | 43 |
| `;` | 0x00 | 0x33 | KEY_SEMICOLON | 39 |
| `:` | 0x02 | 0x33 | KEY_SEMICOLON | 39 |
| `'` | 0x00 | 0x34 | KEY_APOSTROPHE | 40 |
| `"` | 0x02 | 0x34 | KEY_APOSTROPHE | 40 |
| `` ` `` | 0x00 | 0x35 | KEY_GRAVE | 41 |
| `~` | 0x02 | 0x35 | KEY_GRAVE | 41 |
| `,` | 0x00 | 0x36 | KEY_COMMA | 51 |
| `<` | 0x02 | 0x36 | KEY_COMMA | 51 |
| `.` | 0x00 | 0x37 | KEY_DOT | 52 |
| `>` | 0x02 | 0x37 | KEY_DOT | 52 |
| `/` | 0x00 | 0x38 | KEY_SLASH | 53 |
| `?` | 0x02 | 0x38 | KEY_SLASH | 53 |

**Every other character** → `None` → skipped by `type_text()`.

### 2.4 `key_name_to_usage()` — every accepted name (gadget.rs:663-698)

The name is trimmed and lower-cased first. Named keys always use modifier
byte `0x00` (no named key can be shifted).

| Accepted name(s) | usage | evdev | code |
|---|---|---|---|
| `enter`, `return` | 0x28 | KEY_ENTER | 28 |
| `esc`, `escape` | 0x29 | KEY_ESC | 1 |
| `backspace` | 0x2A | KEY_BACKSPACE | 14 |
| `tab` | 0x2B | KEY_TAB | 15 |
| `space` | 0x2C | KEY_SPACE | 57 |
| `capslock` | 0x39 | KEY_CAPSLOCK | 58 |
| `printscreen` | 0x46 | KEY_SYSRQ | 99 |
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
| `f1`–`f12` | 0x3A–0x45 (`0x3A + n − 1`) | KEY_F1–KEY_F12 | 59–68, then 87, 88 |
| a single character | via `ascii_to_usage` (§2.3) | may carry MOD_SHIFT | |
| `f13` and beyond, any other multi-char name | — | `None` (rejected) | |

`printscreen` note: usage 0x46 maps to code 99, whose uapi name is
**KEY_SYSRQ** (input-event-codes.h:174; evtest prints `SYSRQ`). It is *not*
KEY_PRINT (210, "AC Print", input-event-codes.h:288).

### 2.5 `hid_keyboard[]` semantics and usages tailvision never emits

The keycode array is decoded through `hid_keyboard[256]`
(hid-input.c:27-44, a positional table indexed by `usage & 0xFF`) in the
`case HID_UP_KEYBOARD` branch of `hidinput_hid_event` (hid-input.c:747-757):
`EV_REP` is set once at bind (:748); a usage whose table entry is 0 is
ignored (:752). All KEY_* names/codes above are read off that table and
cross-checked against input-event-codes.h.

Within the usage range the descriptor allows (0x00–0x65 plus 0xE0–0xE7),
tailvision can **never** emit:

| Usage | HID name | hid_keyboard[] → evdev | code |
|---|---|---|---|
| 0x32 | Non-US \# | KEY_BACKSLASH | 43 |
| 0x47 | ScrollLock | KEY_SCROLLLOCK | 70 |
| 0x48 | Pause | KEY_PAUSE | 119 |
| 0xE4–0xE7 | Right Ctrl/Shift/Alt/GUI | KEY_RIGHTCTRL / KEY_RIGHTSHIFT / KEY_RIGHTALT / KEY_RIGHTMETA | 97 / 54 / 100 / 126 |

(0xE4–0xE7 are unreachable only because tailvision never sets modifier bits
4–7; 0x32/0x47/0x48 are unreachable because neither mapper produces them.)

MSC_SCAN (§2.6) carries the full 32-bit usage id: keyboard-page usage
`0x000700xx` = decimal `458752 + xx` (e.g. `a` = 458756, Enter = 458792,
LeftCtrl = 458976).

### 2.6 Expected evdev events

- Exactly **one `EV_SYN`/`SYN_REPORT` per 8-byte input report**
  (`hidinput_report_event`, hid-input.c:1740-1750, called from
  hid-core.c:2016). `HID_QUIRK_NO_INPUT_SYNC` is only set by hid-multitouch,
  which does not bind here (§3.3).
- **Modifier byte** — eight independent 1-bit VARIABLE fields: a bit produces
  an event only when it **changes** relative to the previous report
  (unchanged-value filter, hid-input.c:1709-1724; `field->value` still holds
  the previous report while the new one is processed).
- **Key-code bytes** — one Data,Array field with **differential reporting**
  (`hid_input_array_field`, hid-core.c:1620-1655): a code present in the
  previous report but not the new one → `EV_KEY 0`; a code present in the new
  one but not the previous → `EV_KEY 1`. Value 0 is "valid" (logical minimum
  0, hid-core.c:1542-1553) but is found in both reports, so empty slots never
  produce events.
- Every EV_KEY state change is preceded by **`EV_MSC`/`MSC_SCAN` (4)**
  carrying the usage id (hid-input.c:1726-1729; MSC_SCAN = 0x04,
  input-event-codes.h:935; the EV_MSC/MSC_SCAN capability bits are set for
  any EV_KEY usage, hid-input.c:1450-1453). ABS/REL events never get an
  MSC_SCAN.

Example — `key(0x00, 0x04)` (`a`) from idle:

```
report [00 00 04 00 00 00 00 00] → MSC_SCAN 458756, KEY_A(30) 1, SYN_REPORT
  20 ms
report [00 00 00 00 00 00 00 00] → MSC_SCAN 458756, KEY_A(30) 0, SYN_REPORT
```

Example — `key(MOD_CTRL, 0x04)` (Ctrl+a):

```
report [01 00 04 00 00 00 00 00] → MSC_SCAN 458976, KEY_LEFTCTRL(29) 1,
                                    MSC_SCAN 458756, KEY_A(30) 1,
                                    SYN_REPORT
  20 ms
report [00 00 00 00 00 00 00 00] → MSC_SCAN 458976, KEY_LEFTCTRL(29) 0,
                                    MSC_SCAN 458756, KEY_A(30) 0,
                                    SYN_REPORT
```

Ordering note: fields are processed in descriptor order, so in the **release**
report the modifier release appears *before* the key-code release inside the
same SYN frame. tailvision does not hold a modifier past key-up the way a
real keyboard does — expected, not a defect.

`type_text("Ab")` types `A` (press `[02 00 04 …]` → KEY_LEFTSHIFT 1, KEY_A 1;
release → KEY_LEFTSHIFT 0, KEY_A 0), 12 ms, then `b` (press `[00 00 05 …]` →
KEY_B 1; release → KEY_B 0), 12 ms.

## 3. Touch — f_hid function `hid.touch`

Same composite device; f_hid `report_length` 5 (gadget.rs:70, written at
:360-361).

### 3.1 `TOUCH_REPORT_DESC` decoded (gadget.rs:45-69, 45 bytes)

| Bytes (items) | Meaning |
|---|---|
| `05 0D` | Usage Page (Digitizers, 0x000d) |
| `09 04` | Usage (Touch Screen, 0x000d0004) — application collection |
| `A1 01` | Collection (Application) |
| `09 22` | Usage (Finger, 0x000d0022) — logical collection |
| `A1 02` | Collection (Logical) |
| `09 42` | Usage (Tip Switch, 0x000d0042) |
| `15 00` `25 01` | Logical Minimum 0, Logical Maximum 1 |
| `75 01` `95 01` `81 02` | 1-bit Input (Data,Var,Abs) → **byte 0, bit 0 = tip switch** |
| `95 07` `81 03` | 7-bit Input (Const) padding → byte 0, bits 1–7 |
| `05 01` | Usage Page (Generic Desktop, 0x0001) |
| `09 30` `26 FF 7F` `75 10` `95 01` `81 02` | X (0x00010030), logical max 32767, 16-bit Input → **bytes 1–2, little-endian** |
| `09 31` `81 02` | Y (0x00010031), 16-bit Input → **bytes 3–4, little-endian** |
| `C0 C0` | End Collection ×2 |

Consequences:

- `Logical Minimum (0)` is set once for the tip switch and never re-set, so it
  persists (HID global item) → the X/Y logical range is **[0, 32767]**.
- **No ContactID** (0x000d0051) → decides driver binding (§3.3).
- **No In Range** (0x000d0032) → no BTN_TOOL_FINGER (§3.3, §3.4). The
  omission is deliberate — see the design comment at gadget.rs:38-44.
- **No Physical items** → axis resolution is reported as 0 (§3.3).

### 3.2 Report layout — `touch_report()` (gadget.rs:541-546)

| byte 0 | bytes 1–2 | bytes 3–4 |
|---|---|---|
| tip: `0x01` down / `0x00` up | X, little-endian, `x.min(TOUCH_MAX)` | Y, little-endian, `y.min(TOUCH_MAX)` |

`TOUCH_MAX = 32767` (gadget.rs:36). Writers:

- `tap(x, y, hold)` (:549-554): down at (x, y), sleep `hold`, **up at the
  same (x, y)**.
- `swipe(from, to, duration)` (:557-570): `steps = (duration_ms / 16).clamp(4,
  120)`; down at `from`; then `steps` down-reports at linearly interpolated
  positions (`t = i/steps` in f32, `.round()` to u16 — the last lands exactly
  on `to`), sleeping `duration/steps` before each; then 30 ms; then up at
  `to`.
- MCP surface (main.rs:507-521 `point()`, :528 `tap`, :549 `swipe`): the
  tools take pixels of the last screenshot (or of the raw frame with
  `frame_coords`), map them to normalised (u, v) via `screenshot_to_screen`
  (touch.rs:40-67) or `frame_to_screen` (:70-88), then `to_digitizer` (§3.5).
  `tap` defaults to hold 60 ms (capped 10 s); `swipe` to 300 ms (clamped
  50 ms–10 s). Tool results echo the digitizer counts — those are exactly the
  wire values.

### 3.3 Host binding and capabilities

- **Driver: hid-generic, not hid-multitouch.** hid-core switches a device to
  `HID_GROUP_MULTITOUCH` only if its report descriptor contains a ContactID
  usage (`hid_scan_input_usage`, hid-core.c:781-787; HID_DG_CONTACTID =
  0x000d0051, include/linux/hid.h:303); otherwise the group stays
  `HID_GROUP_GENERIC` (hid-core.c:890-891). hid-generic matches every group
  (`hid_table`, hid-generic.c:70-72), and hid-multitouch binds only via its
  `mt_devices[]` table or the MULTITOUCH group. So standard hid-input
  decoding applies, and one evdev device is registered for the function.
- **Device name**: `input_dev->name = hid->name` (hid-input.c:2085), set by
  the USB transport layer (for this gadget, the USB product string written at
  gadget.rs:347). The per-application "Touchscreen"/"Keyboard" suffixes
  (hid-input.c:2016-2045) apply only with `HID_QUIRK_INPUT_PER_APP` **and**
  more than one application collection; tailvision has exactly one per
  function → **no suffix**. (The actually observed name belongs to the
  enumeration item.)
- **Capabilities**:
  - `EV_KEY`: **BTN_TOUCH (330)** only — Tip Switch maps via
    `map_key_clear(BTN_TOUCH)` (hid-input.c:1008-1013; BTN_TOUCH = 0x14a,
    input-event-codes.h:412). This also brings in `EV_MSC`/`MSC_SCAN`
    (hid-input.c:1450-1453).
  - **No BTN_TOOL_FINGER** — only In Range (0x32) maps to it
    (hid-input.c:961-990); the descriptor omits In Range.
  - `EV_ABS`: **ABS_X (0) and ABS_Y (1)** — Generic Desktop X/Y absolute →
    `map_abs_clear(usage & 0xf)` (hid-input.c:877-883); absinfo comes from
    the logical min/max: **min 0, max 32767, fuzz 0, flat 0**
    (hid-input.c:1408-1419; ABS_X/ABS_Y = 0/1, input-event-codes.h:842-843).
    **Resolution 0**: `hidinput_calc_abs_res` returns 0 without Physical
    items (hid-input.c:246-256).
  - **Neither INPUT_PROP_DIRECT nor INPUT_PROP_POINTER**: hid-input sets
    DIRECT only for application usage 0x02 (Pen) and POINTER for 0x01
    (Digitizer) (hid-input.c:942-946); tailvision's application usage is 0x04
    (Touch Screen) → neither bit.
  - Out-of-range axis values would be clamped to [0, 32767] by hid-input
    anyway (no Null-state item → clamp path, hid-input.c:1556-1578) —
    belt-and-braces on top of `touch_report`'s `min(TOUCH_MAX)`.
- **udev classification → touchscreen**: `has_abs_coordinates` (ABS_X &&
  ABS_Y; udev-builtin-input_id.c:182) plus `has_touch` (BTN_TOUCH; :207), no
  stylus/pen (:195-196), no `finger_but_no_pen` (:197 — BTN_TOOL_FINGER is
  absent), no mouse buttons (:198-205) → `is_touchscreen` (:234-247) →
  **`ID_INPUT_TOUCHSCREEN=1`** (:317-319). It is *not* a touchpad (that would
  need BTN_TOOL_FINGER without INPUT_PROP_DIRECT), *not* a tablet (needs
  BTN_TOOL_PEN/BTN_STYLUS), *not* an absolute mouse (needs mouse buttons).
  libinput therefore handles it as a direct touchscreen. This matches the
  rationale in gadget.rs:38-44.

### 3.4 Expected evdev events

One `SYN_REPORT` per report. A tip transition emits `MSC_SCAN 852034`
(0x000d0042) then `BTN_TOUCH 1`/`0`. ABS_X/ABS_Y are emitted only when the
count **differs from the previous report** (unchanged-value filter,
hid-input.c:1709-1724).

`tap(x, y, hold)` at a point **new since the previous report**:

```
down [01 xl xh yl yh] → MSC_SCAN 852034, BTN_TOUCH(330) 1, ABS_X x, ABS_Y y, SYN_REPORT
  hold
up   [00 xl xh yl yh] → MSC_SCAN 852034, BTN_TOUCH(330) 0, SYN_REPORT   ← coords identical: ABS filtered
```

- A **second tap at the same point** shows only BTN_TOUCH 1/0 — no ABS events
  (values unchanged since the previous report).
- **First-report edge case**: field state starts at zero (hid-core.c:98-107,
  kzalloc), so a tap at digitizer (0, 0) as the very first report after bind
  also has its ABS_X/ABS_Y suppressed.
- **swipe**: down at `from` (BTN_TOUCH 1 + ABS), then one report per step —
  each with new ABS_X/ABS_Y unless two consecutive interpolated positions
  round to the same counts (those are silently dropped) — then up at `to`
  (BTN_TOUCH 0 only; the coords equal the last down report's).
- The keyboard function gets `ID_INPUT_KEYBOARD=1` from udev: it passes the
  "full keyboard" test (all of the first 32 key bits except bit 0 set,
  udev-builtin-input_id.c:364-369), because the descriptor declares the whole
  0x00–0x65 usage range and hid-input sets every mapped KEY bit at bind time
  — including codes tailvision never emits. Its events are per §2.6.

### 3.5 Digitizer maths — `to_digitizer()`

Pipeline: image pixel → (u, v) ∈ [0,1]² → digitizer counts.

```rust
// b1dd22d — src/touch.rs:92-95
pub fn to_digitizer(u: f32, v: f32) -> (u16, u16) {
    let axis = |t: f32| (t.clamp(0.0, 1.0) * TOUCH_MAX as f32).round() as u16;
    (axis(u), axis(v))
}
```

```rust
// 41b510c / 63de719 — src/touch.rs:92-97 (the ONLY production difference in the HID path)
pub fn to_digitizer(u: f32, v: f32) -> (u16, u16) {
    (
        (u * TOUCH_MAX as f32).round() as u16,
        (v * TOUCH_MAX as f32).round() as u16,
    )
}
```

- **Expected wire value**: `X = round(clamp(u, 0, 1) × 32767)`,
  `Y = round(clamp(v, 0, 1) × 32767)`, where `round` is `f32::round` — halves
  away from zero. Inverse: `u ≈ X / 32767`; quantisation error ≤ 0.5 counts
  (≈ 1.5e-5 of the axis). Reference points: `to_digitizer(0.0, ·) → 0`,
  `to_digitizer(0.5, ·) → 16384` (16383.5 rounds away from zero),
  `to_digitizer(1.0, ·) → 32767`.
- **The clamp difference is not wire-observable**: (1) every production
  caller passes values already in [0,1] — `frame_to_screen` rejects anything
  beyond ±0.02 outside the quad, then clamps to [0,1] (touch.rs:84-87), and
  `screenshot_to_screen` clamps (:66); (2) `touch_report` clamps counts to
  `TOUCH_MAX` regardless (gadget.rs:543-544); (3) Rust's `as u16` cast
  saturates, so even the old code cannot wrap — old `to_digitizer(1.5, 0)`
  returned 49151 *from the function* while the wire still saw 32767; the new
  code returns 32767 directly. NaN/negative inputs give 0 in both versions.
- **Orientation**: u grows left→right and v top→bottom across the screen quad
  (corners TL, TR, BR, BL correspond to unit-square (0,0), (1,0), (1,1),
  (0,1); touch.rs:79-83). tailvision performs no axis inversion anywhere; the
  DUT sees ABS_X growing rightward and ABS_Y downward in the orientation the
  quad was calibrated for. Any further transform (e.g. panel rotation on the
  DUT) happens outside tailvision.

## 4. Version differences (`b1dd22d` vs `41b510c` vs `63de719`)

`41b510c` and `63de719` are both present and byte-identical for
`src/gadget.rs` and `src/touch.rs`; either represents the Oct-18 installed
binary's code. Every row was compared by extracting the function from
`git show <rev>:src/gadget.rs` (and `src/touch.rs`) and diffing Oct vs tip:

| Component | b1dd22d | 41b510c | 63de719 | Differs? |
|---|---|---|---|---|
| `TOUCH_REPORT_DESC` (gadget.rs:45-69) | ✓ | ✓ | ✓ | **no** |
| `KEYBOARD_REPORT_DESC` (gadget.rs:73-78) | ✓ | ✓ | ✓ | **no** |
| `TOUCH_REPORT_LEN` 5 / `KEYBOARD_REPORT_LEN` 8 / `TOUCH_MAX` 32767 | ✓ | ✓ | ✓ | **no** |
| `touch_report` / `tap` / `swipe` | ✓ | ✓ | ✓ | **no** |
| `key_report` / `key` / `type_text` | ✓ | ✓ | ✓ | **no** |
| `ascii_to_usage` / `key_name_to_usage` / `parse_modifiers` | ✓ | ✓ | ✓ | **no** |
| `MOD_CTRL` / `MOD_SHIFT` / `MOD_ALT` / `MOD_GUI` | ✓ | ✓ | ✓ | **no** |
| `screenshot_to_screen` / `frame_to_screen` | ✓ | ✓ | ✓ | **no** |
| **`to_digitizer` (touch.rs:92)** | **with clamp** | **without clamp** | **without clamp** | **YES** — not wire-observable (§3.5) |
| rest of gadget.rs / touch.rs (configfs setup, MCP surface, unit tests) | 1028 / 305 lines | 520 / 153 lines | 520 / 153 lines | yes — no HID-wire effect |

**All tables in §2–§3 therefore apply unchanged to the Oct-18 binary used in
the hardware run and to main tip `b1dd22d`.**

## 5. Citation index

Kernel **v6.6** (torvalds/linux, tag `v6.6`):

- `drivers/hid/hid-input.c` — `hid_keyboard[]` :27-44; keyboard usage case
  :747-757; Generic Desktop X/Y → ABS :877-883; digitizer application-usage
  property bits :942-946; In Range → BTN_TOOL_FINGER :961-990; Tip Switch →
  BTN_TOUCH :1008-1013; EV_MSC/MSC_SCAN capability bits :1450-1453; absinfo
  from logical min/max :1408-1419; out-of-range clamp :1556-1578;
  `hidinput_calc_abs_res` :246-256; unchanged-value filter :1709-1724;
  MSC_SCAN emission :1726-1729; per-report SYN :1740-1750 (called from
  hid-core.c:2016); per-application name suffixes :2016-2045; device name
  :2085.
- `drivers/hid/hid-core.c` — group scan (ContactID → MULTITOUCH) :781-787;
  default group GENERIC :890-891; field zero-initialisation :98-107;
  `search()` :1456-1463; `hid_array_value_is_valid` :1542-1553;
  `hid_input_fetch_field` :1561; `hid_input_var_field` :1597-1613;
  `hid_input_array_field` (differential) :1620-1655; `hid_process_report`
  :1661.
- `drivers/hid/hid-generic.c` — `hid_table` (HID_GROUP_ANY) :70-72.
- `include/linux/hid.h` — HID_UP_DIGITIZER :156; HID_GD_X/Y :192-193;
  HID_DG_TOUCHSCREEN :234; HID_DG_FINGER :239; HID_DG_INRANGE :242;
  HID_DG_TIPSWITCH :254; HID_DG_CONTACTID :303; HID_GROUP_GENERIC/MULTITOUCH
  :398-399.
- `include/uapi/linux/input-event-codes.h` — KEY_ESC 1 :76; KEY_SYSRQ 99
  :174; KEY_LEFTMETA 125 :202; KEY_RIGHTMETA 126 :203; KEY_PRINT 210 :288;
  BTN_TOUCH 0x14a :412; ABS_X/ABS_Y :842-843; MSC_SCAN 4 :935.

Master cross-check: `hid_keyboard[]` byte-identical (clean diff); Tip Switch
case at master hid-input.c:1068-1071; digitizer property bits :1001-1005.

systemd **main** (fetched 2026-12-17): `src/udev/udev-builtin-input_id.c` —
`has_abs_coordinates` :182; stylus/pen/finger flags :195-197; mouse buttons
:198-205; `is_direct` :206; `has_touch` :207; classification :234-247;
`ID_INPUT_*` properties :315-321; `ID_INPUT_KEYBOARD` full-keyboard test
:364-369.

tailvision (this repository): `src/gadget.rs`, `src/touch.rs`, `src/main.rs`
at `b1dd22d` (line numbers as cited above), plus `git show 41b510c:…` and
`git show 63de719:…` for the Oct-18 versions.