# Lens distortion λ of the Camera Module 3 Wide

## Context

`src/lens.rs` corrects barrel distortion with the one-parameter division model ρu = ρd / (1 + λ ρd²) (`src/lens.rs:1-9`). The default for the Camera Module 3 Wide is `IMX708_WIDE` with λ = -0.0365 (`src/lens.rs:34-38`). **Status (plan #602, lambda-constant): the constant is now -0.02** (was -0.0365, fitted to the datasheet field of view). The tests that were tuned to -0.0365 pin their lens to `lens::FIXTURE_LAMBDA`; see "Handoff to #472". The comment on it reads:

> Camera Module 3 Wide: 2.75 mm lens on the IMX708 (4608 × 2592 at 1.4 µm).
> Raspberry Pi publishes no distortion data; the default λ is the plumb-line
> measurement of docs/lens-lambda.md (tailvision-am62p -0.024…-0.028,
> tailvision-01 -0.007…-0.018; tailvision-02's -0.084 is not used).
> calibrate_camera measures the real one.

The former default -0.0365 was fitted only to the datasheet field of view, not to any frame.

`tests/fixtures/tv02_rig.md` confirms that both LicheeRV units run with this default: no `--lens-lambda` and no stored `lens_lambda`.

No λ measured on real hardware is recorded in `docs/` so far.

## Method

The fit is `lens::measure` (`src/lens.rs:177`), a plumb-line fit: the screen's edges are straight in the scene, so the λ that makes the imaged edges straight is the lens's. No screen dimensions are needed (`src/lens.rs:11-13`).

1. **Blank-image guard** (`src/lens.rs:180-186`). Errors with "the frame is blank or too small to contain the screen" if the frame is under 2 px on a side or its grey range (max - min over all channels) is under 8.
2. **Two rounds** (`src/lens.rs:187-192`). `measure_once` runs with the given lens, then again with the lens carrying the first round's λ, so edge points are gathered close to where they really are. The returned `rms_px_before` is the cost at the λ `measure` was given, evaluated on the second round's points (the same set `rms_px` is taken on), so the two are comparable.
3. **Screen quad** (`src/lens.rs:202`). `screen::detect(frame, 0.05, Some(lens))` finds the four corners. Its errors propagate.
4. **Edge extraction** (`src/lens.rs:203-221`). The frame is downscaled (Triangle filter) so its longest side is at most `MEASURE_SIZE` = 1024 (`:196`); the lens is scaled by the same factor. Then grayscale, Gaussian blur σ = 1.2, and Canny with high threshold `1.33 × median` clamped to 25..90 and low threshold 0.4 × high. Edge points are placed with sub-pixel precision (plan #602, item subpixel-impl): each kept Canny pixel moves across the edge to the peak of the Sobel gradient magnitude (`subpixel_offset`, at most ±0.5 px; see "Sub-pixel edges (plan #602)" below). Before that item they were whole Canny pixels. On `lens_am62p_01..05.jpg` with `IMX708_WIDE.at(4608, 2592, None)`, starting at -0.02, whole-pixel edges gave λ -0.0255, -0.0211, -0.0224, -0.0264, -0.0252; the sub-pixel edges of the code now give -0.0263, -0.0228, -0.0240, -0.0262, -0.0261 (host measurement).
5. **Assigning edge pixels to sides** (`src/lens.rs:222-250`). Each Canny pixel is undistorted with the lens (λ of this round) and compared to the four sides of the quad. It is kept for the nearest side if its parameter t along that side is within 0.08..0.92 (corners excluded) and its distance is under a band of max(4 px, 1.2 % of the longest side). The side is chosen at the whole pixel; the point stored is the sub-pixel one, in normalised camera coordinates, ((x + dx - cx)/f, (y + dy - cy)/f), i.e. still distorted.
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

**Status (plan #602):** constant -0.02 and its test: done (lambda-constant, merged). Board check on tailvision-01 and read-only check on tailvision-am62p: done, see "Board check of λ -0.02" at the end. `measure` edge-of-scan error, `rms_px_before` point set, explicit 5 % refusal: done in `src/lens.rs` (plans #601/#602). Sub-pixel edges: done (plan #602, subpixel-impl; see "Sub-pixel edges (plan #602)"). Re-check of detection on tailvision-02: not done.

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
2. Locate edges with sub-pixel precision, or at full resolution instead of the 1024-px copy (whole-pixel edges are the main error source, up to ±0.008 pose-dependent bias). **Done** for sub-pixel precision (plan #602, subpixel-impl); full resolution was not tried.
3. Report `rms_px_before` on the same point set as `rms_px`.
4. Make the "screen under about 5 % of the frame" refusal explicit.
5. A single λ fits this lens poorly beyond r/f ≈ 1 (tailvision-01: two-term fit halves the RMS). If far-field screens matter, consider a second term; do not fit the constant to the right-edge lines (-0.21), which may be bezel shape.

**For the screen-detection plans (#525, #493, #472):** after the constant changes, re-check detection on the units with it. tailvision-01 currently has stored λ = +0.11 and a camera lock; tailvision-02 returns `SYS_ION_ALLOC failed` until restarted with `S96tailvision.orig` disabled; tailvision-am62p's LCD is wholly inside the frame (corners above) and detects cleanly with a plain gradient on it.

## Handoff to #472

**Done in plan #602 (lambda-constant), host only, no device.** `IMX708_WIDE.lambda` is -0.02. `imx708_wide_lambda_matches_the_measured_lens` (LAMBDA_MEAS = -0.02, TOL = 0.003) is no longer `#[ignore]`d; at -0.0365 it failed with `IMX708_WIDE.lambda -0.0365 leaves 0.20 px off straight; measured -0.02 leaves 0.00 px` and now passes.

A `#[cfg(test)]` constant `lens::FIXTURE_LAMBDA = -0.0365` marks the λ the synthetic and tv02 fixtures were tuned under. The tests that failed at -0.02 now build their lens with `IMX708_WIDE.with_lambda(FIXTURE_LAMBDA)`; no assertion, tolerance or fixture file changed:

- `screen::tests::{detects_and_rectifies_through_a_wide_lens, finds_every_screen_in_a_wide_frame, finds_the_screen_in_a_rough_region}` (src/screen.rs)
- `screen::rig_tests::{tv02_corners_within_2px, tv02_finds_exactly_the_two_panels}` (the rig's default profile) and, through it, `screen::multi::candidates::tests::candidates_hold_both_tv02_panels`
- `lens::tests::measure_reports_the_starting_lambdas_error_as_before` (synthetic scene started from the fixture λ)
- `lens::tests::wide_profile_matches_the_datasheet_field_of_view` was rewritten as `wide_profile_gives_the_field_of_view_of_the_measured_lambda`: it asserts about 100.7° ± 0.5; the 102° datasheet figure no longer fixes λ.

What is left for #472: the tv02 fixtures and synthetic tests still live at -0.0365; re-tune them (or keep the pin) and re-check screen detection at -0.02 on the units. tailvision-02 not re-checked.

## Re-measure after the constant change (plan #601)

**Status: the fresh-frame run did not happen.** The numbers below are a host replay of the five committed frames of 2020-12-20 (`tests/fixtures/lens_am62p_01..05.jpg`), not fresh frames. They show that the new test reproduces the table above; they are not a new observation of the unit.

What was tried on tailvision-am62p (observation only, nothing installed or changed, no other unit touched): `GET /shot.jpg` from the task machine fails (`Could not resolve host: tailvision-am62p`, the tailnet name does not resolve there); through the leased `ssh pi@tailvision-am62p -- curl http://localhost/shot.jpg` the unit answers `401 unauthorized: set Authorization: Bearer <access key>`. The access key is a credential stored on the unit; it was not read or copied. The MCP `capture_debug raw=true` returns an image inside the tool reply and cannot be saved byte-exact as a file, and a lens-corrected or re-encoded frame would not be comparable. So no frame was fetched. To get one: give the item the access key (or a way to call `/shot.jpg` without it), then run

```sh
TAILVISION_LENS_FRAMES=<dir of fetched *.jpg> cargo test --release --bin tailvision measure_frames_in_env_dir -- --ignored --nocapture
```

The test (`lens::tests::measure_frames_in_env_dir`, `#[ignore]`d; skips with a message when the variable is unset) prints, for each frame and for a start at -0.0365 and at the current `IMX708_WIDE.lambda`: λ, `rms_px`, `rms_px_before`, `rms_px_uncorrected`, points or the error, and the straightness in px at -0.0365, at the current constant, at -0.02 and at the measured λ, over the second round's edge points (`edge_sides`, split out of `measure_quad_from`, no change of behaviour).

**Ran where:** frames from the repository; all computation on the host (release build). Nothing ran on tailvision-am62p except the two refused/failed fetch attempts above.

This table was taken before plan #602 changed the constant (then -0.0365), so "old" and "current" give identical rows; the -0.02 column is the proposed value, evaluated on the same points. Lens `IMX708_WIDE.at(4608, 2592, None)`, fit at 1024 px.

| frame | λ measured | points | rms_px @ -0.0365 | @ -0.02 | @ measured | uncorrected |
|---|---|---|---|---|---|---|
| lens_am62p_01 | -0.0260 | 1156 | 1.777 | 1.764 | 1.759 | 1.869 |
| lens_am62p_02 | -0.0211 | 1035 | 1.631 | 1.578 | 1.578 | 1.680 |
| lens_am62p_03 | -0.0231 | 1087 | 1.749 | 1.711 | 1.709 | 1.821 |
| lens_am62p_04 | -0.0266 | 1078 | 1.697 | 1.685 | 1.676 | 1.814 |
| lens_am62p_05 | -0.0252 | 1039 | 1.671 | 1.647 | 1.641 | 1.776 |
| **median** | **-0.0252** | | 1.697 | 1.685 | 1.676 | |

Same λ and RMS as the first table of this document. `rms_px_before` (same points as `rms_px`) is 1.783, 1.635, 1.749, 1.697, 1.669. Within TOL 0.003: -0.02 is within 0.003 of frames 02 (0.0011) and 03 (0.0031, just over); it is 0.0060, 0.0066, 0.0052 from 01, 04, 05, and 0.0052 from the median. So against these frames -0.02 is not within TOL of the per-frame fits (they lean to about -0.025); -0.0244 would be. This is the old data, so no conclusion about the unit's present state; the RMS gain of -0.02 over -0.0365 is 0.01–0.05 px, within the pose-dependent spread already documented. Proposal stays: the Handoff's -0.02 is fine as a cross-unit value; -0.025 is the better fit for this unit alone. The constant was not changed in that run; plan #602 set it to -0.02.

## Sub-pixel edges (plan #602)

(Item subpixel-edges. Host only, no device. It did not change `src/lens.rs`; item subpixel-impl landed it afterwards, see "Landed (subpixel-impl)" at the end of this section.) This tries the Handoff's suggestion 2. Each kept Canny pixel (x, y) moves to the vertex of the parabola through the Sobel gradient magnitude of the blurred grey image (the one `edge_sides` already builds) at the pixel and its two neighbours across the edge. The neighbours are taken along x or y, whichever |gx|, |gy| is larger (Devernay's method). The offset is clamped to ±0.5 px and is 0 when the three samples are not concave. The pixel is assigned to a side at its whole-pixel position as before, and only the stored point is refined. A second variant samples along the exact gradient direction (bilinear magnitude at p ± ĝ). It gives the same synthetic numbers and am62p λ within 0.0002 of the first.

**Synthetic frames** (`synthetic_scene` + `measure_known`; true λ ∈ {-0.08, -0.06, -0.0425, -0.0365, -0.03, -0.02, -0.0125, -0.005, 0.01, 0.03, 0.05, 0.07}; starts 0 and -0.02; 24 fits per scale). The table gives the error of the recovered λ against the true λ:

| scene | whole-pixel RMS / max | sub-pixel RMS / max |
|---|---|---|
| 960×720 | 0.00175 / 0.00442 | 0.00013 / 0.00033 |
| 1024×768 | 0.00164 / 0.00452 | 0.00008 / 0.00020 |
| 768×576 | 0.00250 / 0.00417 | 0.00013 / 0.00022 |

That is about 15× smaller. The pose-dependent bias of whole-pixel edges ("up to ±0.008" above; up to 0.0045 on these scenes) drops below 0.0004.

**am62p fixtures** (`lens_am62p_01..05.jpg`, `IMX708_WIDE.at(4608, 2592, None)`, `measure_frames_in_env_dir`, release build). Each cell is λ, with rms_px in brackets:

| start | edges | 01 | 02 | 03 | 04 | 05 | mean | SD | range |
|---|---|---|---|---|---|---|---|---|---|
| -0.02 | whole-pixel | -0.0255 (1.766) | -0.0211 (1.584) | -0.0224 (1.725) | -0.0264 (1.672) | -0.0252 (1.641) | -0.0241 | 0.0023 | 0.0053 |
| -0.02 | sub-pixel | -0.0263 (0.832) | -0.0228 (0.564) | -0.0240 (0.723) | -0.0262 (0.756) | -0.0261 (0.629) | -0.0251 | 0.0016 | 0.0035 |
| -0.0365 | whole-pixel | -0.0260 (1.765) | -0.0211 (1.579) | -0.0231 (1.709) | -0.0266 (1.676) | -0.0252 (1.640) | -0.0244 | 0.0023 | 0.0055 |
| -0.0365 | sub-pixel | -0.0264 (0.833) | -0.0227 (0.565) | -0.0240 (0.723) | -0.0260 (0.759) | -0.0269 (0.635) | -0.0252 | 0.0018 | 0.0042 |

Results: with sub-pixel edges the am62p λ is more repeatable (SD 0.0023 → 0.0016) and about 0.001 more barrel (mean -0.0241 → -0.0251). The edges are about 2.3× straighter (rms_px 1.58–1.77 → 0.56–0.83). Starting from the current constant -0.02, the straightness gain of the fitted λ over -0.02 is 0.005–0.022 px. On the same points, -0.0365 is 0.02–0.11 px worse than -0.02. This leaves the Handoff's -0.02 where it was: the unit alone still prefers about -0.025.

**Why it did not land.** With the refinement, 979 of the binary's 980 non-ignored tests pass (the other test targets are unaffected). `lens::tests::rms_values_are_in_pixels_and_ordered` fails: on its perfect synthetic scene (true λ -0.09) the edges now come out straight to 0.03 px RMS (`λ -0.0899: screen edges straight to 0.03 px RMS (2.08 px before, 2.62 px uncorrected; 2373 edge points)`), and the test asserts `rms_px ∈ 0.05..1.0`. That lower bound checks that the value is in pixels rather than in normalised units, which would be about 3e-5. A correct sub-pixel refinement always goes below it on an ideal edge, so the failure is the bound, not a defect. The item had to keep every existing test unchanged ("do not force it"), so the code stays at whole pixels. To land the refinement, a follow-up lowers that bound, for example to 0.005, which still tells pixels from normalised units by more than 100×. It then applies the refinement above in `edge_sides` and adds a test along the lines of "RMS of (λ − true λ) over the synthetic set above < 0.0006" (whole-pixel 0.0016–0.0025, sub-pixel ≤ 0.00013). The refinement only needs a 3×3 Sobel at three pixels per kept edge point, with no extra image buffers.

### Landed (subpixel-impl)

(Item subpixel-impl of plan #602. **Host measurement only, not run on a board**; no device was used.) `edge_sides` now applies the first variant above (`subpixel_offset` in `src/lens.rs`): Sobel magnitude of the blurred grey 1024-px image at the kept Canny pixel and its two neighbours along x or y (whichever of |gx|, |gy| is larger), parabola vertex, clamped to ±0.5 px, no offset when the three samples do not peak or the pixel is within 2 px of the border. The side is still chosen at the whole pixel. `edge_sides_at(.., EdgeAt::Pixel)` keeps the old placement for tests.

Tests: new `subpixel_edges_are_straighter_than_whole_pixels_on_an_antialiased_screen` (a panel tilted 2°, sides at fractional offsets, rendered with area-coverage antialiasing, λ 0). It failed first with the refinement stubbed out (0.295 px both ways); with it, whole pixels leave 0.295 px RMS and sub-pixel edges 0.009 px, λ 0.00018 → 0.00000. The floor of `rms_values_are_in_pixels_and_ordered` went from 0.05 to 0.005 px (that scene now gives 0.03 px; normalised units would be about 3e-5). No other test assertion changed.

am62p fixtures, `measure_frames_in_env_dir` (release, `TAILVISION_LENS_FRAMES` = `tests/fixtures/lens_am62p_0*.jpg`), `IMX708_WIDE.at(4608, 2592, None)`, start -0.02 (the current constant). Each cell is λ / rms_px / rms_px_before; before = whole pixels (the code at 53c9208), after = this item:

| fixture | before λ | before rms_px | before rms_px_before | after λ | after rms_px | after rms_px_before | points before → after |
|---|---|---|---|---|---|---|---|
| lens_am62p_01 | -0.0255 | 1.766 | 1.771 | -0.0263 | 0.832 | 0.846 | 1153 → 1171 |
| lens_am62p_02 | -0.0211 | 1.584 | 1.584 | -0.0228 | 0.564 | 0.569 | 1032 → 1038 |
| lens_am62p_03 | -0.0224 | 1.725 | 1.727 | -0.0240 | 0.723 | 0.731 | 1094 → 1089 |
| lens_am62p_04 | -0.0264 | 1.672 | 1.681 | -0.0262 | 0.756 | 0.774 | 1075 → 1093 |
| lens_am62p_05 | -0.0252 | 1.641 | 1.647 | -0.0261 | 0.629 | 0.651 | 1036 → 1041 |
| mean (SD) | -0.0241 (0.0023) | | | -0.0251 (0.0016) | | | |

From the old start -0.0365 the after-λ are -0.0264, -0.0227, -0.0240, -0.0260, -0.0269 (rms_px 0.833, 0.565, 0.723, 0.759, 0.635), before -0.0260, -0.0211, -0.0231, -0.0266, -0.0252. These are the same numbers the subpixel-edges trial reported, to the last digit. The edges are 2.1–2.8× straighter, the five frames agree more closely (SD 0.0023 → 0.0016), and the mean moves 0.001 more barrel, inside the expected -0.0246 ± 0.002. rms_px is 0.56–0.83, lower than the 0.9–1.2 px the plan expected (the trial's table already showed 0.56–0.83). The tv01 fixtures were not part of any assertion (they do not measure under any method tried).

## Board check of λ -0.02 (plan #602)

(Item tv01-board.) The constant is `IMX708_WIDE.lambda = -0.02` at integration tip d697478.

### tailvision-01 (exclusive flash lease)

What ran:

* Host: `cargo build --release --target riscv64gc-unknown-linux-musl`, sha256 `afa3be4ab45495d0beb6a61314b2484bb6b72460e45cd718f1471542406a7124` (5 881 936 bytes).
* Unit: `/etc/init.d/S96tailvision` starts `/usr/bin/tailvision` (`tailvision --version` prints `tailvision 0.1.0`, which does not tell builds apart). The binary found there was sha256 `94a714e650ec5a8aee823893a9595d046c7b236b0f24ff07fcfd9de21097c6da` (5 879 856 bytes, Dec 24 14:25).
* `.orig`: `/usr/bin/tailvision.orig` already existed (sha256 `8086f4f3…8cf`, 6 482 488 bytes, Jan 1 1970, an old image binary) and was **kept as it was**. The binary found on the unit was additionally saved as `/usr/bin/tailvision.pre602` (same hash as above) for a restore. Other older copies (`.pre-level1`, `.pre506`, `.pre591`, `.prev`, `.prev.orig`) were left alone.
* The new binary was copied over `/usr/bin/tailvision` (via a temporary name and `mv`) and `/etc/init.d/S96tailvision restart` run. Process up (pid 4026 after 12 s); no restart loop; the log (`/var/log/messages`; `logread` does not exist on this image) shows MCP clients initialising and a normal screenshot. It also shows one `[VI-ERR] CVI_VI_GetChnFrame ioctl failed` line from the capture helper at the first capture, after which the capture worked (capture_ms 4177).

Stored `lens_lambda`: **none.** `/var/lib/tailvision/config.json` (68 bytes, Dec 21 07:37) holds only `mcp_key` (not copied here). The +0.11 and `camera_lock` that this document records from an earlier read are no longer in the file, so someone has cleared them since. The file was not edited. Because nothing is stored, the profile constant (-0.02) is the lens the unit now uses; this is the first time the new default is exercised on this unit. `take_screenshot` reports "corrected for the Camera Module 3 Wide lens" without a λ.

Results (the unit sees no screen; it is aimed a few cm from things, closer than the lens focuses):

| Check | Result |
|---|---|
| install and restart | PASS |
| `GET /shot.jpg` | PASS: 200-equivalent (wget rc 0), 2 067 893 bytes, about 5 s. Needs the key as `Authorization: Bearer`; without it the server answers 401. Run from the unit itself (the tailnet name is not routable from the build machine). |
| `GET /debug.jpg` | PASS: rc 0, 1 773 765 bytes, about 12 s |
| MCP `take_screenshot` | PASS (it works), but detection returned a **false quad**: `screen 1363x1291 from a 2304x1296 CSI? frame corrected for the Camera Module 3 Wide lens; corners (Auto) TL=(4.8,0.0) TR=(1368.0,14.4) BR=(1353.6,1284.3) BL=(0.0,1291.2); fills 58% of the frame`. The image is sensor noise on a dark scene. |

Detection re-check at λ -0.02 on this unit: no screen exists, so the answer is a false quad that fills 58 % of the frame (no error). This is not a regression that can be attributed to λ: no pre-change run of this item exists (see the tv01-baseline item for that). `capture_debug`, `calibrate_camera` and the other MCP tools were not called.

State left: the new binary (sha256 `afa3be4a…7124`) is installed and running, with `tailvision.orig` present. The change was merged before this item ran, so `.orig` was not put back. To revert: `cp -p /usr/bin/tailvision.pre602 /usr/bin/tailvision && /etc/init.d/S96tailvision restart`.

### tailvision-am62p (shared, read-only)

Only `take_screenshot` and `/shot.jpg` were used (item am62p-readonly); nothing was installed and `calibrate_camera` was not called. Its handoff table is not reproduced here; its findings:

* The unit (Auto, no region) reports fill 23 % with TL=(1381,831), against about (1475,885) for the host's detection at λ -0.02 on the same frames. The unit runs its own, older binary (older λ), so it was never run with -0.02. A fresh calibrate or install is plan #601 track A's.
* The region `[1300,950,4050,2592]` cuts about 70 px off the LCD's top (the screen starts near y=880); use y0 ≤ 850.
* The unit's region reply gave inconsistent corners and a dark crop (a live-unit issue).
* Host detection and `measure` succeeded on 3 of 3 frames at both λ.

### Not run

* tailvision-02: not used and not re-checked (four open items wait on it).
* Nothing installed on tailvision-am62p; no `calibrate_camera` anywhere; `config.json` not edited.

## tailvision-am62p fresh-frame fetch (item lens-am62p-fetch, plan #601)

**Status: no usable frame; no fresh table.** Host commit 9545f0b. Observation only: nothing was installed and no setting was changed on tailvision-am62p; no tap, swipe or key was sent, `calibrate_camera` was not called, no other unit was touched.

What was tried, on 2026-12-25 21:05–21:07 UTC, through the leased unit's MCP server `tailvision-am62p` and one read-only ssh login:

| Tried | Result |
| --- | --- |
| MCP `list_formats` | works; `imx708_wide`, 4608×2592 full-sensor mode |
| MCP `take_screenshot screen=2` | returns a 1330×563 JPEG of one screen, perspective-corrected and "corrected for the Camera Module 3 Wide lens". The lens distortion that `measure` has to find is removed in it, so it cannot be measured; the screen fills 6 % of the frame |
| MCP `capture_debug raw=true` | returns a 4608×2592 JPEG (935988 bytes, saved by the tool host as `…/tool-results/mcp-tailvision-am62p-blob-…jpg`, not committed) with the detected outlines, corner dots and screen numbers drawn on it, so edge extraction would fit the overlay rather than the LCD edge; the reply also says "corrected for the Camera Module 3 Wide lens". The rig now shows three screens (a Slint "Shader Effects" page on the AM62P LCD, busy content, not the plain gradient of the 2020-12-20 frames); the chosen outline is 5 % of the frame, at the `measure` refusal limit |
| `ssh pi@tailvision-am62p -- curl http://localhost/shot.jpg` | HTTP 401 (access key required; the key is a credential on the unit and was not read) |

No tool offers the unmodified `/shot.jpg`, so there are no fresh frames to measure and no `measure` or straightness numbers were run at -0.0365 or -0.02 for this item. The table of the earlier replay (host replay of the committed `lens_am62p_01..05.jpg`) above stays the only am62p measurement. To finish: give the item the `/shot.jpg` access key, or a way to fetch a frame without it, or an MCP option that returns the raw frame without overlay and without lens correction. Then run `TAILVISION_LENS_FRAMES=<dir> cargo test --release --bin tailvision measure_frames_in_env_dir -- --ignored --nocapture` as described in the re-measure section.

## Edge-of-scan guard: failing-first evidence (item edge-guard-evidence, plan #601)

Commit 5796f39 added the `lens::measure` edge-of-scan guard and its test together, so `git log` cannot show the test failing first. This note reproduces it on the host (no device involved), on tip 918b3f5.

Test: `lens::tests::measure_refuses_a_lambda_at_the_edge_of_the_scan`. The guard is the `if is_at_scan_edge(lambda) { bail!(…) }` block in `measure`.

Without the guard (scratch worktree under `$TMPDIR`, removed afterwards):

```
git worktree add --detach $TMPDIR/wt HEAD
cd $TMPDIR/wt && sed -i '245,249d' src/lens.rs     # only the guard block
CARGO_TARGET_DIR=$TMPDIR/tgt cargo test --bin tailvision lens::
```

```
---- lens::tests::measure_refuses_a_lambda_at_the_edge_of_the_scan stdout ----
thread 'lens::tests::measure_refuses_a_lambda_at_the_edge_of_the_scan' panicked at src/lens.rs:1461:81:
called `Result::unwrap_err()` on an `Ok` value: Measurement { lambda: 0.10999977, rms_px: 1.8275616, rms_px_before: 5.1131144, rms_px_uncorrected: 4.5494, points: 1685 }

test result: FAILED. 56 passed; 1 failed; 1 ignored; 0 measured; 1332 filtered out; finished in 100.11s
```

Without the guard, `measure` returns the scan-limit λ 0.11 as a result, which is how tailvision-01 got +0.11 stored.

With the guard (the tip, `cargo test --bin tailvision lens::`):

```
test lens::tests::measure_refuses_a_lambda_at_the_edge_of_the_scan ... ok
test result: ok. 57 passed; 0 failed; 1 ignored; 0 measured; 1332 filtered out; finished in 104.95s
```

Caveat: when reusing one `CARGO_TARGET_DIR` between the scratch worktree and the checkout, `touch src/lens.rs` before the second run. Cargo goes by mtime, and the first attempt on the tip reused the guard-less build and wrongly failed.

## tailvision-am62p raw-frame run (item am62p-raw-frames, plan #601)

**Status: 5 fresh raw 4608×2592 frames fetched read-only. None of them gives a usable λ.** `lens::measure` refuses frames 01–04 at the edge of the scan. On frame 05 it returns λ ≈ -0.0025, but on a quad whose bottom side lies on the frame border, so that is not a measurement either. The `/shot.jpg` route the item asked for could not be used read-only (below). The frames came from MCP `take_screenshot raw=true` instead, which in this source returns the same capture `/shot.jpg` returns. Host commit 0989d47; constant `IMX708_WIDE.lambda` = -0.02.

**Ran where:** the frames were fetched on tailvision-am62p (its camera, through its own MCP server). Everything else ran on the host (task machine, release build). **Nothing was installed or changed on the unit:** no file written (the planned fetch dir under `~pi` was never needed, so nothing had to be removed), no config change, no restart, no `calibrate_camera`, no tap, swipe or key. **The access key was never read, used or copied** (it is root-only, see below). No other unit was touched.

### Why `/shot.jpg` was not used

Read-only look over `ssh pi@tailvision-am62p` on 2026-12-26 18:28 UTC:

* `systemctl cat tailvision`: `ExecStart=/usr/local/bin/tailvision --device /dev/video0`, no key on the command line. `StateDirectory=tailvision`, and the unit file's comment says "the access key lives in StateDirectory".
* `/var/lib/tailvision/config.json` is `-rw------- root root` (96 bytes). `pi` cannot read it, and `sudo -n` answers "a password is required". No password was tried, and nothing was changed to make the file readable.
* The boot-partition status file (`--status-file`, `supervisor.rs::write_status`) holds no key.

So `curl -H "Authorization: Bearer …" http://localhost/shot.jpg` on the unit was not possible without changing the unit, and it was not attempted. (Without the key the server answers 401; see "tailvision-am62p fresh-frame fetch" above.)

### The route used: MCP `take_screenshot raw=true`

In this source, `take_screenshot` with `raw=true` (`src/main.rs`, the `if p.raw` branch) calls `camera.shoot(request(width, height, skip_frames, quality))`. That is the same `camera.shoot` that `GET /shot.jpg` (`shot_jpg`) calls. It returns the camera JPEG as captured, with no lens correction, no perspective warp and no overlay. Not the same as earlier attempts: `capture_debug raw=true` draws outlines and corrects the lens, and `take_screenshot screen=N` rectifies. The unit runs its own, older binary, so this is read from the source, not verified on the binary. The unit's reply to each call was `raw 4608x2592 CSI? frame, <n> bytes JPEG, 0 frames skipped`, with no "corrected for the lens" note. The tool host saved each image as a file whose size equals the byte count in that reply, so the files are the JPEGs the server sent. Defaults were used: largest size, 10 skipped frames requested, quality 85. The JPEGs are under `$TMPDIR/am62p-frames` on the task machine, not committed.

| frame | fetched (UTC, 2026-12-26) | size | bytes | sha256 | what the camera saw |
|---|---|---|---|---|---|
| f01 | 18:29:04 | 4608×2592 | 827 844 | `9bf6b92f91b8eba41694349a7f9933d09a71032e3bdde0774243f3bcf33d4f05` | LCD on a Slint page with a Mapbox GL map ("55 fps"), room lit |
| f02 | 18:30:26 | 4608×2592 | 799 368 | `4f70f4270d13f66a7ecfd51e68284a35b9ee518b8e8e43719e110e4b101d071f` | same page, map moved ("60 fps") |
| f03 | 18:31:41 | 4608×2592 | 966 558 | `e02001c6a32efd8707d9e465961ca4bbabb035513991c672e05539c36cd44484` | LCD dark (off or black), reflections on the glass, a hand at the left edge of the frame |
| f04 | 18:32:55 | 4608×2592 | 732 867 | `a5d8645cb6f1f1e4c0e949bcf408066a54d257377db519c8f4e95bfa49ef213f` | Slint/Mapbox page again |
| f05 | 18:34:09 | 4608×2592 | 851 767 | `204db06f950a6692fd016d75f0953285f4a6b23aa4f438c083308f4e82352dce` | Torizon boot splash (the board was rebooting), room lights off |

The frames are 74–82 s apart. Someone else was using verdin-am62p meanwhile: it went dark, then rebooted. This item sent it nothing.

Framing: the camera does not look at the rig the earlier am62p sections describe (no three screens; the LCD was not at 5–6 %). One LCD sits in the lower centre, and its **lower edge is below the frame**: the panel's bottom corners lie at or beyond y = 2592. Detected quads at the measure's start lens covered 11.9 %, 14.7 %, 21.3 %, 48.4 % (a wrong quad) and 18.5 % of the frame (f01…f05). So the small-screen refusal did not fire, but no frame contains the whole LCD outline.

### Results (host)

`TAILVISION_LENS_FRAMES=$TMPDIR/am62p-frames cargo test --release --bin tailvision measure_frames_in_env_dir -- --ignored --nocapture`, lens `IMX708_WIDE.at(4608, 2592, None)` with the start λ given. `rms_px_before` is on the same points as `rms_px`. The refusal text for f01–f04 is, with only the RMS differing: "λ 0.1050 is at the edge of the search range [-0.3, 0.1] (… px RMS), so it is the limit of the scan, not a measurement; the lens is outside what can be fitted or the screen edges are not straight (UI, bezel, wrong quad)".

| frame | start -0.0365: λ / rms_px / rms_px_before | start -0.02: λ / rms_px / rms_px_before |
|---|---|---|
| f01 | refused, edge of scan (26.19 px RMS at 0.105) | refused, edge of scan (17.74 px) |
| f02 | refused, edge of scan (30.55 px) | refused, edge of scan (27.47 px) |
| f03 | refused, edge of scan (16.38 px) | refused, edge of scan (15.74 px) |
| f04 | refused, edge of scan (29.17 px) | refused, edge of scan (19.16 px) |
| f05 | -0.0025 / 0.405 / 0.644 (1038 pts) | -0.0024 / 0.707 / 0.748 (973 pts) |

The test also prints straightness on f05's second-round points (λ -0.0025): 0.645 px at -0.0365, 0.480 px at -0.02, 0.405 px at the measured λ.

Straightness on the detected outline, for every frame including the refused ones. This ran from a scratch `#[ignore]`d test in a throw-away worktree under `$TMPDIR`, removed afterwards and not committed. It calls `screen::detect(frame, 0.05, lens)` and `edge_sides` with the lens at the start λ (one point set per row), then `straightness` × f at the fixed λ. It also gives the unguarded argmin of `search_lambda`. No threshold was changed.

| frame | points gathered at | quad fill | points per side | straightness px @ -0.0365 | @ -0.02 | @ -0.0244 | @ 0 | argmin λ (px) |
|---|---|---|---|---|---|---|---|---|
| f01 | -0.0365 | 14.2 % | 506/198/274/385 | 27.130 | 27.006 | 27.038 | 26.861 | 0.1050 (26.192) |
| f01 | -0.02 | 11.9 % | 456/205/266/239 | 18.184 | 18.118 | 18.135 | 18.044 | 0.1050 (17.739) |
| f02 | -0.0365 | 41.6 % | 640/278/862/705 | 33.249 | 32.714 | 32.850 | 32.152 | 0.1050 (30.549) |
| f02 | -0.02 | 14.7 % | 652/249/552/397 | 29.514 | 29.247 | 29.317 | 28.933 | 0.1050 (27.471) |
| f03 | -0.0365 | 20.5 % | 502/272/218 (3 sides) | 17.188 | 17.081 | 17.109 | 16.956 | 0.1050 (16.379) |
| f03 | -0.02 | 21.3 % | 472/270/217 (3 sides) | 16.548 | 16.440 | 16.469 | 16.314 | 0.1050 (15.736) |
| f04 | -0.0365 | 37.4 % | 571/239/595/803 | 31.784 | 31.339 | 31.454 | 30.853 | 0.1050 (29.170) |
| f04 | -0.02 | 48.4 % | 453/345/542/484 | 27.721 | 27.273 | 27.383 | 26.852 | 0.0683 (26.279) |
| f05 | -0.0365 | 18.0 % | 401/252/264/205 | 0.757 | 0.510 | 0.567 | 0.414 | -0.0042 (0.406) |
| f05 | -0.02 | 18.5 % | 400/250/226/205 | 0.688 | 0.490 | 0.535 | 0.411 | -0.0036 (0.407) |

Reading the numbers:

* **f01–f04: the outline is not the LCD.** Each quad has a corner at the frame's bottom (y 2560–2582 of 2592), and f02/f04 at -0.0365 also have one at y = 0. 16–33 px RMS means the points do not lie on straight lines: map content, the bezel and the frame border are mixed in. The differences between λ values (≤ 1.1 px) are noise on a wrong outline and say nothing about the lens. f03's LCD was dark.
* **f05: straight edges, wrong geometry.** The lit boot splash gives clean edges (0.41–0.76 px), but the bottom-right corner sits on the frame border (y 2576–2582). The "bottom" side therefore follows the image border for part of its length, and that line is straight in the image whatever the lens does. That pulls the fit towards λ = 0, which is what it returns (-0.0024…-0.0042). So the λ ≈ -0.003 and the ordering @0 < @-0.02 < @-0.0244 < @-0.0365 on this frame come from the cut-off outline, not from the lens. Do not use it as evidence against -0.02 or -0.0244.
* No frame of this run says anything about -0.0365 against -0.02 against -0.0244. The only am62p measurements remain the committed `lens_am62p_01..05.jpg` (sub-pixel: mean -0.0251).

### To get a usable fresh am62p measurement

The camera has to see the **whole** LCD with margin on every side: move the camera back, or tilt it so the panel's bottom edge is in view. The LCD should show a plain, bright, static image (the gradient of 2026-12-20), and the board must be idle (not rebooting, not blanking). Then repeat the 5 × `take_screenshot raw=true` fetch (or `/shot.jpg` by someone who may read the key) and the two commands above. All of this needs a person at the rig or the board's owner; none of it can be done read-only from here.
