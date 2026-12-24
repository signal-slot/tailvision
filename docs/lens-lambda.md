# Lens distortion λ of the Camera Module 3 Wide

## Context

`src/lens.rs` corrects barrel distortion with the one-parameter division model ρu = ρd / (1 + λ ρd²) (`src/lens.rs:1-9`). The default for the Camera Module 3 Wide is `IMX708_WIDE` with λ = -0.0365 (`src/lens.rs:34-38`). **Status (plan #601, lens-constant): the constant is still -0.0365.** Changing it to the proposed -0.02 (or -0.0244) breaks `src/screen*` tests that belong to plan #472, so the change is blocked; see "Handoff to #472" at the end. The comment on it reads:

> Camera Module 3 Wide: 2.75 mm lens on the IMX708 (4608 × 2592 at 1.4 µm).
> Raspberry Pi publishes no distortion data; the default λ is fitted to the
> datasheet's 102° horizontal field of view, which a 2.75 mm pinhole would
> only reach at 99°. calibrate_camera measures the real one.

So -0.0365 is fitted only to the datasheet field of view, not to any frame.

`tests/fixtures/tv02_rig.md` confirms that both LicheeRV units run with this default: no `--lens-lambda` and no stored `lens_lambda`.

No λ measured on real hardware is recorded in `docs/` so far.

## Method

The fit is `lens::measure` (`src/lens.rs:177`), a plumb-line fit: the screen's edges are straight in the scene, so the λ that makes the imaged edges straight is the lens's. No screen dimensions are needed (`src/lens.rs:11-13`).

1. **Blank-image guard** (`src/lens.rs:180-186`). Errors with "the frame is blank or too small to contain the screen" if the frame is under 2 px on a side or its grey range (max - min over all channels) is under 8.
2. **Two rounds** (`src/lens.rs:187-192`). `measure_once` runs with the given lens, then again with the lens carrying the first round's λ, so edge points are gathered close to where they really are. The returned `rms_px_before` is the cost at the λ `measure` was given, evaluated on the second round's points (the same set `rms_px` is taken on), so the two are comparable.
3. **Screen quad** (`src/lens.rs:202`). `screen::detect(frame, 0.05, Some(lens))` finds the four corners. Its errors propagate.
4. **Edge extraction** (`src/lens.rs:203-221`). The frame is downscaled (Triangle filter) so its longest side is at most `MEASURE_SIZE` = 1024 (`:196`); the lens is scaled by the same factor. Then grayscale, Gaussian blur σ = 1.2, and Canny with high threshold `1.33 × median` clamped to 25..90 and low threshold 0.4 × high.
5. **Assigning edge pixels to sides** (`src/lens.rs:222-250`). Each Canny pixel is undistorted with the lens (λ of this round) and compared to the four sides of the quad. It is kept for the nearest side if its parameter t along that side is within 0.08..0.92 (corners excluded) and its distance is under a band of max(4 px, 1.2 % of the longest side). Kept points are stored in normalised camera coordinates, ((x - cx)/f, (y - cy)/f), i.e. still distorted.
6. **Lines kept** (`src/lens.rs:252-274`). Per side, `trim_outliers` (`:340`) drops points whose residual from the total-least-squares line under the starting λ exceeds max(3 × median |residual|, 1/f). Sides with fewer than `MIN_POINTS` = 30 are discarded (`:198`). Fewer than `MIN_SIDES` = 3 remaining sides is an error ("found clear edge points on only N of the screen's sides..."). Before any of this, a quad covering under `MIN_SCREEN_AREA` = 5 % of the frame is refused ("the screen covers only X % of the frame, under 5 %"; shoelace area of the detected corners). If the farthest point is under 0.6 focal lengths from the axis the fit is refused ("the screen is too small in the frame...").
7. **Objective** (`src/lens.rs:359-371`, `:316-338`). For a candidate λ every kept point is undistorted (`undistort_normalised`, `:311`), each side gets a total-least-squares line (`line_fit`: major axis of the scatter, residual = signed perpendicular distance), and the cost is the RMS of all residuals over all sides.
8. **Search** (`src/lens.rs:276-298`). Coarse grid over λ ∈ [-0.30, 0.10] in steps of 0.005, starting from the best of the incoming λ and the grid; then golden-section search (24 iterations) in ±0.005 around the best grid point; λ is the interval midpoint. The cost is not guaranteed unimodal, so the grid minimum is what is refined.
9. **Reported residuals** (`src/lens.rs:150-161`, `:299-307`). Cost × `lens.f` gives camera pixels: `rms_px` at the measured λ, `rms_px_before` at the λ the fit was given (on the same points as `rms_px`), `rms_px_uncorrected` at λ = 0; `points` is the total number of kept edge points.

Failure modes: blank/tiny frame; `screen::detect` failing or finding a wrong quad; fewer than 3 sides with ≥ 30 points; screen too small in frame (reach < 0.6); a scene without straight edges or with UI/bezel edges that survive trimming. a screen under 5 % of the frame; a λ at the edge of the scan (≥ 0.095 or ≤ -0.295, `EDGE_HI`/`EDGE_LO`) is an error that names the λ and its RMS, not a result (this is how +0.11 got stored on tailvision-01). λ is also confined to the search range [-0.30, 0.10] and depends on the lens normalisation (see below).

### Straightness RMS

In this document **straightness RMS** is the residual the plumb-line fit gives for a fixed λ: the RMS distance, in camera pixels, of the screen's edge points from their best-fit straight lines after undistortion with that λ (`straightness`, `src/lens.rs:360`, times `lens.f`). It is reported at the default λ = -0.0365 and at the measured λ. The first is `Measurement::rms_px_before` when the fit is started from the default lens; the second is `rms_px`.

### λ normalisation

λ is in **Profile units**: `Profile::at` (`src/lens.rs:62`) scales the sensor-pixel focal length to the frame (and crop), and `measure` fits λ against that normalised radius. A λ measured through the right `Lens` is therefore directly the `IMX708_WIDE.lambda` value; no rescaling is needed to compare units or to propose a constant.

| unit | frame | `Lens` used | f (camera px) |
|---|---|---|---|
| tailvision-am62p | 4608×2592 `/shot.jpg` | `IMX708_WIDE.at(4608, 2592, None)` | 1964.29 |
| tailvision-01 | 2304×1296 | `IMX708_WIDE.at(2304, 1296, None)` | 982.14 |
| tailvision-02 | 2304×1296 | `IMX708_WIDE.at(2304, 1296, None)` | 982.14 |

On the LicheeRV units the frame always is the full-sensor 2×2-binned mode (`lichee/cvi-still/cvi-still.c`, `(0,0)/4608x2592` crop), so `None` and the explicit crop give the same `Lens`. On the Pi, am62p's 4608×2592 `/shot.jpg` is also the full sensor; that is read from the sibling note, not queried from the unit.

Caveat for anyone repeating this: `/shot.jpg` and MCP raw frames do not expose ScalerCrop. A frame taken at a non-default Pi mode (1536×864 means crop (768,432)/3072×1728) needs that crop in `at()`; otherwise multiply the result by (f_true/f_assumed)², 2.25 for that mode. Older measurements (before the guards) took `rms_px_before` from round 1's points, so it was not comparable with `rms_px`; every "@ -0.0365" below is evaluated on the same points as the "@ measured" value next to it.

### Terms used below

* **Spread** = the sample standard deviation (n − 1) of the per-frame λ, unless a table says otherwise. Frames from one static pose do not average down, so the real uncertainty of a unit's λ is larger than that spread (below).
* **Materially different** from -0.0365 (from the synthetic-frame check): |Δλ| > 0.006 from one frame, or > 0.003 from the median of ≥ 10 frames taken in different poses. Frames from one static pose count as ±0.005–0.008. The fit reads about +0.001 high (less barrel), so -0.0355 is consistent with -0.0365.
* A result near +0.10…+0.11 (0.105, 0.1100, 0.12) is the fit hitting its search limit, not a measurement.

## Access rules

The units were used only with shared, read-only access. There was no flash lease, no install, no restart and no config change, and `calibrate_camera` was never called (it locks focus, exposure and white balance and stores `lens_lambda` in the unit's config). How each unit was actually reached:

| unit | what was done on it | not done |
|---|---|---|
| tailvision-am62p | `GET /shot.jpg` ×5 and `GET /debug.jpg` ×1 over HTTP from the task machine; MCP `list_formats` (read-only) | no other MCP tool (no `take_screenshot`, `capture_debug`, tap, swipe, keys), no ssh, `calibrate_camera` never called |
| tailvision-01 | `ssh root@tailvision-01`, read-only: read `config.json` (key not copied), `/proc`, init script, logs; 5 × `curl http://localhost/shot.jpg` on the unit | no MCP tool, no `/debug.jpg`, nothing written, `calibrate_camera` never called |
| tailvision-02 | `ssh root@tailvision-02`, read-only: 5 × `curl .../shot.jpg` and one MCP `capture_debug(raw=true)`, all of which failed (HTTP 500, `cvi-still failed: ioctl SYS_ION_ALLOC failed`); read-only diagnosis of syslog and the ION heap | no restart (it was needed and not allowed), `calibrate_camera` never called |

So the skeleton's rule "frames from `/shot.jpg` or MCP" holds for tailvision-am62p; for tailvision-01 and tailvision-02 the same `/shot.jpg` was fetched through a read-only ssh session (`curl` on the unit), which is how `tv02_rig.md` did it too.

## Results

Columns: frame | resolution | edges used | λ measured | spread | straightness RMS @ -0.0365 | straightness RMS @ measured | notes. RMS values are camera pixels at the resolution the fit ran at (compare RMS only within one frame size). "Spread" is the unit's sample SD over the listed frames, repeated on every row of its table.

### tailvision-am62p

Pi camera seeing the AM62P LCD at about 29 % of the frame. Notes: `tests/fixtures/lens_am62p.md`; frames `tests/fixtures/lens_am62p_01..05.jpg` (fetched 2026-12-20 03:25–03:31 UTC, 74–76 s apart, a plain full-screen colour gradient on the LCD, dark room, camera not moved).

Steps run / not run:

* **Ran on the unit:** `/shot.jpg` ×5 (committed byte-exact), `/debug.jpg` ×1 (one outline on the whole LCD, no false quad; not committed), MCP `list_formats`.
* **Ran on the host:** stock `lens::measure` on all 5 frames (it locks onto the LCD on each one), the same measure replayed round by round to get RMS at -0.0365 on the same points, per-side λ, a region-constrained `detect_in`, and manual-corner fits at 1024 px and 4608 px. Measure's scan is at `MEASURE_SIZE` = 1024.
* **Not run:** `calibrate_camera`; any other MCP tool; reading the unit's stored `lens_lambda` or command line; ScalerCrop (assumed (0,0)/4608×2592, from the full-sensor 4608×2592 mode); sub-pixel edge localisation; a fit of the optical centre; edges outside the LCD (dark room, none).
* The manual LCD corners of the manual fits came from an earlier fetch of the same scene, not re-read from these frames; they agree with the stock quads within about 20 px and the 1024-px manual fit agrees with stock `measure` within 0.001.

Stock `lens::measure`, 1024 px, all four LCD sides (points at t 0.08…0.92 of each side, reach 0.61–0.63 focal lengths, 1035–1156 points per frame):

| frame | resolution | edges used | λ measured | spread | straightness RMS @ -0.0365 | straightness RMS @ measured | notes |
|---|---|---|---|---|---|---|---|
| lens_am62p_01 | 4608×2592 (fit at 1024) | LCD top/right/bottom/left (389/208/350/209 pts) | -0.0260 | 0.0023 | 1.783 | 1.765 | uncorrected 1.869 |
| lens_am62p_02 | same | same (353/209/370/103) | -0.0211 | | 1.635 | 1.579 | uncorrected 1.680 |
| lens_am62p_03 | same | same (383/212/371/121) | -0.0231 | | 1.749 | 1.709 | uncorrected 1.821 |
| lens_am62p_04 | same | same (370/201/359/148) | -0.0266 | | 1.697 | 1.676 | uncorrected 1.814 |
| lens_am62p_05 | same | same (381/194/361/103) | -0.0252 | | 1.669 | 1.640 | uncorrected 1.776 |
| **mean** | | | **-0.0244** | **0.0023** | | | range -0.0266 … -0.0211 |

Cross-checks on the same frames (manual LCD corners):

| fit | λ per frame 01…05 | mean | SD | RMS @ -0.0365 → @ measured |
|---|---|---|---|---|
| all four sides, 4608 px | -0.0268, -0.0286, -0.0270, -0.0302, -0.0266 | -0.0278 | 0.0015 | 0.55–0.66 → 0.53–0.62 px |
| top + right only, 4608 px, iterative trim | -0.0443, -0.0453, -0.0374, -0.0406, -0.0385 | -0.0412 | 0.0035 | 0.38–0.43 → 0.36–0.43 px |
| top + right only, 1024 px, iterative trim | -0.0378, -0.0322, -0.0315, -0.0446, -0.0342 | -0.0361 | 0.0054 | 1.51–1.57 px at both (differences ≤ 0.015 px) |

What the unit says:

* Straightness is almost indifferent to λ: the measured λ straightens the LCD outline by only 0.02–0.06 px RMS compared with -0.0365 (1024 px), and 0.02–0.04 px at 4608 px. Both beat λ = 0 by 0.10–0.31 px.
* The frame-to-frame SD (0.002–0.005) is not the uncertainty. The choice of sides moves λ by about 0.015: the top side alone wants -0.040…-0.051, the bottom -0.020…-0.026, the short, dim left and right sides scatter around 0 and above (the left side of frame 05 pins at the search limit +0.105 and is not a measurement). Likely causes are an optical centre off the frame centre, a not perfectly planar panel, and sides that reach only 0.62 f. A systematic uncertainty of about ±0.03 goes with every number from this unit.
* **Best estimate from this unit: λ ≈ -0.026, plausible range about -0.045…-0.021.** -0.0365 is inside the range, so this unit alone does not show a material difference; it leans towards weaker barrel. The stock mean is 0.012 above -0.0365, which exceeds the ±0.005–0.008 allowed for one static pose, so the lean is not nothing.
* An earlier fetch the same day (5 other frames, not committed) gave -0.0228 ± 0.0026 stock and -0.0269 ± 0.0007 at 4608 px, in agreement.
* Provenance caveat: `lens-am62p`'s handoff quoted a different run of this rig (other LCD content; stock `measure` failed there and pinned at +0.105/+0.110; top + right only, 1024 px: -0.0085 ± 0.0055, range -0.0174…-0.0024; the two sides disagreed, top ≈ -0.033, right ≈ +0.008). Those frames are not in this tree; the notes and frames committed here are the later run above. Both runs say "weaker barrel than -0.0365, probably", with the same ±0.03 caveat.
* For whoever re-checks detection here: the whole LCD is inside the frame (corners in camera px TL (1385,865), TR (3270,933), BR (3100,2372), BL (1162,1992)), unlike `docs/pi-board-check.md`, where the bottom-right corner was cut off. `detect_in` with a box around the LCD returns the outer case rather than the LCD.

### tailvision-01

Not aimed at a screen as the plan assumed, but on 2026-12-19 it looked down at a tablet LCD among dev boards and cables, giving long straight edges (panel, bezel, highlights). Notes: `tests/fixtures/lens_tv01.md`; frames `tests/fixtures/lens_tv01_01.jpg`, `_02`, `_03` (f1, f3, f5 of five; f2 and f4 differ only in the animated screen content and are not committed, their numbers are included).

Steps run / not run:

* **Ran on the unit (read-only, ssh):** read config, `/proc`, init script and logs; 5 × `curl http://localhost/shot.jpg` 70 s apart.
* **Ran on the host:** a hand-seeded plumb-line fit on seven edges with the product's own `undistort`/`line_fit` (edge list `edges.txt` in `lens_tv01.md`), per-edge and subset fits, free-centre and two-term diagnostics, and `lens::measure` from three start values.
* **Not run:** `calibrate_camera`; any MCP tool; `/debug.jpg`; any change on the unit. The unit's start-up log line with λ had rotated out.
* **Found on the unit:** `config.json` holds `lens_lambda = +0.109998755` and a `camera_lock`, from a `calibrate_camera` someone else made about 20 minutes after boot. tailvision-01 therefore corrects with **λ = +0.11, not the default**; `tv02_rig.md`'s "both units run with the default" does not hold for this unit. +0.11 is the top of `measure`'s scan, so it is a search-limit result, not a measurement. Left as found (read-only lease).

Edges: top, left and bottom of the lit panel plus the bezel/glass lines (r/f ≤ 1.06, "inner"), and two bright lines along the tablet's right edge (r/f 1.10–1.21). All 7 edges together, 2304×1296, 741–810 points per frame:

| frame | resolution | edges used | λ measured | spread | straightness RMS @ -0.0365 | straightness RMS @ measured | notes |
|---|---|---|---|---|---|---|---|
| lens_tv01_01 (f1) | 2304×1296 | all 7 | -0.0173 | 0.0010 | 2.837 | 2.702 | RMS @ 0: 2.804 |
| f2 (not committed) | same | all 7 | -0.0179 | | 2.950 | 2.832 | |
| lens_tv01_02 (f3) | same | all 7 | -0.0189 | | 2.743 | 2.634 | |
| f4 (not committed) | same | all 7 | -0.0180 | | 2.836 | 2.720 | |
| lens_tv01_03 (f5) | same | all 7 | -0.0199 | | 3.068 | 2.984 | |
| **mean** | | | **-0.0184** | **0.0010** | | | range -0.0199 … -0.0173 |
| f1 | same | inner 5 (r/f ≤ 1.06) | -0.0068 | 0.0004 | 1.661 | 0.772 | mean over f1–f5 -0.0072 |
| f1 | same | clean 5 (T_act, L_act, L_glass, R_glass, B_act) | -0.0103 | 0.0003 | 1.778 | 1.189 | mean -0.0107 |
| f1 | same | right 2 (R_glass, R_out; r/f 1.10–1.21) | -0.2054 | 0.0084 | 5.155 | 3.069 | mean -0.2092 |

What the unit says:

* Frame noise is ±0.001; **the choice of edges matters far more**: -0.007 (inner) … -0.018 (all) … -0.21 (far right), and single edges range from +0.010 to -0.29. The all-edge curve is flat (±0.01 around the optimum adds only 0.03 px). At the default, the inner edges are left 0.9 px (+115 %) worse than at their own optimum.
* The one-term model fits this lens poorly beyond r/f ≈ 1: a two-term fit (l1 ≈ +0.064, l2 ≈ -0.072; diagnostic only, not the product's model) cuts the RMS from 2.70 to 1.59 px on f1 (slight pincushion near the centre, strong barrel beyond r/f ≈ 1). The right-hand lines are a highlight and the tablet's outer outline, so part of their bend may be the bezel's own shape; this view cannot exclude it. A free optical centre helps only 1–2 %.
* **This unit alone does not support one replacement constant** (-0.007 … -0.018 by region). Its inner-field value (about -0.007…-0.011) is the one to compare with am62p's, whose LCD sits at r/f ≤ 0.63 and also leans towards weaker barrel.
* `lens::measure` on these frames does not work (detector quad is not the panel; answers jump between -0.18 and +0.12 depending on the start, often at 0.105/0.12). That is very likely how +0.11 got stored.
* Reproduction needs only the committed frames, the `edges.txt` and the harness printed in the note (§Reproducing); the camera did not move between frames, so the seeds are in raw-frame pixels.

### tailvision-02

Two small screens (an FRDM board and an M5Stack, 1–2 % of the frame each); weak cross-check only. Notes: `tests/fixtures/lens_tv02.md`.

Steps run / not run:

* **Did not run: no new frames.** The unit's camera was broken for the whole task: every `/shot.jpg` (5 attempts 15:52–16:03 UTC, re-checked at 16:56, 17:07, 17:09) and one MCP `capture_debug(raw=true)` returned HTTP 500 `cvi-still failed: ioctl SYS_ION_ALLOC failed`. Cause, read-only: about 54 MB of the 110 MB ION carveout is held by leaked `ISP_SHARED_BUFFER_0` buffers, and `/etc/init.d/S96tailvision.orig` runs next to `S96tailvision` and restarts a second `tailvision` every ~3 s. Fixing it needs a restart, which this plan forbids. So there are **no `tests/fixtures/lens_tv02_*.jpg`** and no measurement on new tailvision-02 frames.
* **Ran on the host** on the four existing frames `tests/fixtures/tv02_01..04.jpg` (from `tv02_rig.md`, static rig, a few minutes apart, 2304×1296): `lens::measure`, and a hand-seeded plumb-line fit over 12 edges (FRDM sides, M5 front face, box edges, wall post and corner, the shelf post) with `straightness`, the cost `measure` minimises.
* **Not run:** `calibrate_camera`; any change or restart on the unit; anything on the M5Stack's LCD edges (not visible; its front face was used).

`lens::measure` results (all rejected: wrong outline or refusal, see the baseline section):

| frame | `measure` |
|---|---|
| tv02_01 | Ok, λ +0.1100, 7.54 px on a wrong outline (search limit) |
| tv02_02 | Err "the screen is too small in the frame…" |
| tv02_03 | Err, same |
| tv02_04 | Ok, λ +0.1100, 6.91 px on a wrong outline (search limit) |

Seeded plumb-line fit (all 12 edges):

| frame | resolution | edges used | λ measured | spread | straightness RMS @ -0.0365 | straightness RMS @ measured | notes |
|---|---|---|---|---|---|---|---|
| tv02_01 | 2304×1296 | all 12 (2274 pts) | -0.0846 | 0.0024 | 1.281 | 0.429 | curve width [-0.0910, -0.0775] |
| tv02_02 | same | all 12 (2344) | -0.0869 | | 1.481 | 0.480 | [-0.0935, -0.0800] |
| tv02_03 | same | all 12 (2254) | -0.0810 | | 1.044 | 0.414 | [-0.0885, -0.0730] |
| tv02_04 | same | all 12 (2265) | -0.0838 | | 1.252 | 0.413 | [-0.0900, -0.0770] |
| **mean** | | | **-0.0841** | **0.0024** | | | range -0.0869 … -0.0810; curve width ±0.007 |
| tv02_01..04 | same | scene without shelf post (6) | -0.0526, -0.0513, -0.0478, -0.0544 | mean -0.0515 | 0.400 … 0.369 | 0.395 … 0.363 | curve width ±0.05, includes the default |
| tv02_01..04 | same | FRDM sides only (4) | -0.0112, -0.0044, -0.0285, -0.0495 | | 0.131–0.138 | 0.131–0.137 | flat; no constraint |
| tv02_01..04 | same | both panels (7) | +0.100 (scan limit) | | 0.226–0.255 | 0.215–0.243 | no constraint; limit result |

How straight the screens come out: the FRDM outline is 0.137 px RMS at -0.0365 and 0.137 at the fitted λ (0.140 at -0.0846); both panels together 0.252 px at -0.0365 and 0.258 at -0.08. The screens are straight to well under a pixel with either λ and cannot tell them apart (their sagitta change between -0.0365 and -0.084 is ≤ 0.13 px against 0.13 px edge-pick noise).

What the unit says: **λ = -0.084 ± 0.003 across frames, ± 0.007 curve width, and it rests on a single long edge** (the white shelf post at the left, 871 px, reach 1.11 f; sagitta change +9.1 px between the two λ values). Without that edge it is -0.05 ± 0.05, which includes the default. The post keeps 0.6–0.7 px RMS even at its best λ against 0.3–0.4 px for the other edges, so some of its curvature is not λ (higher-order terms, off-centre axis, or a post that is not straight); one box edge wants λ ≥ +0.03. The four frames are one static pose, so ±0.003 is pick noise, not uncertainty. **Treat tailvision-02 as a cross-check that leans towards a more negative λ, not as a measurement to change the constant on, and do not use its `measure()` results.**

### Baseline from committed fixtures

(Item lens-fixtures-baseline; host only, no device.) **The six committed IMX708 Wide frames (`tv02_01..04`, `scene04`, `scene05`) do not constrain λ.** `lens::measure` returns λ = +0.1100 on `tv02_01`, `tv02_04` and `scene05`, and errors "the screen is too small in the frame to measure the lens" on `tv02_02`, `tv02_03` and `scene04`. +0.1100 is the top of `measure_once`'s scan range, because the plumb-line cost is monotone over the whole range on every frame. Over the barrel range [-0.10, 0] the cost moves 0.12–0.98 px against a 5.8–22.7 px baseline, and the minimum inside that range is always at λ = 0. RMS of the gathered edge points at -0.0365: mean 10.404 px (sd 6.531, range 5.849–22.681); at the fitted λ the mean is 9.946 px, a gain of 0.458 px mean (0.5–7.1 %). Nothing in these frames contradicts -0.0365 and nothing supports it; no λ from them is a measurement, and they do not validate the default. (`Measurement`'s three RMS fields come from two edge sets: `rms_px_before` from round 1, `rms_px` and `rms_px_uncorrected` from round 2, so "before vs after" is not comparable; on `scene05`, `rms_px_uncorrected` is 6.220 px and `rms_px_before` 22.681 px.)

Why `measure` pins at the limit (item lens-measure-diagnose): it relies on `screen::detect`'s default pick, so on a rig with several screens or a false quad it fits the wrong outline; its cost function is not the cause (the independent pixel-scaled fit below reproduces it). Every 0.105/0.1100 in this document is therefore "the fit hit its search limit", and tv02's "too small" errors are a second-round detection of another object. The existing `measures_the_lens_from_the_screen_edges` test passes only because it uses a clean, large, centred synthetic screen. Screens at 1–2 % of the frame (tailvision-02) can never be measured by `measure`: `screen::detect(frame, 0.05, …)` needs ≥ 5 %, and even the true panel corners pin at +0.11 and sit below the 0.6 f reach gate (FRDM 0.31 f, M5Stack 0.51 f).

### Fit accuracy on synthetic frames

(Item lens-synthetic; host only, synthetic frames of known λ.) These thresholds are what the real-frame results above are judged against:

* A measured λ is **materially different** from -0.0365 only if |Δλ| > 0.006 from one frame, or > 0.003 from the median of ≥ 10 frames taken in different poses.
* Frames from one static pose do not average down: treat them as ±0.005–0.008 (whole-pixel edge locations cause a pose-dependent bias up to ±0.008).
* The fit reads about +0.001 high (less barrel).
* Use the median and discard results near +0.10…+0.11. Compare RMS only within one frame size.

Applied here: all three real-frame sets above come from one static pose per unit (five frames of am62p, five of tv01, four of tv02), so the ±0.005–0.008 allowance is what their frame spread means, not the 0.001–0.003 the tables show.

### Independent estimate from generic straight edges

(Item lens-alt-fit; host only, no device touched, `calibrate_camera` never called.) A second fit that does not use `screen::detect`: it chains long straight edges from the frame itself (one edge track per line, pixel-scaled cost). Its cost gives almost the same λ as `lens.rs`'s `straightness` on the same chains. On the real frames it agrees on **less barrel than -0.0365**: tailvision-am62p about -0.004 ± 0.01; scene05, tailvision-01 and scene03 about 0. At its fitted λ the straightness is 0.1–0.4 px RMS better than at -0.0365, and λ = 0 does about as well as the fitted λ. The bootstrap SD understates the true error about 2× on synthetic frames. tv02 at -0.11 came from a single edge and is discarded. Its proposed constant was about -0.005, plausible range -0.02…+0.01.

## Conclusion

Which steps ran on which unit is in the three result sections: new frames were fetched from tailvision-am62p (5) and tailvision-01 (5, 3 committed); **none could be fetched from tailvision-02**, whose numbers come from the four older `tv02_0*.jpg` frames. No λ here comes from `lens::measure` working as intended except tailvision-am62p's, and no device was changed.

| source | λ | what it rests on | vs -0.0365 |
|---|---|---|---|
| tailvision-am62p, stock `measure` | -0.0244 ± 0.0023 (static pose; true uncertainty ≈ ±0.03) | whole LCD outline, 5 frames | Δ +0.012; inside the plausible range -0.045…-0.021 |
| tailvision-am62p, 4608 px, 4 sides | -0.0278 ± 0.0015 | same | Δ +0.009 |
| tailvision-01, all 7 edges | -0.0184 ± 0.0010 | tablet edges, 5 frames | Δ +0.018 |
| tailvision-01, inner edges (r/f ≤ 1.06) | -0.0072 ± 0.0004 | panel edges, comparable to am62p's field | Δ +0.029 |
| second fit (generic edges) | -0.004 ± 0.01, about 0 elsewhere | am62p, tv01, scene05, scene03 | less barrel |
| tailvision-02 | -0.084 ± 0.003 (±0.007) | one long edge; -0.05 ± 0.05 without it | more barrel; not usable |

The usable estimates all point the same way: less barrel than -0.0365, by about 0.01–0.03, and they were found with different edges, different units and two different fits. Each alone is within or close to its own systematic uncertainty (am62p's range includes the default; tv01's depends on the edges), so none of them is a firm measurement, and tailvision-02 points the other way on one edge. Taken together they exceed the materiality allowance for one static pose (0.006–0.008) on both units whose result is usable. So -0.0365 is not confirmed by the measurements, and the doc ends with a handoff rather than with "-0.0365 holds". The evidence is still weak: this is a proposal to be confirmed, not a calibration.

What comes next, in order: (1) the owner of `src/lens.rs` applies the measured λ (below); (2) screen detection is then checked again on the units with it, in the plans that own that area (#525 corner outside the frame, #493 screen numbering on tailvision-am62p, #472 tailvision-02's screens). Before step 2, tailvision-01's stored `lens_lambda` = +0.11 and camera lock must be cleared or overridden (`calibrate_camera lock=false` plus removing `lens_lambda`, or `--lens-lambda`), which needs a lease that allows changing the unit; tailvision-02 needs someone with an exclusive lease to restart it and disable `/etc/init.d/S96tailvision.orig`, after which a follow-up can fetch new `lens_tv02_*.jpg` frames. Neither was done here.

## Handoff

For the plan that owns `src/lens.rs` (this item did not edit it, nor `src/pipeline.rs` or `src/screen*`).

**Proposed constant: `IMX708_WIDE.lambda = -0.02`** (`src/lens.rs`, the `IMX708_WIDE` constant). Basis: tailvision-am62p -0.024…-0.028, tailvision-01 -0.007…-0.018, second fit about -0.004…0; plausible range -0.03…-0.005. This is a round number inside the overlap, to be confirmed; if the owner prefers a single measurement, use tailvision-am62p's -0.0244 (the only unit on which the stock `measure` worked and gave a repeatable number). Do not use tailvision-02's -0.084. λ is in Profile units, so the number goes into the constant unchanged. Also fix the comment on `IMX708_WIDE` ("fitted to the datasheet field of view") when the value changes.

**Failing-test sketch.** The crate is a binary without `lib.rs`, so a file in `tests/` cannot see `lens`; the test is a `#[cfg(test)]` module in `src/lens.rs` (it uses the private `straightness`, `undistort_normalised`). A sketch compiled earlier in a throwaway copy failed on the current -0.0365 with "IMX708_WIDE.lambda -0.0365 leaves screen edges 1.92 px off straight; plumb-line λ -0.004 leaves 0.00 px" and passed with -0.004:

```rust
// in src/lens.rs, #[cfg(test)]
const LAMBDA_MEAS: f32 = -0.02; // docs/lens-lambda.md
const TOL: f32 = 0.003;         // synthetic materiality threshold, median of >= 10 poses

#[test]
fn imx708_wide_lambda_matches_the_measured_lens() {
    // Synthetic: lines of a screen outline that is straight in the scene, bent by the
    // lens the measurements describe (distort with LAMBDA_MEAS, normalised coords),
    // then straightened with the product's constant.
    let sides: Vec<Vec<Pt>> = /* four sides of a 0.9 f wide rectangle, sampled, distorted */;
    let at_default = straightness(&sides, IMX708_WIDE.lambda);
    let at_meas = straightness(&sides, LAMBDA_MEAS);
    assert!(at_meas < 1e-4);
    assert!(
        at_default <= at_meas + 0.15 / IMX708_WIDE.at(2304, 1296, None).f,
        "IMX708_WIDE.lambda {} leaves {:.2} px off straight; measured {} leaves {:.2} px",
        IMX708_WIDE.lambda, at_default * f, LAMBDA_MEAS, at_meas * f
    );
    assert!((IMX708_WIDE.lambda - LAMBDA_MEAS).abs() <= TOL);
}
```

It fails today for any |LAMBDA_MEAS + 0.0365| > ~0.003 and passes once `src/lens.rs:42` carries the new value. A real-frame variant (`#[ignore]`d until detection is fixed): load `lens_am62p_01..05.jpg`, gather long straight chains, and assert `straightness` at `IMX708_WIDE.lambda` is no more than 1.05 × its minimum over λ; today the default gives 1.23–1.52 px against 1.01–1.47 px at the fitted λ. The fixtures do not allow `measure` itself as the test oracle: see below.

**Also for the `src/lens.rs` owner (suggestions, not done here):**

1. `measure` can return a λ at the edge of its scan (0.105/0.110/0.12) without flagging it, and it is how tailvision-01 got +0.11 stored. Treat λ ≥ 0.095 or ≤ -0.295 as an error. Failing-test sketch: `measure(lens_am62p_02.jpg)` (or a synthetic small-screen frame) returns either an error or a λ inside (-0.30, 0.10) with RMS below 5 px; before the stock quad lock this returned 0.105 at 27 px RMS in the earlier run.
2. Locate edges with sub-pixel precision, or at full resolution instead of the 1024-px copy (whole-pixel edges are the main error source, up to ±0.008 pose-dependent bias).
3. Report `rms_px_before` on the same point set as `rms_px`.
4. Make the "screen under about 5 % of the frame" refusal explicit.
5. A single λ fits this lens poorly beyond r/f ≈ 1 (tailvision-01: two-term fit halves the RMS). If far-field screens matter, consider a second term; do not fit the constant to the right-edge lines (-0.21), which may be bezel shape.

**For the screen-detection plans (#525, #493, #472):** after the constant changes, re-check detection on the units with it. tailvision-01 currently has stored λ = +0.11 and a camera lock; tailvision-02 returns `SYS_ION_ALLOC failed` until restarted with `S96tailvision.orig` disabled; tailvision-am62p's LCD is wholly inside the frame (corners above) and detects cleanly with a plain gradient on it.

## Handoff to #472

Plan #601 (item lens-constant) tried the Handoff's constant and kept `IMX708_WIDE.lambda = -0.0365` because `src/screen*` tests depend on it and may not be edited there. The new test `imx708_wide_lambda_matches_the_measured_lens` (`src/lens.rs`, LAMBDA_MEAS = -0.02, TOL = 0.003) is `#[ignore]`d with that reason. At -0.0365 it fails with: `IMX708_WIDE.lambda -0.0365 leaves 0.20 px off straight; measured -0.02 leaves 0.00 px` (limit 0.15 px). Host only, no device touched.

**Failing tests at λ = -0.02** (6 in `src/screen*`, 1 more in `src/lens.rs`):

| test | message |
|---|---|
| `screen::tests::detects_and_rectifies_through_a_wide_lens` | `corrected 1.4, plain 1.7` (src/screen.rs:2426) |
| `screen::tests::finds_every_screen_in_a_wide_frame` | `single pick is not one of the screens` (screen.rs:2497) |
| `screen::tests::finds_the_screen_in_a_rough_region` | `console: corner (211.85, -12.95) far outside the region` (screen.rs:2593) |
| `screen::rig_tests::tv02_corners_within_2px` | `tv02_01.jpg frdm: inf px > 2` |
| `screen::rig_tests::tv02_finds_exactly_the_two_panels` | `tv02_01.jpg frdm missed` |
| `screen::multi::candidates::tests::candidates_hold_both_tv02_panels` | `tv02_01.jpg frdm: nearest candidate 388.1 px off` |
| `lens::tests::wide_profile_matches_the_datasheet_field_of_view` (lens.rs, hard-codes 102° ± 0.5; gives 100.68°) | to be rewritten with the constant |

**At λ = -0.0244** (5 failures): `detects_and_rectifies_through_a_wide_lens` (`assertion left == right failed, right: (400, 255)`, screen.rs:2410), `finds_every_screen_in_a_wide_frame` (`single pick is not one of the screens`), `measures_the_lens_from_the_screen_edges` (`the screen is too small in the frame to measure the lens`, screen.rs:2447), plus in lens.rs `wide_profile_matches_the_datasheet_field_of_view` (101.03°) and `measure_reports_the_starting_lambdas_error_as_before` (same "too small" error). The tv02 tests and `finds_the_screen_in_a_rough_region` pass at -0.0244.

**What #472 would need:** (1) the tv02 fixtures and tests (`tv02_01.jpg` frdm panel) were tuned under -0.0365; they need re-tuning, or their lens passed explicitly (`IMX708_WIDE.with_lambda(-0.0365)`) so they do not follow the product default; (2) the synthetic wide-lens tests in `src/screen.rs` should build their frames with an explicit λ instead of `IMX708_WIDE`; (3) the `measure` small-screen refusal threshold interacts with the λ (the "too small" errors at -0.0244). Once those no longer read `IMX708_WIDE.lambda`, change `src/lens.rs:42` to -0.02, rewrite `wide_profile_matches_the_datasheet_field_of_view` (the 102° field of view no longer holds), and remove the `#[ignore]`. These runs are host-only; the tv02 note stays "tailvision-02 not re-checked".

## Re-measure after the constant change (plan #601)

**Status: the fresh-frame run did not happen.** The numbers below are a host replay of the five committed frames of 2020-12-20 (`tests/fixtures/lens_am62p_01..05.jpg`), not fresh frames. They show that the new test reproduces the table above; they are not a new observation of the unit.

What was tried on tailvision-am62p (observation only, nothing installed or changed, no other unit touched): `GET /shot.jpg` from the task machine fails (`Could not resolve host: tailvision-am62p`, the tailnet name does not resolve there); through the leased `ssh pi@tailvision-am62p -- curl http://localhost/shot.jpg` the unit answers `401 unauthorized: set Authorization: Bearer <access key>`. The access key is a credential stored on the unit; it was not read or copied. The MCP `capture_debug raw=true` returns an image inside the tool reply and cannot be saved byte-exact as a file, and a lens-corrected or re-encoded frame would not be comparable. So no frame was fetched. To get one: give the item the access key (or a way to call `/shot.jpg` without it), then run

```sh
TAILVISION_LENS_FRAMES=<dir of fetched *.jpg> cargo test --release --bin tailvision measure_frames_in_env_dir -- --ignored --nocapture
```

The test (`lens::tests::measure_frames_in_env_dir`, `#[ignore]`d; skips with a message when the variable is unset) prints, for each frame and for a start at -0.0365 and at the current `IMX708_WIDE.lambda`: λ, `rms_px`, `rms_px_before`, `rms_px_uncorrected`, points or the error, and the straightness in px at -0.0365, at the current constant, at -0.02 and at the measured λ, over the second round's edge points (`edge_sides`, split out of `measure_quad_from`, no change of behaviour).

**Ran where:** frames from the repository; all computation on the host (release build). Nothing ran on tailvision-am62p except the two refused/failed fetch attempts above.

The constant is still -0.0365 (blocked on #472), so "old" and "current" give identical rows; the -0.02 column is the proposed value, evaluated on the same points. Lens `IMX708_WIDE.at(4608, 2592, None)`, fit at 1024 px.

| frame | λ measured | points | rms_px @ -0.0365 | @ -0.02 | @ measured | uncorrected |
|---|---|---|---|---|---|---|
| lens_am62p_01 | -0.0260 | 1156 | 1.777 | 1.764 | 1.759 | 1.869 |
| lens_am62p_02 | -0.0211 | 1035 | 1.631 | 1.578 | 1.578 | 1.680 |
| lens_am62p_03 | -0.0231 | 1087 | 1.749 | 1.711 | 1.709 | 1.821 |
| lens_am62p_04 | -0.0266 | 1078 | 1.697 | 1.685 | 1.676 | 1.814 |
| lens_am62p_05 | -0.0252 | 1039 | 1.671 | 1.647 | 1.641 | 1.776 |
| **median** | **-0.0252** | | 1.697 | 1.685 | 1.676 | |

Same λ and RMS as the first table of this document. `rms_px_before` (same points as `rms_px`) is 1.783, 1.635, 1.749, 1.697, 1.669. Within TOL 0.003: -0.02 is within 0.003 of frames 02 (0.0011) and 03 (0.0031, just over); it is 0.0060, 0.0066, 0.0052 from 01, 04, 05, and 0.0052 from the median. So against these frames -0.02 is not within TOL of the per-frame fits (they lean to about -0.025); -0.0244 would be. This is the old data, so no conclusion about the unit's present state; the RMS gain of -0.02 over -0.0365 is 0.01–0.05 px, within the pose-dependent spread already documented. Proposal stays: the Handoff's -0.02 is fine as a cross-unit value; -0.025 is the better fit for this unit alone. The constant was not changed here.
