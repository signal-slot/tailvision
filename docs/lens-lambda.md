# Lens distortion λ of the Camera Module 3 Wide

Status: skeleton. Every placeholder is marked `TODO(lens-doc)`; no measured number or conclusion is recorded yet.

## Context

`src/lens.rs` corrects barrel distortion with the one-parameter division model ρu = ρd / (1 + λ ρd²) (`src/lens.rs:1-9`). The default for the Camera Module 3 Wide is `IMX708_WIDE` with λ = -0.0365 (`src/lens.rs:34-38`). The comment on it reads:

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
2. **Two rounds** (`src/lens.rs:187-192`). `measure_once` runs with the given lens, then again with the lens carrying the first round's λ, so edge points are gathered close to where they really are. The returned `rms_px_before` comes from the first round, the rest from the second.
3. **Screen quad** (`src/lens.rs:202`). `screen::detect(frame, 0.05, Some(lens))` finds the four corners. Its errors propagate.
4. **Edge extraction** (`src/lens.rs:203-221`). The frame is downscaled (Triangle filter) so its longest side is at most `MEASURE_SIZE` = 1024 (`:196`); the lens is scaled by the same factor. Then grayscale, Gaussian blur σ = 1.2, and Canny with high threshold `1.33 × median` clamped to 25..90 and low threshold 0.4 × high.
5. **Assigning edge pixels to sides** (`src/lens.rs:222-250`). Each Canny pixel is undistorted with the lens (λ of this round) and compared to the four sides of the quad. It is kept for the nearest side if its parameter t along that side is within 0.08..0.92 (corners excluded) and its distance is under a band of max(4 px, 1.2 % of the longest side). Kept points are stored in normalised camera coordinates, ((x - cx)/f, (y - cy)/f), i.e. still distorted.
6. **Lines kept** (`src/lens.rs:252-274`). Per side, `trim_outliers` (`:340`) drops points whose residual from the total-least-squares line under the starting λ exceeds max(3 × median |residual|, 1/f). Sides with fewer than `MIN_POINTS` = 30 are discarded (`:198`). Fewer than `MIN_SIDES` = 3 remaining sides is an error ("found clear edge points on only N of the screen's sides..."). If the farthest point is under 0.6 focal lengths from the axis the fit is refused ("the screen is too small in the frame...").
7. **Objective** (`src/lens.rs:359-371`, `:316-338`). For a candidate λ every kept point is undistorted (`undistort_normalised`, `:311`), each side gets a total-least-squares line (`line_fit`: major axis of the scatter, residual = signed perpendicular distance), and the cost is the RMS of all residuals over all sides.
8. **Search** (`src/lens.rs:276-298`). Coarse grid over λ ∈ [-0.30, 0.10] in steps of 0.005, starting from the best of the incoming λ and the grid; then golden-section search (24 iterations) in ±0.005 around the best grid point; λ is the interval midpoint. The cost is not guaranteed unimodal, so the grid minimum is what is refined.
9. **Reported residuals** (`src/lens.rs:150-161`, `:299-307`). Cost × `lens.f` gives camera pixels: `rms_px` at the measured λ, `rms_px_before` at the λ the fit started from, `rms_px_uncorrected` at λ = 0; `points` is the total number of kept edge points.

Failure modes: blank/tiny frame; `screen::detect` failing or finding a wrong quad; fewer than 3 sides with ≥ 30 points; screen too small in frame (reach < 0.6); a scene without straight edges or with UI/bezel edges that survive trimming. λ is also confined to the search range [-0.30, 0.10] and depends on the lens normalisation (see below).

### Straightness RMS

In this document **straightness RMS** is the residual the plumb-line fit gives for a fixed λ: the RMS distance, in camera pixels, of the screen's edge points from their best-fit straight lines after undistortion with that λ (`straightness`, `src/lens.rs:360`, times `lens.f`). It is reported at the default λ = -0.0365 and at the measured λ. The first is `Measurement::rms_px_before` when the fit is started from the default lens; the second is `rms_px`.

### λ normalisation

TODO(lens-doc): how a λ measured on a frame of a given size and crop (`Profile::at`, `src/lens.rs:62`) converts to the `IMX708_WIDE` constant.

## Access rules

The units were used only with shared, read-only access: frames from `/shot.jpg` or `take_screenshot` on the unit's MCP server. There was no flash lease, no install, no restart and no config change. `calibrate_camera` was never called, because it locks focus, exposure and white balance and stores `lens_lambda` in the unit's config.

## Results

Columns: frame | resolution | edges used | λ measured | spread | straightness RMS @ -0.0365 | straightness RMS @ measured | notes.

### tailvision-am62p

Pi camera seeing the AM62P LCD at about 29 % of the frame.

Steps run / not run: TODO(lens-doc)

| frame | resolution | edges used | λ measured | spread | straightness RMS @ -0.0365 | straightness RMS @ measured | notes |
|---|---|---|---|---|---|---|---|
| TODO(lens-doc) | | | | | | | |

### tailvision-01

Not aimed at a screen; uses whatever straight edges its view has.

Steps run / not run: TODO(lens-doc)

| frame | resolution | edges used | λ measured | spread | straightness RMS @ -0.0365 | straightness RMS @ measured | notes |
|---|---|---|---|---|---|---|---|
| TODO(lens-doc) | | | | | | | |

### tailvision-02

Two small screens; weak cross-check only.

Steps run / not run: TODO(lens-doc)

| frame | resolution | edges used | λ measured | spread | straightness RMS @ -0.0365 | straightness RMS @ measured | notes |
|---|---|---|---|---|---|---|---|
| TODO(lens-doc) | | | | | | | |

### Baseline from committed fixtures

TODO(lens-doc)

### Fit accuracy on synthetic frames

TODO(lens-doc)

## Conclusion

TODO(lens-doc)
