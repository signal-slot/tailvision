# AM62P rig check: main-tip detection on the tailvision-am62p fixtures

Host-only check of the first handoff in `docs/pi-board-check.md` (and the
minor second one) against **main at `ea0bd76a686e6cb8c75d851700a11cb4f1f5bd30`**.
The check was first run against `d9e3bcd`. `src/screen*`, `src/pipeline.rs` and
`src/lens.rs` did not change between that commit and `ea0bd76`. The same harness re-run on
`ea0bd76` gave identical corners, fills, errors and failure messages. Only the
timings moved, by run-to-run noise (the table below is from the first run).
The inputs are the raw frames `tests/fixtures/am62p_01.jpg` .. `am62p_05.jpg`
(4608x2592, from tailvision-am62p on 2026-12-14), the ground truth
`tests/fixtures/am62p_rig.json`, and the capture log of the unit's Oct 18
binary in `tests/fixtures/am62p_rig.md`. Nothing ran on the unit. The
detector ran on the host, through an uncommitted scratch harness (source
below) that makes the same calls `src/pipeline.rs` makes.

## Summary

| # | Symptom (old binary) | On main | Numbers on main (5 of 5 frames) |
|---|---|---|---|
| 1 | Unstable/mismatched screen numbering: `screen=2` gave "2 of 2" sometimes and "1 screen(s) in view" at other times; capture_debug drew one screen | **changed: worse, a new fault** | `detect_all` returns **0 screens** on every frame. `screen=1` and `screen=2` both fail, and capture_debug draws no yellow outline. The real LCD outline is found (visible corners 5-12 px from truth) but **rejected by plausibility rule R3**: flatness 3.44-3.87 > `FLAT_MAX` 2.9. The truth quad itself scores 3.44-3.87. The numbering is stable only in that it is always empty |
| 2 | "screen 2" is the bright Pixelate card, not the LCD | **not reproduced** | No outline near the card on any frame, before or after the plausibility filter. The only candidate is the LCD. The old binary did not show it in the Dec 14 session either |
| 3 | Default pick (no screen/region) is a false quad covering 51 % of the frame | **reproduced (changed size)** | `detect` gives a desk-and-cables quad of **82.1 %** (frames 01, 02), **81.8 %** (03, 04) and **62.9 %** (05), with corner errors of 817-1605 px against the LCD. The old binary gave 82 % and 84 % (#4, #13) and about 64 % (`/debug.jpg`) on the same rig, and 51 % in Oct |
| 4 | Out-of-frame corner BR=(3764,2836) | **changed: the corner still comes out, but the call now fails** | `detect_in` on `region=[1300,950,4050,2592]` still puts BR below the frame, at camera y = 2720-2793. On frames 01-03 that extrapolation is correct (BR 9.4-20.1 px from truth, whose uncertainty is 20 px). `fit_to_frame` then **rejects** it (tolerance 2 % = 51.8 px), so the documented workaround **errors on all 5 frames**. The old binary returned a 24 % LCD crop. Also new: on frames 04 and 05 the region outline is wrong at TR and BR (283 and 274-276 px). `rectify` never samples black (`Border::Replicate`) |

Four faults are confirmed on main (F1-F4 below). Each has a failing-test
sketch that was run against main, and the failure output is quoted.

## Setup (mirrors the Pi)

* Lens: `lens::IMX708_WIDE.at(4608, 2592, None)`. This is the profile `for_model("imx708_wide")`
  gives, with the default lambda -0.0365 and no crop (the full-sensor 4608x2592 mode
  has crop (0,0)/4608x2592, and `Profile::at` treats that the same as `None`;
  see `am62p_rig.md` "Lens"). It is what `frame_lens` in
  `src/pipeline.rs` builds when `shot.crop` is the full sensor. Whether the unit's
  `config.json` holds a measured `lens_lambda` is not known. If it does, the unit
  differs from this run.
* Request: `ScreenRequest` as `main.rs::screen_request` builds it with no
  optional arguments: `min_area_ratio` 0.05, margin 0, no rotation or flip,
  `lens: Some(IMX708_WIDE)`, `reuse_detection` false. A fresh `CornerCache` is used per call.
* Calls, exactly as `take_screen` / `take_debug` make them (the frame source
  is replaced by the fixture bytes and `screen::decode_jpeg`):
  * (i) default pick: `resolve_corners(screen=None, region=None)`, which is
    `screen::detect` followed by `fit_to_frame`. take_debug draws the same
    green quad: its `resolve_corners` is given `Some(&all)`, which is not used
    when no screen number is given.
  * (ii) `screen=1` / `screen=2`: `resolve_corners(screen=Some(n))` with
    `all = None` (take_screen calls `detect_all` itself and `bail!`s on an
    empty list), and with `all = Some(&detect_all(..).unwrap_or_default())`
    (take_debug's list, which is the numbering capture_debug draws).
  * (iii) region: `resolve_corners(region=[1300,950,4050,2592])`, which is
    `screen::detect_in` followed by `fit_to_frame`. Also `detect_in` alone,
    to see the outline before the frame check.
  * (iv) capture_debug's yellow screens: `screen::detect_all(frame, 0.05, lens)`.
  * `screen::rectify` on every quad that came back, and on the truth quad
    (BR off frame). The bottom-right 16x16 output pixels are inspected.
* Truth: `am62p_rig.json` raw corners mapped with `lens.undistort` and
  `Quad::ordered`, as `rig_tests::load_truth` does. Corner errors use
  `rig_tests::corner_errors` (per truth corner, in the cyclic order with the
  smallest maximum), and "match" uses `rig_tests::plausible` (centroid within one truth side,
  area within 4x either way). The harness copies both, because they are
  `pub(super)`/private in `src/screen/rig_tests.rs` and the harness lives in
  `src/pipeline/`.
* Card: the eye-picked Pixelate card quad from `am62p_rig.md` (raw, about
  ±15 px, frame 01), mapped the same way. It is used only to ask "is anything
  the card?".

Truth in corrected px (TL / TR / BR / BL; BR is off frame):

| frame | TL | TR | BR | BL |
|---|---|---|---|---|
| 01 | 1714,1120 | 3743,1118 | 3755,2724 | 1580,2093 |
| 02 | 1714,1121 | 3742,1119 | 3753,2724 | 1580,2093 |
| 03 | 1714,1121 | 3741,1120 | 3752,2727 | 1582,2089 |
| 04 | 1714,1121 | 3742,1120 | 3752,2723 | 1581,2092 |
| 05 | 1715,1121 | 3739,1120 | 3750,2717 | 1581,2093 |

## Per-frame results on main

All corners are in corrected-frame pixels (what `describe` prints), except
where marked "cam" (camera/raw pixels, which is what `fit_to_frame` checks
and prints). Fill is `area / (4608·2592)`, as in `describe`.

### detect_all (capture_debug's yellow screens, the screen=N list)

| frame | screens returned | outline considered (before plausibility, int px) | its errors vs truth TL/TR/BR/BL px | plausibility verdict | truth quad's own verdict |
|---|---|---|---|---|---|
| 01 | **0** | (1710,1115) (3746,1112) (3748,2694) (1576,2081), 22.6 % | 6.6 / 6.8 / 30.7 / 12.2 | fail, flatness **3.44** | fail, flatness 3.45 |
| 02 | **0** | (1710,1116) (3738,1111) (3749,2704) (1574,2085), 22.7 % | 6.2 / 9.1 / 19.9 / 9.8 | fail, flatness **3.84** | fail, flatness 3.76 |
| 03 | **0** | (1710,1117) (3738,1111) (3750,2688) (1576,2084), 22.5 % | 5.2 / 9.3 / 39.2 / 7.2 | fail, flatness **3.47** | fail, flatness 3.44 |
| 04 | **0** | (1709,1117) (3737,1111) (3751,2696) (1581,2082), 22.6 % | 5.9 / 10.0 / 26.7 / 10.3 | fail, flatness **3.82** | fail, flatness 3.87 |
| 05 | **0** | (1707,1118) (3741,1111) (3743,2693) (1583,2088), 22.6 % | 8.7 / 9.2 / 24.9 / 5.0 | fail, flatness **3.87** | fail, flatness 3.70 |

The outline and verdict come from `detect_all`'s own `#[cfg(test)]` print
(`screen [...] Verdict {...}`). Per frame, the big pass yields exactly this one
outline, the LCD, and the small-panel pass yields nothing. Since
`area_ratio` 0.23 is ≥ `SMALL_AREA` 0.04, only R3 applies, and it fails. The truth
quad fails R3 just as much, so this is not a bad outline: the LCD's picture
(animated shader cards, glare blob, reflections) is less flat than R3
allows. `plausibility.rs` documents R3's separation as "scenes ≤ 2.14 |
tv02 big false ≥ 3.76 | 2.9". The AM62P LCD (3.44-3.87) overlaps the tv02 false
range, so no single flatness threshold separates both sets.

No outline anywhere near the Pixelate card was produced on any frame (the
match against the card quad is false for every quad seen).

### screen=1 / screen=2

| frame | screen=1 (take_screen path) | screen=2 (take_screen path) | screen=1 (take_debug list) |
|---|---|---|---|
| 01-05 | ERR `no screen-like quadrilateral found; add light, put something bright on the screens, or pass manual_corners` | same ERR | ERR `screen 1 not found: 0 screen(s) in view, numbered 1..0 from the left (see capture_debug)` |

Numbering stability: all five frames give the same answer (0 screens), and
the take_screen and take_debug lists agree, since both come from the same
deterministic `detect_all` call. The animation does not flip the count on
main for these five frames, because the LCD is rejected in every state seen.
The two paths do word the same failure differently (`detect_all`'s `bail!`
against `pick`'s "0 screen(s)"), and the take_screen message
("add light, put something bright on the screens") points the user the wrong
way on a lit, bright LCD.

### Default pick (no screen, no region)

| frame | `detect` → `fit_to_frame` | fill | errors vs LCD TL/TR/BR/BL px | corners in frame? | rectify output |
|---|---|---|---|---|---|
| 01 | TL=(470,106) TR=(4598,221) BR=(4560,2582) BL=(403,2477) | **82.1 %** | 1605 / 1240 / 818 / 1238 | yes | 4158x2372, junk |
| 02 | same | **82.1 %** | 1605 / 1241 / 819 / 1238 | yes | 4158x2372 |
| 03 | TL=(470,115) TR=(4598,230) BR=(4560,2582) BL=(403,2477) | **81.8 %** | 1599 / 1235 / 821 / 1241 | yes | 4158x2363 |
| 04 | same | **81.8 %** | 1599 / 1235 / 820 / 1239 | yes | 4158x2363 |
| 05 | TL=(719,43) TR=(3743,62) BR=(3741,2543) BL=(713,2529) | **62.9 %** | 1468 / 1058 / 174 / 972 | yes | 3028x2487 |

take_debug's green quad is the same quad, for the same reason. The default pick is not one
of the numbered screens: there are none. `detect` (`find_screen_quad`)
applies no plausibility rule, unlike `detect_all`, so the false quad
passes. It changes with the animation (frame 05 differs).
Note for scorers: `rig_tests::plausible` **accepts** this 82 % quad as a
match for the LCD (area ratio 3.6 < 4, centroid within one side). A test
must assert corner error or fill, not just `match_screens`.

### Region `[1300,950,4050,2592]`

| frame | `detect_in` outline | fill | errors vs truth TL/TR/BR/BL px | out of frame (cam) | `resolve_corners` (take_screenshot region=…) |
|---|---|---|---|---|---|
| 01 | TL=(1711,1121) TR=(3746,1116) BR=(3756,2704) BL=(1576,2094) | 22.8 % | 2.6 / 4.2 / 20.1 / 3.8 | BR (3772,2720) | **ERR** `detected screen corner BR = (3772,2720) lies outside the 4608x2592 frame; …` |
| 02 | TL=(1712,1121) TR=(3744,1116) BR=(3754,2714) BL=(1578,2087) | 22.7 % | 2.6 / 3.2 / 9.4 / 6.0 | BR (3770,2730) | **ERR** BR = (3770,2730) |
| 03 | TL=(1712,1122) TR=(3744,1117) BR=(3752,2713) BL=(1579,2087) | 22.7 % | 2.8 / 4.0 / 14.3 / 3.1 | BR (3769,2729) | **ERR** BR = (3769,2729) |
| 04 | TL=(1711,1122) TR=(**4025**,1116) BR=(**4017,2791**) BL=(1579,2086) | 26.5 % | 3.2 / **283.3** / **273.7** / 6.2 | BR (4019,2793) | **ERR** BR = (4019,2793) |
| 05 | TL=(1713,1123) TR=(**4021**,1117) BR=(**4016,2790**) BL=(1581,2085) | 26.4 % | 2.9 / **282.1** / **276.1** / 8.1 | BR (4018,2792) | **ERR** BR = (4018,2792) |

* On frames 01-03 the region outline is the LCD. TL/TR/BL are within 2.6-6.0 px
  (truth uncertainty 2.5-4 px), and the extrapolated BR is within 9-20 px of the
  extrapolated truth (uncertainty 20 px). So the out-of-frame BR is itself
  **correct**: the LCD's corner really is about 146 px below the frame.
* On frames 04 and 05 the right side jumps about 280 px right, to x ≈ 4020
  (outside the LCD, past its right bezel). That is a wrong outline.
* `fit_to_frame` (`src/pipeline.rs`) rejects any corner more than
  `OUT_OF_FRAME_TOLERANCE` = 2 % (y > 2643.8) outside the camera frame. BR
  lies 128-201 px below, so the region call returns an error on every frame.
  The pipeline unit test `out_of_frame_corner_is_rejected_and_not_cached`
  encodes this rejection for the AM62P BR=(3764,2836) on purpose. `detect_in`'s
  doc comment says instead that a cut-off screen "comes back as its visible
  part … Nothing is extrapolated beyond what the camera sees". On this rig
  it does extrapolate, and the two contradict each other.
* `rectify` on a quad past the frame: `Border::Replicate`, i.e. the nearest edge
  pixel, **no black**. For `rectify(truth)` (BR off frame) the bottom-right 16x16
  output block has a mean of 18.4-19.5 with 0/256 black pixels. For the raw
  `detect_in` quads it is 15.9-18.8, also 0/256 black. So the black wedge the unit's
  old binary returned (`am62p_region.md`) does not occur in main's `rectify`.
  Through `take_screenshot region=…` it cannot be reached anyway, because the call
  errors first.

### Host timings (release build)

AMD Ryzen 9 9955HX (8 threads visible), `cargo test --release`, one test thread,
including the harness's `#[cfg(test)]` prints. Time per call, in ms:

| frame | decode | detect_all | default (detect+check) | screen=1 / =2 (detect_all+pick) | region (detect_in+check) | rectify default quad |
|---|---|---|---|---|---|---|
| 01 | 51 | 104 | 190 | 174 / 97 | 208 | 77 |
| 02 | 44 | 95 | 164 | 106 / 104 | 168 | 86 |
| 03 | 55 | 114 | 149 | 107 / 107 | 213 | 87 |
| 04 | 56 | 124 | 209 | 99 / 100 | 202 | 90 |
| 05 | 52 | 119 | 273 | 113 / 161 | 162 | 59 |

The whole harness test took 8.1 s for the five frames. For comparison, the old binary on the Zero W took
16-17 s for screen=2, 48 s for the default pick and 30 s for the region call (wall time, `am62p_rig.md`).

## Verdicts against the old-binary capture log

1. **Screen numbering: changed.** The old binary saw 1 screen (the LCD, 24 %)
   5/5 times in Dec. In Oct it sometimes saw 2, with the card as "2 of 2". Main sees **0** on 5/5
   frames, so `screen=1`, the only way the old binary gave the whole LCD by number,
   now fails too, and capture_debug draws nothing yellow. Fault **F1**
   (R3 flatness rejects the LCD). The flip itself (1 ↔ 2) is not reproduced, but
   five frames cannot rule it out once F1 is fixed: whether the card then
   appears depends on the animation.
2. **Card instead of LCD: not reproduced.** No card outline on main in any frame.
   Neither binary showed it in the Dec 14 session. No sketch.
3. **False default quad: reproduced.** 82.1 / 82.1 / 81.8 / 81.8 / 62.9 %, against the
   old binary's 82 % and 84 % on the same rig (51 % in Oct). Fault **F2**: `detect`
   has no plausibility check and returns a quad over the desk.
4. **Out-of-frame BR: changed.** BR is still extrapolated below the frame
   (cam y 2720-2730 on 01-03, against 2836 in Oct and 2737-2748 corrected from the
   old binary in Dec). It is correct to within the truth's 20 px. But main's `fit_to_frame`
   now rejects it, so `region=[1300,950,4050,2592]`, the workaround
   `docs/pi-board-check.md` gives, **fails on every frame**: fault **F3**.
   Separately, frames 04 and 05 give a wrong region outline (TR and BR about 280 px
   off): fault **F4**. `rectify` clamps to edge pixels and never samples black.

About coordinates: main's replies (`describe`) print corrected-frame corners.
The old binary's screen=1/region replies (TL (1681,1108) …) are 4-11 px from
the raw truth and 13-55 px from the corrected truth (see the am62p-truth notes), so
it is not certain they are corrected pixels. Main's `fit_to_frame` error message
prints camera pixels, which is why its BR (3772,2720) differs from the
corrected (3756,2704) of the same quad.

## Failing-test sketches (for plan #472, owner of `src/screen*`, `src/pipeline.rs`, `src/lens.rs`)

These were run against `d9e3bcd` and again against `ea0bd76` as `#[ignore]` tests in the scratch
files below, and the failure output is quoted. To commit them, the owner
would: add `load_truth_from(name)` to `rig_tests.rs` (today `load_truth`
reads `tv02_rig.json` by a fixed name), and keep the per-corner
`uncertainty_px` (today it folds to the maximum, 20 px here, which would
hide errors at the visible corners). The sketches below hard-code
`AM62P_VISIBLE_PX = 8` (TL/TR/BL; truth 2.5-4 px plus slack for the soft
left edge) and `AM62P_BR_PX = 30` (extrapolated BR; truth 20 px) until that exists.

| id | test (module) | asserts | current failure on main |
|---|---|---|---|
| F1 | `am62p_detect_all_finds_the_lcd` (`screen::rig_tests` style) | `detect_all(frame, 0.05, lens)` returns exactly 1 screen, matched to the LCD, visible corners ≤ 8 px, BR ≤ 30 px | `am62p_01.jpg: 0 screen(s) found` (`assert_eq!` left 0, right 1; full text below) |
| F2 | `am62p_default_pick_is_the_lcd` (`screen`) | `detect(frame, 0.05, lens)` fills < 35 % and has a corner error ≤ 30 px against the LCD | `am62p_01.jpg: default pick fills 82.1% , corner error 1605 px` |
| F3 | `am62p_region_request_returns_the_lcd` (`pipeline` tests) | `resolve_corners` with `region=[1300,950,4050,2592]` is `Ok` with fill < 30 % | `am62p_01.jpg: detected screen corner BR = (3772,2720) lies outside the 4608x2592 frame; the screen is cut off by the frame edge. Use a larger region, aim the camera so the whole screen is in view, or pass manual_corners` |
| F4 | `am62p_region_visible_corners` (`screen`) | `detect_in(frame, [1300,950,4050,2592], lens)` gives TL, TR and BL ≤ 8 px on every frame | `am62p_04.jpg: TL/TR/BR/BL errors 3.2/283.3/273.7/6.2 px` (01-03 pass) |

Pointers for the fix, not decided here:
* F1 is `plausibility::plausible` R3 (`FLAT_MAX` 2.9, `flatness` on a 64² grid).
  The real LCD scores 3.44-3.87 and the tv02 big false quads score ≥ 3.76, so the
  rule needs another feature, not a new threshold. F1's assertion of exactly one
  screen will also catch the card if a fix lets it through (symptom 2).
* F2 is `screen::detect` → `find_screen_quad`, with no plausibility check.
  The quad is 63-82 % of the frame, with every corner inside it.
* F3 conflicts with `pipeline::tests::out_of_frame_corner_is_rejected_and_not_cached`,
  which wants exactly this AM62P case rejected. Either `detect_in` returns the visible
  part as its doc says (corners on the frame edge, which `fit_to_frame` then
  accepts), or the policy changes. F3 asserts only that the documented workaround gives
  the LCD, so it holds either way.
* F4 is `detect_in`'s outline choice and refinement (`multi::all_outlines`, `refine::refine`).
  On 04 and 05 the right side lands about 280 px outside the LCD.

Failure output on main (first failing frame; each test stops there):

```text
---- screen::am62p_sketch::am62p_detect_all_finds_the_lcd ----
assertion `left == right` failed: am62p_01.jpg: 0 screen(s) found
  left: 0
 right: 1
---- screen::am62p_sketch::am62p_default_pick_is_the_lcd ----
am62p_01.jpg: default pick fills 82.1% , corner error 1605 px
---- pipeline::am62p_scratch::am62p_region_request_returns_the_lcd ----
am62p_01.jpg: detected screen corner BR = (3772,2720) lies outside the 4608x2592 frame; the screen is cut off by the frame edge. Use a larger region, aim the camera so the whole screen is in view, or pass manual_corners
---- screen::am62p_sketch::am62p_region_visible_corners ----
am62p_04.jpg: TL/TR/BR/BL errors 3.2/283.3/273.7/6.2 px
```

F1, F2 and F4 as they were run (`src/screen/am62p_sketch.rs`, reusing
`rig_tests`' `pub(super)` helpers; `load_am62p` stands in for the proposed
`load_truth_from`). The file also holds `am62p_diag_truth_plausibility`,
which printed the truth quads' own verdicts in the detect_all table above:

```rust
//! THROWAWAY (never committed): the failing-test sketches of
//! docs/am62p-rig-check.md, run once against main to record their output.
use super::rig_tests::{TruthFrame, TruthPanel, corner_error, match_screens};
use super::*;
use crate::lens::IMX708_WIDE;

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/");
const AM62P_REGION: [f32; 4] = [1300.0, 950.0, 4050.0, 2592.0];
/// Visible corners (TL, TR, BL) of the AM62P LCD; BR is off frame (20 px truth).
const AM62P_VISIBLE_PX: f32 = 8.0;
const AM62P_BR_PX: f32 = 30.0;

/// Stand-in for a `load_truth_from(name)` in rig_tests (load_truth reads
/// tv02_rig.json by a fixed name today). Keeps the per-corner uncertainty.
fn load_am62p() -> Vec<(TruthFrame, [f32; 4])> {
    let text = std::fs::read_to_string(format!("{DIR}am62p_rig.json")).unwrap();
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    let pt = |v: &serde_json::Value| (v[0].as_f64().unwrap() as f32, v[1].as_f64().unwrap() as f32);
    json["frames"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            let lens = IMX708_WIDE.at(4608, 2592, None);
            let p = &f["panels"][0];
            let raw: Vec<Pt> = p["raw"].as_array().unwrap().iter().map(pt).collect();
            let raw: [Pt; 4] = raw.try_into().unwrap();
            let unc: Vec<f32> = p["uncertainty_px"]
                .as_array()
                .unwrap()
                .iter()
                .map(|u| u.as_f64().unwrap() as f32)
                .collect();
            let tf = TruthFrame {
                file: f["file"].as_str().unwrap().to_string(),
                size: (4608, 2592),
                panels: vec![TruthPanel {
                    name: "lcd".into(),
                    raw,
                    corrected: Quad::ordered(raw.map(|q| lens.undistort(q))),
                    uncertainty_px: 20.0,
                }],
                lens,
            };
            (tf, [unc[0], unc[1], unc[2], unc[3]])
        })
        .collect()
}

fn open(t: &TruthFrame) -> RgbImage {
    image::open(format!("{DIR}{}", t.file)).unwrap().to_rgb8()
}

/// Per truth corner (TL, TR, BR, BL), cyclic order with the smallest max.
fn errors4(det: &Quad, truth: &Quad) -> [f32; 4] {
    let d = |a: Pt, b: Pt| ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt();
    (0..4)
        .map(|s| [0, 1, 2, 3].map(|i| d(det.0[(i + s) % 4], truth.0[i])))
        .min_by(|a, b| {
            let m = |e: &[f32; 4]| e.iter().copied().fold(0.0, f32::max);
            m(a).total_cmp(&m(b))
        })
        .unwrap()
}

#[test]
#[ignore]
fn am62p_diag_truth_plausibility() {
    for (t, _) in load_am62p() {
        let frame = open(&t);
        let v = plausibility::plausible(&frame, Some(&t.lens), &t.panels[0].corrected);
        eprintln!("DIAG {} truth quad: {:?}", t.file, v);
    }
}

/// Sketch 1: detect_all (capture_debug, take_screenshot screen=N) outlines the
/// AM62P LCD, and only it, on every frame: screen=1 is the LCD.
#[test]
#[ignore]
fn am62p_detect_all_finds_the_lcd() {
    for (t, _) in load_am62p() {
        let frame = open(&t);
        let found = detect_all(&frame, 0.05, Some(&t.lens)).unwrap_or_default();
        assert_eq!(found.len(), 1, "{}: {} screen(s) found", t.file, found.len());
        let (m, _) = match_screens(&found, &t.panels);
        let e = errors4(&found[m[0].unwrap()], &t.panels[0].corrected);
        assert!(
            e[0].max(e[1]).max(e[3]) <= AM62P_VISIBLE_PX && e[2] <= AM62P_BR_PX,
            "{}: corner errors {e:?}",
            t.file
        );
    }
}

/// Sketch 2: with no screen and no region, take_screenshot's pick
/// (`detect`) is the LCD, not a quad over most of the frame.
#[test]
#[ignore]
fn am62p_default_pick_is_the_lcd() {
    for (t, _) in load_am62p() {
        let frame = open(&t);
        let q = detect(&frame, 0.05, Some(&t.lens)).unwrap();
        let fill = q.area() / (4608.0 * 2592.0);
        let err = corner_error(&q, &t.panels[0].corrected);
        assert!(
            fill < 0.35 && err <= AM62P_BR_PX,
            "{}: default pick fills {:.1}% , corner error {err:.0} px",
            t.file,
            fill * 100.0
        );
    }
}

/// Sketch 3: detect_in with the documented workaround box gives the LCD's
/// visible corners on every frame.
#[test]
#[ignore]
fn am62p_region_visible_corners() {
    for (t, _) in load_am62p() {
        let frame = open(&t);
        let q = detect_in(&frame, AM62P_REGION, Some(&t.lens)).unwrap();
        let e = errors4(&q, &t.panels[0].corrected);
        assert!(
            e[0].max(e[1]).max(e[3]) <= AM62P_VISIBLE_PX,
            "{}: TL/TR/BR/BL errors {:.1}/{:.1}/{:.1}/{:.1} px",
            t.file,
            e[0],
            e[1],
            e[2],
            e[3]
        );
    }
}
```

F3 is at the end of the pipeline harness below (it needs the private
`resolve_corners`, so it belongs in `src/pipeline.rs`'s tests):

```rust
/// Sketch 4: take_screenshot region=[1300,950,4050,2592] (the workaround
/// docs/pi-board-check.md gives) returns the LCD instead of an error.
#[test]
#[ignore]
fn am62p_region_request_returns_the_lcd() {
    let lens = IMX708_WIDE.at(4608, 2592, None);
    for n in 1..=5 {
        let file = format!("am62p_0{n}.jpg");
        let frame = screen::decode_jpeg(&std::fs::read(format!("{DIR}{file}")).unwrap()).unwrap();
        let r = resolve_corners(&frame, &req(None, Some(REGION)), Some(&lens), &CornerCache::default(), None);
        let (q, _, _) = r.unwrap_or_else(|e| panic!("{file}: {e:#}"));
        assert!(fill(&q) < 30.0, "{file}: {}", fmt(&q));
    }
}
```

## Harness (uncommitted; exact source as run)

Two scratch files plus two `mod` lines. None of it is in the commit:
the files were deleted and the `mod` lines reverted (`git checkout
src/pipeline.rs src/screen.rs`) after the runs.

```diff
diff --git a/src/pipeline.rs b/src/pipeline.rs
index 278239c..2eeff5a 100644
--- a/src/pipeline.rs
+++ b/src/pipeline.rs
@@ -342,6 +342,9 @@ pub fn describe(s: &ScreenShot) -> String {
         .collect::<String>()
 }
 
+#[cfg(test)]
+mod am62p_scratch;
+
 #[cfg(test)]
 mod tests {
     use super::*;
diff --git a/src/screen.rs b/src/screen.rs
index b8c9494..fde3328 100644
--- a/src/screen.rs
+++ b/src/screen.rs
@@ -28,6 +28,8 @@ mod refine;
 #[cfg(test)]
 mod region_edge_tests;
 #[cfg(test)]
+mod am62p_sketch;
+#[cfg(test)]
 mod rig_tests;
 #[cfg(test)]
 mod timing_tests;
```

`src/pipeline/am62p_scratch.rs`:

```rust
//! THROWAWAY harness (never committed): main-tip detection on the AM62P
//! fixtures, through the same calls take_screen / take_debug make.
//! Run: cargo test --release am62p_scratch -- --include-ignored --nocapture --test-threads=1
use super::*;
use crate::lens::IMX708_WIDE;
use std::time::Instant;

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/");
const REGION: [f32; 4] = [1300.0, 950.0, 4050.0, 2592.0];
/// Pixelate card, raw px, eye-picked on am62p_01 (am62p_rig.md, +-15 px).
const CARD_RAW: [(f32, f32); 4] = [(2860., 1375.), (3688., 1410.), (3688., 1855.), (2850., 1765.)];

fn d(a: (f32, f32), b: (f32, f32)) -> f32 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}
/// rig_tests::corner_errors: per truth corner, best cyclic order.
fn errs(det: &Quad, t: &Quad) -> [f32; 4] {
    (0..4)
        .map(|s| [0, 1, 2, 3].map(|i| d(det.0[(i + s) % 4], t.0[i])))
        .min_by(|a, b| {
            let m = |e: &[f32; 4]| e.iter().copied().fold(0.0, f32::max);
            m(a).total_cmp(&m(b))
        })
        .unwrap()
}
fn cen(q: &Quad) -> (f32, f32) {
    let s = q.0.iter().fold((0.0, 0.0), |a, p| (a.0 + p.0, a.1 + p.1));
    (s.0 / 4.0, s.1 / 4.0)
}
/// rig_tests::plausible (match rule).
fn plausible(det: &Quad, t: &Quad) -> bool {
    let side = t.area().sqrt();
    let r = det.area() / t.area();
    d(cen(det), cen(t)) < side && (0.25..=4.0).contains(&r)
}
fn fmt(q: &Quad) -> String {
    let c = q.0;
    format!(
        "TL=({:.0},{:.0}) TR=({:.0},{:.0}) BR=({:.0},{:.0}) BL=({:.0},{:.0})",
        c[0].0, c[0].1, c[1].0, c[1].1, c[2].0, c[2].1, c[3].0, c[3].1
    )
}
fn fill(q: &Quad) -> f32 {
    100.0 * q.area() / (4608.0 * 2592.0)
}
fn cam(q: &Quad, l: &Lens) -> String {
    let c = q.0.map(|p| l.distort(p));
    let out = c
        .iter()
        .zip(["TL", "TR", "BR", "BL"])
        .filter(|(p, _)| p.0 < 0.0 || p.1 < 0.0 || p.0 > 4608.0 || p.1 > 2592.0)
        .map(|(p, n)| format!("{n} cam ({:.0},{:.0}) OUT", p.0, p.1))
        .collect::<Vec<_>>();
    if out.is_empty() { "all corners in frame (camera px)".into() } else { out.join(", ") }
}
fn describe_vs(q: &Quad, truth: &Quad, card: &Quad, l: &Lens) -> String {
    let e = errs(q, truth);
    format!(
        "{} fill {:.1}% | vs LCD truth: match={} err TL/TR/BR/BL {:.1}/{:.1}/{:.1}/{:.1} | vs card: match={} max {:.0} | {}",
        fmt(q),
        fill(q),
        plausible(q, truth),
        e[0], e[1], e[2], e[3],
        plausible(q, card),
        errs(q, card).iter().copied().fold(0.0, f32::max),
        cam(q, l)
    )
}
fn req(screen: Option<usize>, region: Option<[f32; 4]>) -> ScreenRequest {
    ScreenRequest {
        options: Options { min_area_ratio: 0.05, ..Default::default() },
        jpeg_quality: 85,
        lens: Some(IMX708_WIDE),
        screen,
        region,
        ..Default::default()
    }
}
/// Mean of the bottom-right 16x16 output pixels, and whether all are black.
fn br_pixels(img: &image::RgbImage) -> String {
    let (w, h) = img.dimensions();
    let (mut s, mut black, mut n) = (0u64, 0u32, 0u32);
    for y in h.saturating_sub(16)..h {
        for x in w.saturating_sub(16)..w {
            let p = img.get_pixel(x, y).0;
            s += p.iter().map(|v| *v as u64).sum::<u64>();
            if p.iter().all(|v| *v < 8) {
                black += 1;
            }
            n += 1;
        }
    }
    format!("{}x{} out, BR 16x16 mean {:.1}, black px {black}/{n}", w, h, s as f32 / (3 * n) as f32)
}

#[test]
#[ignore]
fn am62p_scratch() {
    let text = std::fs::read_to_string(format!("{DIR}am62p_rig.json")).unwrap();
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    let lens = IMX708_WIDE.at(4608, 2592, None);
    let card = Quad::ordered(CARD_RAW.map(|p| lens.undistort(p)));
    for f in json["frames"].as_array().unwrap() {
        let file = f["file"].as_str().unwrap();
        let raw: Vec<(f32, f32)> = f["panels"][0]["raw"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| (v[0].as_f64().unwrap() as f32, v[1].as_f64().unwrap() as f32))
            .collect();
        let truth = Quad::ordered([raw[0], raw[1], raw[2], raw[3]].map(|p| lens.undistort(p)));
        eprintln!("\n===== {file}  truth(corrected) {}", fmt(&truth));
        let t = Instant::now();
        let bytes = std::fs::read(format!("{DIR}{file}")).unwrap();
        let frame = screen::decode_jpeg(&bytes).unwrap();
        eprintln!("decode {:?}", t.elapsed());

        // detect_all as take_debug calls it
        let t = Instant::now();
        let all = screen::detect_all(&frame, 0.05, Some(&lens)).unwrap_or_default();
        eprintln!("detect_all: {} screen(s) in {:?}", all.len(), t.elapsed());
        for (i, q) in all.iter().enumerate() {
            eprintln!("  #{} {}", i + 1, describe_vs(q, &truth, &card, &lens));
        }

        let cases: [(&str, Option<usize>, Option<[f32; 4]>, bool); 6] = [
            ("default (take_screen)", None, None, false),
            ("default (take_debug green)", None, None, true),
            ("screen=1 (take_screen)", Some(1), None, false),
            ("screen=2 (take_screen)", Some(2), None, false),
            ("screen=1 (take_debug list)", Some(1), None, true),
            ("region", None, Some(REGION), false),
        ];
        for (name, s, r, with_all) in cases {
            let c = CornerCache::default();
            let t = Instant::now();
            let res = resolve_corners(&frame, &req(s, r), Some(&lens), &c, with_all.then_some(&all[..]));
            let dt = t.elapsed();
            match res {
                Ok((q, _, picked)) => {
                    let t2 = Instant::now();
                    let out = screen::rectify(&frame, q, &Options::default(), Some(&lens));
                    eprintln!(
                        "{name}: {:?} in {dt:?}: {} | picked {picked:?} | rectify {:?}: {}",
                        "ok",
                        describe_vs(&q, &truth, &card, &lens),
                        t2.elapsed(),
                        br_pixels(&out)
                    );
                }
                Err(e) => eprintln!("{name}: ERR in {dt:?}: {e:#}"),
            }
        }
        // The raw (unchecked) detections, before fit_to_frame.
        if let Ok(q) = screen::detect_in(&frame, REGION, Some(&lens)) {
            let out = screen::rectify(&frame, q, &Options::default(), Some(&lens));
            eprintln!("region raw detect_in: {} | rectify: {}", describe_vs(&q, &truth, &card, &lens), br_pixels(&out));
        }
        if let Ok(q) = screen::detect(&frame, 0.05, Some(&lens)) {
            eprintln!("default raw detect: {}", describe_vs(&q, &truth, &card, &lens));
        }
        // Rectify the truth itself (BR off frame): clamp or black?
        let out = screen::rectify(&frame, truth, &Options::default(), Some(&lens));
        eprintln!("rectify(truth quad): {}", br_pixels(&out));
    }
}

/// Sketch 4: take_screenshot region=[1300,950,4050,2592] (the workaround
/// docs/pi-board-check.md gives) returns the LCD instead of an error.
#[test]
#[ignore]
fn am62p_region_request_returns_the_lcd() {
    let lens = IMX708_WIDE.at(4608, 2592, None);
    for n in 1..=5 {
        let file = format!("am62p_0{n}.jpg");
        let frame = screen::decode_jpeg(&std::fs::read(format!("{DIR}{file}")).unwrap()).unwrap();
        let r = resolve_corners(&frame, &req(None, Some(REGION)), Some(&lens), &CornerCache::default(), None);
        let (q, _, _) = r.unwrap_or_else(|e| panic!("{file}: {e:#}"));
        assert!(fill(&q) < 30.0, "{file}: {}", fmt(&q));
    }
}
```

Run (release, about 6 min to build from cold on the host above, 8-13 s to run):

```sh
cargo test --release --bin tailvision am62p_ -- --include-ignored --nocapture --test-threads=1 2>&1 \
  | grep -E '=====|^decode|^detect_all|^  #|^default|^screen=|^region|^rectify|^  screen |^DIAG|panicked'
```

`--bin tailvision` matters: without it, the integration test `tests/fuzz_regressions.rs`
(which includes `src/` by path) runs the harness a second time. `am62p_scratch`
prints the per-frame lines above. `detect_all`'s own `#[cfg(test)]` print
`  screen [...] Verdict {...}` gives the plausibility scores. The sketches
fail as quoted.

## Not verified

* **No new binary ran on the unit.** tailvision-am62p still runs the Oct 18
  build (sha256 `fdc5edf6…`, see `am62p_rig.md`). `pi` has no NOPASSWD and no
  root login exists, so main's behaviour on the device (MCP replies, capture_debug
  drawing, timings on the Zero W) is inferred from host runs on the unit's raw
  frames, not observed.
* Every device observation compared against (the "2 of 2" card, 51 %, BR=(3764,2836), and
  the Dec 14 log) is from the **old binary only**.
* The unit's lambda: if `config.json` holds a calibrated `lens_lambda`
  (not read, since it holds the access key), the unit's corrected coordinates differ
  slightly from this run's default -0.0365. The truth's BR moves by about 15 px over ±30 % of lambda.
* The camera's crop is taken as full-sensor, from `list_formats`. The scaler crop
  reported per frame was not read.
* Five frames over 11 minutes. The animation states that gave "2 of 2" in Oct
  were not captured, so symptom 2 being absent is evidence from these
  frames only.
* `am62p_region_01.jpg` (a later frame of the same rig, about 20 px shifted) was not
  scored: it has no `am62p_rig.json` entry.
