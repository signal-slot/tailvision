# Glitch inducer: M5Stack Core Basic LCD

Date: 2026-12-17
Item: m5-glitch-probe (plan #495, video recording to catch LCD glitches)
Base commit: `b1dd22d`

Everything below was measured on real hardware during 2026-12-17, 18:07–18:21
(probe-machine local time), through the connected leases for `m5stack-core-basic`
(serial console via MCP server `serial_m5stack-core-basic`, adapter
`m5stack-core-basic-console:35930`, RFC 2217, 115200 8N1) and `tailvision-02`
(camera, observation only — nothing was installed on it).

**No flashing, no esptool write, no erase happened.** The only intervention on
the M5Stack was DTR-line pulses that reset its running firmware; the board
self-recovered to its normal chart screen every time (~20 resets, every boot
ended in `DONE`, download mode never observed). At the end of the probe the
M5Stack shows its normal screen — the final `take_screenshot` and the quiet
serial reads are documented in §9. The FRDM-MCXA153 was not touched.

## 1. TL;DR — the recipe

Fire one glitch with a single MCP call on the serial server:

```
serial_pulse_line {"line": "dtr", "duration_ms": 5000}
```

- DTR assert pulls EN low: the board is **held in reset**, the ILI9342C
  backlight goes off and the **LCD goes dark within milliseconds**
  (camera-verified, §6).
- DTR deassert releases EN: the board boots, the display is re-initialised and
  the charts are redrawn — **`DONE` ≈ 1.1–1.5 s after the release**, screen
  bright again.
- `duration_ms` is verified working at 20 / 50 / 200 / 1000 / 5000; **the tool
  caps it at 5000** (a request for 15000 is silently clamped — the reply reports
  `"duration_ms": 5000`). A 5000 ms call takes ≈ 5.1–5.3 s wall time.
- Chaining N pulses back-to-back (each call ≈ 5.2 s cycle) holds the board down
  for ≈ 5.2·N seconds: you get N `rst:0x1` banners but only **one** `DONE`,
  because the ≈ 0.2–0.4 s gaps between calls are too short for a full boot.
  Verified at 3× and 5×.
- During a recording: pulse at a known recording offset; the expected video
  signature and the verification steps are in §7.

Do **not** bother with RTS pulses, serial breaks or console connect/disconnect:
none of them resets the board or changes the screen (§8). The firmware accepts
no serial commands at all (§3).

## 2. Trigger mechanism — what was verified

`serial_pulse_line {"line":"dtr","duration_ms":N}` asserts DTR for N ms and
deasserts it. Electrically (CH9102 auto-reset circuit on the YD-ESP32-S3
adapter): DTR assert holds **EN low** — it is a *level*, not an edge, so the
board sits in reset for the whole N ms — and deassert releases EN, which starts
a normal boot.

Verified properties:

- **One pulse = one boot.** Every single pulse (20–5000 ms) produced exactly one
  `rst:0x1 (POWERON_RESET),boot:0x17 (SPI_FAST_FLASH_BOOT)` banner sequence and
  one completed app boot. Never download mode (that would need IO0 low at EN
  release; a plain DTR pulse does not do that).
- **Level-hold proven by chaining.** Three back-to-back 5000 ms pulses gave
  `rst:0x1` ×3 but `DONE` ×1: each deassert released EN and started a boot, the
  first two were cut off by the next assert (≈ 0.2–0.4 s gap < ≈ 1.3 s boot
  time), only the last completed. Five pulses gave `rst:0x1` ×5, `DONE` ×1.
  This is the mechanism for a long, camera-catchable dark window.
- **A controlled gap changes what the frozen boot reaches.** With one pulse
  followed by a ≈ 0.5 s pause (≈ 0.7 s real gap) and then another pulse, the
  gap boot logged `Loaded app` + the `embedded-charts` banner + `line48 ok=true`
  + `bar6 ok=true` but **no `pie5`, no `DONE`** — it was cut off mid-render, and
  the panel kept that partial state (backlight off during the following hold, so
  not visible until the next release). With ≈ 0.2–0.4 s gaps (plain chaining),
  the cut-off boots logged only `Loaded app` — no banner, no charts.
- The board never spontaneously reboots and is stable between experiments
  (serial quiet, 0 bytes over minutes).

Raw RFC 2217 alternative (only if the MCP serial tools are unavailable): the
resource note's TCP sequence for an EN pulse without download mode — connect to
`m5stack-core-basic-console:35930`, disable telnet control negotiation, then
send DTR-off + RTS-on (`EN low`, hold for the glitch duration), then RTS-off so
EN is released with IO0 high → `boot:0x17`. The MCP `serial_pulse_line` DTR
pulse is the tested path; the raw sequence is quoted here for completeness and
was not needed by this probe.

## 3. The running firmware and its serial interface

The M5Stack runs the `embedded-charts` demo firmware (ESP-IDF):

```
rst:0x1 (POWERON_RESET),boot:0x17 (SPI_FAST_FLASH_BOOT)
ESP-IDF v5.5.1-838-gd66ebb86d2e, second-stage bootloader compiled Nov 26 2025 10:51:37
chip revision v3.1
embedded-charts on M5Stack Core Basic, 320x240 RGB565
I (27)  ... second stage start
I (141) ... app loaded
line48 ok=true us=45230
bar6  ok=true us=4004
pie5  ok=true us=791341
DONE
```

- **No serial command interface**: the firmware is silent to CR/LF, `help`,
  `?` and arbitrary text (tested pre-probe). There is no way to make the screen
  change by typing; the reset is the only remotely inducible display event.
- Console connect/disconnect does not reset the board.
- One completed boot logs ≈ 1.66 KB to the console (the full banner above); a
  boot cut off mid-render logs ≈ 1.66 KB minus the `pie5`/`DONE` lines, and one
  cut off at `Loaded app` logs ≈ 1.56 KB (no banner, no chart lines) — see §2.

## 4. Boot / redraw timeline (serial-observed)

Times relative to EN release (DTR deassert), from the boot banners and the
per-chart `us=` values:

| t (after release) | event | evidence |
|---|---|---|
| ≈ 0 | ROM prints `rst:0x1 (POWERON_RESET),boot:0x17 (SPI_FAST_FLASH_BOOT)` | banner |
| ≈ 0.03 s | second stage starts | `I (27)` |
| ≈ 0.14 s | app loaded, banner printed | `I (141)`, `embedded-charts ...` |
| ≈ 0.2 s | `line48` drawn (45.2 ms) | `line48 ok=true us=45230` |
| ≈ 0.2 s | `bar6` drawn (4.0 ms) | `bar6 ok=true us=4004` |
| ≈ 0.2–1.0 s | `pie5` drawn (791.3 ms — dominates the redraw) | `pie5 ok=true us=791341` |
| ≈ 1.1–1.5 s | `DONE` — normal chart screen | `DONE` |

Screen-dark window for one 5000 ms pulse: from DTR assert (≈ instant, backlight
off) until display re-init ≈ 0.2–0.4 s after the release — i.e. dark for
≈ 5.2–5.4 s, then a ≈ 1.1–1.5 s re-light/redraw transient, then normal.

## 5. What the LCD does, consolidated

- **On DTR assert**: backlight off, LCD dark. (Camera-verified, §6.)
- **On release**: ≈ 0.14 s of boot darkness, display init, backlight on,
  charts redraw over ≈ 0.8–1.4 s (`pie5` dominates), `DONE`, normal screen.
- **Chained holds**: dark between releases; the ≈ 0.2–0.4 s gaps let a boot
  reach `Loaded app` but not the charts (serial) — whether the gaps produce a
  brief re-light flicker is not resolvable with single stills (the capture
  moment inside a ≈ 7 s shot is unknown); continuous video will show it.
- **Controlled ≈ 0.7 s gap**: the boot renders `line48`+`bar6` and is cut off
  mid-`pie5`; the panel keeps that partial state, invisible while the backlight
  stays off, visible at the next release as the redraw takes over.
- The board always recovers on its own; no intervention beyond the line pulses
  was ever needed.

## 6. Camera verification (tailvision-02)

**Scene geometry.** Frames are `take_screenshot {"raw":true}` — full
2304×1296, ≈ 6.6–8.0 s per call, "0 frames skipped". `capture_debug` currently
finds **exactly one screen**: the M5Stack's display. Corners (Auto):
TL(775,240) TR(1228,235) BR(1223,503) BL(759,641); it fills ≈ 5 % of the
frame. Statistics box ("QUAD"): x[759,1228] y[235,641]. Note the 2026-12-13
resource-note claim that the M5's "dark UI does not separate from the black
bezel" is **stale for the current firmware state**: the detector finds this
screen and it is bright (chart UI, luma 172–180, sd ≈ 68).
`take_screenshot {"screen":1}` rejects the quad ("no screen-like quadrilateral
found" — 5 % fill is far below the 30–70 % working range), so use `raw:true`
and region statistics as below.

**Regions** (x0,y0,x1,y1) used for the measurements:

| name | box | what it is |
|---|---|---|
| QUAD | 759,235,1228,641 | the M5 screen (detector quad bbox) |
| BLOCK | 960,288,1760,608 | adjacent bright region, dims in lockstep with QUAD under DTR hold and is unaffected under RTS hold → M5-related (most plausibly screen glare/reflection on the bright desk); identity unresolved, not an independent screen |
| BL | 0,900,500,1290 | dark reference corner (bottom-left) |
| TL | 0,0,400,300 | dark reference corner (top-left) |

**Measurement method.** Region mean luma ÷ frame median. The ratio cancels
camera auto-exposure gain (which varies between shots, §6 caveats) while
preserving content changes.

**Results** (ratios to frame median; absolute luma in parentheses):

| shot | when | QUAD | BLOCK | BL | TL |
|---|---|---|---|---|---|
| CTL | before E chain | 1.137 (176.3) | 1.438 (222.9) | 0.617 (95.7) | 0.616 (95.4) |
| A | during E hold | 0.876 (102.5) | 1.008 (118.0) | 0.910 (106.5) | 0.890 (104.1) |
| B | during E hold | 0.876 (102.5) | 0.997 (116.6) | 0.915 (107.0) | 0.890 (104.2) |
| C | after E chain | 1.104 (180.0) | 1.382 (225.2) | 0.612 (99.8) | 0.608 (99.2) |
| F1 | during F hold | 0.690 (113.1) | 0.931 (152.7) | 0.676 (110.9) | 0.718 (117.8) |
| F2 | during F hold | 0.676 (113.5) | 0.928 (155.9) | 0.667 (112.0) | 0.707 (118.7) |
| F3 | after F chain | 1.043 (173.1) | 1.323 (219.6) | 0.534 (88.6) | 0.589 (97.8) |
| S1dur | during 3-pulse hold | 0.679 (112.8) | 0.934 (155.0) | 0.671 (111.3) | 0.714 (118.5) |
| S2aft | after 3-pulse chain | 1.045 (172.3) | 1.328 (219.1) | 0.533 (87.9) | 0.587 (96.8) |
| d1 | during earlier hold | 0.690 (113.2) | 0.932 (152.8) | 0.676 (110.8) | 0.715 (117.3) |
| a1 | after earlier hold | 1.041 (175.9) | 1.313 (222.0) | 0.554 (93.6) | 0.593 (100.3) |
| **R1** | **during 5 s RTS hold (control)** | **1.110 (178.7)** | **1.397 (224.9)** | **0.613 (98.8)** | **0.600 (96.6)** |
| **R2** | **after RTS (final)** | **1.127 (175.8)** | **1.426 (222.4)** | **0.620 (96.7)** | **0.605 (94.4)** |

Findings:

- **During DTR hold (6/6 shots, 4 independent experiments): the M5 screen goes
  dark.** QUAD falls from 172–180 to 102–113 absolute luma (ratio 1.04–1.14 →
  0.68–0.88) — down to the scene's dark floor. BLOCK dims in lockstep
  (219–225 → 118–153). The dark reference corners *rise* (BL/TL ratio
  0.53–0.62 → 0.67–0.91): the camera's AE opens up to compensate for the lost
  light source. The two-class separation is perfect and tight (no overlap
  between the 6 hold shots and the 7 non-hold shots).
- **RTS control (R1, captured inside the RTS-hold window; serial before/after:
  0 bytes — no reset): no change.** R1's ratios (1.110/1.397/0.613/0.600) are
  indistinguishable from baseline. The dimming is specific to the DTR/EN hold —
  not an adapter, lease or camera artifact.
- **Recovery** completes within ≈ 5–10 s after the final release (boot ≈ 1.4 s
  + AE settling); the stills cannot resolve the ≈ 1.4 s redraw transient
  itself.

**Caveats (stills, for anyone re-measuring):**

- Camera AE varies between shots: frame medians ranged 117–169 across the
  probe. The E-hold shots settled at median 117 while the F-hold shots settled
  at 164–168, yet absolute QUAD luma was similar (102.5 vs 113.1) — always
  normalise by the frame median (or compare within a burst), never raw luma
  across shots.
- Scene drift exists independently of the glitch: same-session non-hold pairs
  differ by ≈ 5 (CTL−C cell-diff mean 5.25), but shots minutes apart can differ
  by ≈ 40 in frame mean (C 142.7 vs F3 101.8) with nothing but time between.
- The capture moment inside a `take_screenshot` call is unknown (estimated
  +2–7 s of the ≈ 7 s call). A single still cannot reliably hit a ≈ 1.4 s
  window — use video for the transient; use stills + the ratio method for the
  hold state (which lasts seconds to tens of seconds).
- Per-cell diffs: a screen-sized darkening dilutes to ≈ 1/10 of its true delta
  in whole-row averages; use 32 px cell grids (mean over `axis=(1,3)` of a
  (rows,cell,cols,cell) luma array) and the ratio normalisation above.

## 7. Procedure for verify-02 — timing a glitch during a recording

1. **Confirm the scene.** `take_screenshot {"raw":true}`; the QUAD region
   (x[759,1228] y[235,641]) should read luma ≈ 170–185 (ratio ≈ 1.04–1.14).
   If the camera moved, re-run `capture_debug`, take the new quad corners and
   update the region. (`capture_debug` should find exactly this one screen.)
2. **Start the video recording** of the M5 screen (whole frame, or the QUAD
   region re-verified as above).
3. **Fire the trigger at a known recording offset T** (≥ 10 s into the
   recording, once it is stable):

   ```
   serial_pulse_line {"line": "dtr", "duration_ms": 5000}
   ```

   Expected video signature for one 5000 ms pulse:

   | recording time | screen |
   |---|---|
   | T → T+≈5.2 s | **dark** (backlight off at DTR assert; onset ≈ immediate) |
   | T+≈5.2 → T+≈5.5 s | still dark (boot: ROM + app load ≈ 141 ms) |
   | T+≈5.5 → T+≈6.7 s | **re-light + chart redraw** (`line48`, `bar6` fast; `pie5` over ≈ 0.8 s) |
   | T+≈7 s onward | normal chart screen; brightness/AE settles over the next seconds |

   For a longer disturbance chain 3–5 pulses (screen stays dark ≈ 16–26 s; the
   ≈ 0.2–0.4 s gaps cut each boot off before the charts — serial-verified — and
   may or may not flicker briefly; video will show the actual gap behaviour).
4. **Confirm the trigger fired.** `serial_read {}` — expect ≈ 1.6–1.7 KB per
   completed boot: `rst:0x1 (POWERON_RESET),boot:0x17 (SPI_FAST_FLASH_BOOT)`,
   `I (27)`/`I (141)`, the `embedded-charts` banner, `line48 ok=true`,
   `bar6 ok=true`, `pie5 ok=true`, `DONE`. Chained: N `rst` banners, one
   `DONE`. Parse only the JSON `"output"` field (helper echoes double-count).
5. **After the recording, confirm the normal screen** (contract): `serial_read`
   returns 0 bytes (stable, no crash loop) and a raw shot shows QUAD ratio back
   at ≈ 1.04–1.14 (R2-style).

## 8. Negative results — what does NOT cause a glitch

- **RTS pulses** (tested up to a 5 s hold): no reset (serial 0 bytes before and
  after), no screen change (camera control R1/R2, §6).
- **Serial breaks**: no effect (tested pre-probe).
- **Console connect/disconnect**: no reset.
- **Spontaneous events**: none — the board was stable between experiments
  (serial quiet, 0 bytes over minutes; three reads 20 s apart pre-probe: 0
  bytes).
- **Serial commands**: the firmware accepts none — silent to CR/LF, `help`,
  `?` (tested pre-probe).
- **≈ 0.2–0.4 s DTR gaps** between chained pulses: the boot reaches `Loaded
  app` but is cut off before the banner/charts — no visible redraw.

## 9. Final state (contract)

- Last intervention: the RTS control pulse, ended 18:20:22 (no board effect).
- **Final `take_screenshot` (R2, raw 2304×1296, 18:20:25.9–33.2): QUAD ratio
  1.127 (luma 175.8), BLOCK 1.426, BL/TL 0.620/0.605 — the normal bright chart
  screen** (identical to the pre-experiment baseline CTL within drift).
- Serial after: **0 bytes** at 18:20:35 and **0 bytes again at 18:21:30**
  (stable, no crash loop, no pending output).
- The M5Stack is left running its original firmware and normal display. Nothing
  was installed on tailvision-02 (observation only).

## 10. Reproduction log

All frames/logs live in the probe machine's `$TMPDIR/m5probe` (scratch, not
committed); every number cited here was computed from them.

| experiment | window (local) | actions | serial result | camera result |
|---|---|---|---|---|
| pre-probe trials | 18:07–18:11 | single pulses (20–1000 ms); 16 s hold attempts (holdA/holdC, during1/after1) | one boot per pulse; board stable | stills missed the windows (pre-ratio method); d1/a1 ratios later re-extracted: 0.690 / 1.041 |
| chain test | 18:09:33–57 | 3×5000 ms pulses, serial only | `rst`×3, `DONE`×1 — level-hold proven | — |
| S1/S2 | 18:10:27–54 | 3-pulse chain (≈16 s hold) + 2 raw shots | `rst`×3, `DONE`×1 | S1dur QUAD 0.679, S2aft 1.045 |
| E | 18:13:11–18:13:54 | control shot + 5-pulse chain (≈26 s hold) + 2 during-shots + recovery shot | `rst`×5, `boot`×5, `DONE`×1; cell-diff A−C mean 34.07, max 159.6, 378 cells >80; CTL−C drift 5.25 | CTL 1.137, A/B 0.876, C 1.104 |
| F | 18:16:38–18:17:16 | 1 pulse + controlled 0.5 s gap + 4 pulses + 3 shots | `rst`×5, `DONE`×1, banners×2, `line48`×2, `bar6`×2, `pie5`×1 — gap boot cut off mid-render proven | F1/F2 0.690/0.676, F3 1.043 |
| R (control) | 18:20:16–33 | 5 s **RTS** hold + 2 shots | 0 bytes before and after — RTS inert | R1 1.110, R2 1.127 — no effect |
| final | 18:21:30 | stability read | 0 bytes | (R2 = final screen shot) |

## 11. Safety and hygiene notes

- **Reset-only technique**: no flashing, no esptool, no erase; the running
  firmware is untouched and the board self-recovers every time. Holding EN low
  for tens of seconds caused no ill effect (the ESP32 simply sits in reset;
  flash is never written).
- **Download mode never observed**: every reset logged `rst:0x1
  (POWERON_RESET)` / `boot:0x17 (SPI_FAST_FLASH_BOOT)`. A plain DTR pulse does
  not assert IO0. (If download mode were ever needed — it is not for this item
  — the resource note's DTR/RTS TCP sequence applies; esptool's own reset does
  not work over `rfc2217://`.)
- **FRDM-MCXA153 stays out of scope**: it shares the camera frame but nothing
  in this procedure touches it (and the RTS control shows the camera-side
  machinery alone changes nothing).
- **tailvision-02**: observation only, nothing installed; ssh only in the form
  `ssh root@tailvision-02 -- <command>`. Carried note from earlier plan items:
  the unit has a stray duplicate S96 loop race after boot — kill it post-boot
  if the unit is ever rebooted; no reboot was needed for this item.