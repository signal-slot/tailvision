# Peak heap of the debug/warp path (one 2304x1296 frame)

Item b-profile of plan #597, on handoff 1 of `docs/lichee-load-rss.md`. On the
LicheeRV Nano, every `/debug.jpg`, MCP `capture_debug` or `take_screenshot`
raises tailvision's RSS from about 3 to about 33 MB, and MemAvailable falls
from about 53 to 18 MB. This note measures the heap that one 2304x1296 frame
needs on that path, stage by stage. It names the buffers alive at the peak and
lists the reductions that b-reduce (src/pipeline.rs, src/main.rs) and #472
(src/screen*) can make. Item b-reduce made the pipeline.rs ones; its result
is in [After b-reduce](#after-b-reduce-host-peak-before-and-after).

**Host only so far.** Every figure below comes from the test binary on the
x86_64 host (2026-12-24, debug profile): b-profile first measured at tip
8a09a86 and re-run unchanged at 3a4b538, b-reduce on top of eec99cf. After
b-reduce was carried onto f2213e5 the bound test gave the same peaks, JPEG
hashes and corners, both before and after the fix. Nothing ran on a board.
The before/after RSS on tailvision-02 is item b-board.

## After b-reduce: host peak before and after

| path, frame | before | after | saved | peak stage after |
|---|---:|---:|---:|---|
| take_debug, tv02_01 | 18 964 640 B (18.09 MiB) | 13 623 712 B (12.99 MiB) | 5 340 928 B (28 %) | `screen::detect` in resolve_corners |
| take_screen, tv02_01 | 14 672 128 B (13.99 MiB) | 13 623 552 B (12.99 MiB) | 1 048 576 B (7 %) | `screen::detect` in resolve_corners |
| take_debug, scene05, screen=1 | 18 440 352 B (17.59 MiB) | 11 938 752 B (11.39 MiB) | 6 501 600 B (35 %) | `detect_all` |
| take_screen, scene05, screen=1 | 12 463 040 B (11.89 MiB) | 11 938 752 B (11.39 MiB) | 524 288 B (4 %) | `detect_all` |

These are the peaks of the real `pipeline::debug_from_shot` and
`pipeline::screen_from_shot` (take_debug and take_screen after
`capture::take_shot`), measured by `real_path_peak_is_bounded` in
tests/debug_peak_alloc.rs. On scene05 the single pick lies partly outside the
frame and `fit_to_frame` refuses it, so that frame runs with screen=1, which
uses `detect_all` instead of `detect`.

What changed (src/pipeline.rs only):

1. **Camera JPEG freed after decoding** (`decode_shot`, both paths). The
   `Shot` is taken apart, its fourcc and sensor crop are kept and the JPEG
   is dropped right after `decode_jpeg`. Saves the `Shot.jpeg` capacity at
   every later stage: 1 048 576 B for tv02_01 here, 2-4 MiB on the board
   (candidate 1).
2. **Lens correction in the camera frame's own buffer**
   (`undistort_in_place`, take_debug; candidate 2b in a simpler form than
   planned). Each output row is computed into a small ring of pending rows
   and copied over camera row y only once no later output row samples camera
   row y or anything above it. Which rows a row samples follows from
   `Lens::distort`, which is monotonic in (x - cx)² along a row, so the
   lowest sampled row is found exactly from every 16th column plus a
   neighbourhood. For the IMX708 wide lens at 2304x1296 the ring is 24 rows
   (165 888 B) plus 10 376 B of row bounds: the stage now needs 176 424 B
   on top of the frame instead of a second 8 957 952 B frame. The sampling
   repeats imageproc 0.27's `warp_with` (bilinear, black border) with the
   same f32 operations, so the image is the same to the bit. Unit tests in
   pipeline.rs compare it byte for byte with `Lens::undistort_image` at
   2304x1296 (λ -0.0365 and -0.02) and for λ from -0.30 to 0.10 (and NaN),
   five sensor crops (centre, off-centre, optical centre outside the frame)
   and sizes down to 1x1. On the host (release build) it takes the same time
   as `undistort_image`: 116-123 ms against 116-119 ms per 2304x1296 frame.
3. **Frame and outputs dropped as soon as they are done** (candidate 3):
   take_screen drops the camera frame after `rectify` and the warp output
   after `encode_jpeg`; take_debug drops the annotated frame after
   `encode_jpeg`. This lowers no peak today. It keeps the frames out of the
   way if a later stage grows.

Release binaries (fat LTO, stripped): arm-unknown-linux-musleabihf
6 232 032 -> 6 236 576 B (+4 544), riscv64gc-unknown-linux-musl
5 854 696 -> 5 856 992 B (+2 296), eec99cf against a33cf03.

Output is unchanged. For each of the four runs above, the output JPEG (size
and FNV-1a hash) and the corners are the same before and after the change:

| path, frame | output | JPEG bytes | FNV-1a | TL corner |
|---|---|---:|---|---|
| take_debug, tv02_01 | 2304x1296 | 620 467 | 6edc2b6a54dc01d2 | (705.2695, 58.27847) |
| take_screen, tv02_01 | 541x462 | 57 295 | 798c0d713d4f8bc5 | (705.2695, 58.27847) |
| take_debug, scene05 | 2304x1296 | 262 283 | 0ebbed67675028d9 | (300.84845, 571.47455) |
| take_screen, scene05 | 717x653 | 31 096 | d700b5cf901ece2f | (300.84845, 571.47455) |

The bound, `PATH_BOUND = FRAME_BYTES + 5 MiB = 14 200 832 B` (13.54 MiB),
went in first as a failing test (commit 2bb74a9, after the refactor 99e3561
that made the post-capture part callable). At that commit three of the four
runs were above it:

```
take_debug, tv02_01.jpg, screen None: peak 18964640 B (18.09 MiB), bound 14200832 B
take_screen, tv02_01.jpg, screen None: peak 14672128 B (13.99 MiB), bound 14200832 B
take_debug, scene05_three_screens_lit.jpg, screen Some(1): peak 18440352 B (17.59 MiB), bound 14200832 B
take_screen, scene05_three_screens_lit.jpg, screen Some(1): peak 12463040 B (11.89 MiB), bound 14200832 B
peak above the bound of 14200832 B (one frame + 5 MiB): ["take_debug tv02_01.jpg: 18964640 B", "take_screen tv02_01.jpg: 14672128 B", "take_debug scene05_three_screens_lit.jpg: 18440352 B"]
test result: FAILED. 0 passed; 1 failed
```

The fix (commit 2e9e9ca) brings all four under it, with 577 120 B of headroom
on tv02_01. Two full frames at once, or the camera JPEG kept next to
detection, no longer fit under it.

Per-stage, after b-reduce (the replayed stages of the tables below, now in
the new order; MiB):

| stage | take_debug tv02_01 before / peak / after | take_screen tv02_01 before / peak / after |
|---|---|---|
| camera JPEG | 0.00 / 1.00 / 1.00 | 0.00 / 1.00 / 1.00 |
| decode_jpeg -> frame | 1.00 / 10.58 / 9.54 | 1.00 / 10.58 / 9.54 |
| drop camera JPEG | 9.54 / 9.54 / 8.54 | 9.54 / 9.54 / 8.54 |
| detect_all | 8.54 / 11.39 / 8.54 | |
| resolve_corners (detect) | 8.54 / **12.99** / 8.54 | 8.54 / **12.99** / 8.54 |
| undistort_in_place | 8.54 / 8.71 / 8.54 | |
| rectify -> warp output | | 8.54 / 9.26 / 9.26 |
| drop(frame) | | 9.26 / 9.26 / 0.72 |
| annotate_owned | 8.54 / 8.54 / 8.54 | |
| encode_jpeg | 8.54 / 9.36 / 9.26 | 0.72 / 0.80 / 0.77 |
| drop(out) | 9.26 / 9.26 / 0.71 | 0.77 / 0.77 / 0.06 |
| image_result (base64) | 0.71 / 1.50 / 1.50 | 0.06 / 0.13 / 0.13 |
| serialize reply (serde_json) | 1.50 / 3.08 / 3.08 | 0.13 / 0.28 / 0.28 |

`decode_jpeg` (10.58 MiB: frame plus the camera JPEG plus the decoder's own
copy of it) is now the second-highest point. On scene05 without a screen
number the replayed `detect` reaches 14 012 672 B (13.36 MiB), 188 160 B under
the bound; the bound test runs that frame with screen=1 (see above).

Both paths now peak inside src/screen* (`screen::detect`, or `detect_all`
with a screen number), which is #472's: see
[Handoff for #472](#handoff-for-472-srcscreen). The `connected_components`
fix described there would take about 2.5 MiB off both peaks, down to about
one frame plus 2 MiB. That is level with `decode_jpeg` (one frame plus the
camera JPEG and the decoder's copy of it), which would then share the peak.

Estimated take_debug heap peak on the board with a 2.0-2.1 MB camera JPEG:
before 20.0-22.1 MB (two frames plus the `Shot.jpeg` capacity, see
[below](#how-this-relates-to-the-boards-30-mb-rss-rise)), after about
8 957 952 + 4 665 600 = 13.6 MB in `detect`, or in `decode_jpeg` about
8 957 952 + 2-4 MiB (`Shot.jpeg`) + ~2.1 MB (decoder copy) = 13.2-15.3 MB.
Not measured on a board: b-board does that.

### main.rs: nothing to change on the MCP side

The capture path of src/main.rs was checked for copies that live across the
peak, and none were found:

- `capture_debug` and `take_screenshot` call `image_result(&shot.jpeg, ..)`,
  which borrows the JPEG for base64. The `ScreenShot` is a local of the tool
  handler's async block, so it is dropped when the handler returns, before
  rmcp serialises the `CallToolResult`. The JPEG and its base64 have to exist
  together while the base64 is made, and `encode` sizes its String exactly.
  Passing the JPEG by value and dropping it inside `image_result` would free
  it a few instructions earlier and lower no high-water mark, so main.rs is
  left as it is.
- The frame and the corrected frame never reach main.rs: the spawn_blocking
  closure returns only the `ScreenShot` (JPEG and corners).
- Follow-up, not done here: `capture_queue::CaptureQueue::run` gives every
  coalesced waiter but the last its own `(*t).clone()` of the `ScreenShot`.
  With N identical requests in one batch that is N-1 extra copies of the
  output JPEG (up to 1.7 MB each on the board), each followed by its base64.
  Returning the `Arc` and borrowing the JPEG would avoid them. That changes
  `Camera::screen`'s return type, which src/web.rs also uses (plan #596), so
  it is left for a later item.
- `/debug.jpg` in src/web.rs is not touched (plan #596). Its own copies were
  item b-web-debug-copies.

## Method

`tests/debug_peak_alloc.rs` (`cargo test --test debug_peak_alloc`):

- Like `tests/fuzz_regressions.rs`, the test crate `include!`s `src/main.rs`.
  `src/screen.rs` keeps items `pub(in crate::screen)` and has its submodules in
  `src/screen/`, so it has to sit at the crate root, and a `#[path]` module
  cannot put it there. Including main.rs gives the real `screen`, `lens`,
  `pipeline::ScreenShot`, `pipeline::describe` and main.rs's own
  `image_result`.
- Unlike `fuzz_regressions`, the target is declared in Cargo.toml with
  `harness = false`. Cargo then builds it without `--test`, so `cfg(test)` is
  off and none of the unit tests of src/ compile or run again in it (an
  earlier version ran them all a second time, which added minutes to
  `cargo test` and load on the timing-sensitive record tests). main.rs brings
  its own `fn main` (the server), so the crate is `#![no_main]` and exports a
  C `main` that runs `take_debug` then `take_screen` and exits 101 if a check
  panics. The binary runs in under a minute on the host (debug build).
- Cargo still passes `--cfg test` to a `harness = false` target; only the
  `#[test]` functions drop out. So the `#[cfg(test)]` diagnostics in
  src/screen* still run here: `eprintln!` lines (small strings) and, in
  `screen/multi.rs` `outlines_of`, an `rgb.clone()` for debug images. With
  those two blocks in `multi.rs` disabled in a scratch edit (not committed),
  the overall peaks of all four runs were byte for byte the same and every
  stage's before/peak/after matched to 0.01 MiB, so these diagnostics do not
  touch the figures below.
- `#[global_allocator]` is a counting allocator with **per-thread** state. It
  counts only while a stage of the measured path runs on the test's thread.
  It keeps the live bytes and the stage's high-water mark. It also tracks
  every block of 64 KiB or more (address, size, allocation number, stage),
  and copies that set whenever a new high-water mark is reached. That copy is
  the "big blocks at the peak" list. A block the path keeps after a stage is
  named by its address and allocation number (frame, corrected frame, ...);
  any other block is shown as "allocated in '<stage>'". `realloc` counts as a
  free plus an alloc, so the moment when the old and the new block both exist
  during the copy is not counted.
- `pipeline::take_debug` and `take_screen` begin with `capture::take_shot`,
  which needs a camera. The harness therefore runs the stages after the
  capture, with the same calls in the same order as src/pipeline.rs:
  - `decode_jpeg`
  - `IMX708_WIDE.at(w, h, None)` (frame_lens without a ScalerCrop)
  - `detect_all`, then the `detect` that `resolve_corners` runs when the call
    has no region and no screen number (`fit_to_frame` allocates nothing)
  - `undistort_image`, then `drop(frame)`
  - `annotate_owned`
  - `encode_jpeg(.., 85)`
  - return of the `ScreenShot`
  
  It then builds the MCP reply: `image_result` (base64), then `serde_json` of
  the `CallToolResult`. That approximates what rmcp sends; its JSON-RPC
  envelope and SSE framing are not modelled. The request is what
  `screen_request` builds for a call without parameters: min_area_ratio
  0.05, quality 85, no region, no screen.
- The camera's JPEG is read as src/libcamera.rs `run_locked` reads it from
  cvi-still/rpicam-still: `read_to_end` into an empty `Vec` from a pipe that
  delivers at most 64 KiB per read. The Vec therefore keeps the capacity its
  doubling reached.
- Frames:
  - `tests/fixtures/tv02_01.jpg`: tailvision-02's own 2304x1296 camera JPEG,
    702 140 B. Read only; the fixture belongs to #472.
  - `scene05_three_screens_lit.jpg`, scaled to 2304x1296 and re-encoded at
    quality 90 (342 233 B), as a lit scene where detection finds real
    screens.
- The replayed stages keep a loose bound: the peak is between 1 and 8 full
  RGB frames (8 957 952 B each). b-reduce added `real_path_peak_is_bounded`,
  which runs the real `pipeline::debug_from_shot` / `screen_from_shot` and
  holds them to one frame plus 5 MiB (see above).

Allocation sizes do not depend on the optimisation level. The test build adds
only `#[cfg(test)]` `eprintln!` lines in screen.rs, which are small strings.
`usize` is 8 bytes on both the host and riscv64, so imageproc's union-find
forest has the same size on the LicheeRV.

The tables and lists from here to the handoff are b-profile's measurement of
the code **before** b-reduce, kept for the attribution.

## Per-stage table: take_debug (`/debug.jpg`, `capture_debug`)

tv02_01.jpg, IMX708 wide lens. The heap is counted from the start of the
path, in MiB.

| stage | before | peak | after |
|---|---:|---:|---:|
| camera JPEG (capture::Shot.jpeg) | 0.00 | 1.00 | 1.00 |
| decode_jpeg -> frame | 1.00 | 10.58 | 9.54 |
| detect_all | 9.54 | 12.39 | 9.54 |
| resolve_corners (detect) | 9.54 | 13.99 | 9.54 |
| **undistort_image -> corrected** | 9.54 | **18.09** | 18.09 |
| drop(frame) | 18.09 | 18.09 | 9.54 |
| annotate_owned | 9.54 | 9.54 | 9.54 |
| encode_jpeg | 9.54 | 10.36 | 10.26 |
| return ScreenShot (drop out, Shot) | 10.26 | 10.26 | 0.71 |
| image_result (base64) | 0.71 | 1.50 | 1.50 |
| serialize reply (serde_json) | 1.50 | 3.08 | 3.08 |

The overall peak is **18 964 640 B (18.09 MiB)**, during `lens.undistort_image`.
On scene05 the stages look the same, and the peak is 18 440 352 B (17.59 MiB)
in the same stage; only the camera JPEG is smaller.

## Per-stage table: take_screen (`take_screenshot`, `/screen.jpg`)

tv02_01.jpg, IMX708 wide lens, rectified output 541x462. Values in MiB.

| stage | before | peak | after |
|---|---:|---:|---:|
| camera JPEG (capture::Shot.jpeg) | 0.00 | 1.00 | 1.00 |
| decode_jpeg -> frame | 1.00 | 10.58 | 9.54 |
| **resolve_corners (detect)** | 9.54 | **13.99** | 9.54 |
| rectify -> warp output | 9.54 | 10.26 | 10.26 |
| encode_jpeg | 10.26 | 10.34 | 10.32 |
| return ScreenShot (drop frame, out, Shot) | 10.32 | 10.32 | 0.06 |
| image_result (base64) | 0.06 | 0.13 | 0.13 |
| serialize reply (serde_json) | 0.13 | 0.28 | 0.28 |

The overall peak is **14 672 128 B (13.99 MiB)**, inside `screen::detect`. On
scene05 (output 727x537) it is 14 536 800 B (13.86 MiB), in the same stage.

## Buffers alive at the peak

take_debug, peak in `undistort_image` (18 964 640 B):

| buffer | bytes | where |
|---|---:|---|
| frame (decoded RGB, 2304x1296x3) | 8 957 952 | `screen::decode_jpeg`, held by `take_debug` until `drop(frame)` |
| corrected frame (2304x1296x3) | 8 957 952 | `imageproc::warp_with` output in `lens::undistort_image` (src/lens.rs:155), allocated while `frame` is still borrowed |
| camera JPEG (`Shot.jpeg`, 702 140 B used) | 1 048 576 | `read_to_end` capacity; `shot` lives to the end of `take_debug` because `shot.fourcc` is read last |
| small blocks | 160 | |

The two full-size frames are 94 % of the peak, and the camera JPEG is the
other 6 %. Detection buffers, the warp output and the output JPEG are all
freed or not yet allocated at that point. The second-highest point of the
path is the `detect` in `resolve_corners`, at 13.99 MiB (next table).

take_screen, peak inside `screen::detect` (14 672 128 B):

| buffer | bytes | where |
|---|---:|---|
| frame (decoded RGB) | 8 957 952 | held for `rectify` |
| camera JPEG (capacity) | 1 048 576 | as above |
| union-find forest, 2 x `Vec<usize>` of 480x270 | 2 x 1 036 800 | `imageproc::union_find::DisjointSetForest::new` inside `connected_components`, called by `bright_content_mask` (src/screen.rs:281) from `screen_candidates` (screen.rs:725) <- `find_screen_quad` <- `detect` |
| `connected_components` labels, `Luma<u32>` image and `vec![0u32; n]` | 2 x 518 400 | same call |
| 480x270 gray images (luma, value, masks, morphology outputs) | 9 x 129 600 | `screen_candidates` and the functions it calls |
| lens-corrected 480x270 RGB detection copy | 388 800 | `detection_copy` (small_copy + `undistort_image` of the copy) |

At this point detection uses 4 665 600 B (4.45 MiB) on top of the frame and
the JPEG, and 3 110 400 B of that is the one `connected_components` call.
`detect_all` reaches 2.85 MiB on top (its largest blocks are canny's
`Luma<f32>` and the contour buffers, 518 400 B each).

Other buffers on the path, none of them at the peak:

| buffer | bytes (tv02_01) | note |
|---|---:|---|
| copy of the camera JPEG inside the decoder | 702 140 | image 0.25 `JpegDecoder::new` reads the whole input into its own Vec; freed at the end of decode |
| zune-jpeg working rows | 3 x 73 728 + ~167 KB small | during decode |
| warp output (take_screen) | 749 826 | 541x462x3; it scales with the screen's size in the frame |
| output JPEG | 746 496 capacity (debug), 62 485 (screen) | `encode_jpeg` reserves w*h/4; a debug JPEG larger than that (the board's are up to 1.7 MB) grows by doubling |
| base64 of the output JPEG | 827 292 | `image_result` in main.rs; debug JPEG here 620 469 B |
| JSON text of the reply | 1 654 704 capacity | serde_json `to_vec` doubling; rmcp's own serialisation behaves alike |

There is no separate "RGB copy" before the JPEG encoder. `annotate_owned`
draws on the corrected frame itself, and `encode_jpeg` reads it through
`as_raw()`. jpeg-encoder's working memory is about 110 KB.

## How this relates to the board's ~30 MB RSS rise

The host peak is ~18-19 MB for take_debug and ~14-15 MB for take_screen. Two
inputs are larger on the board, and the camera JPEG alone moves the figure:

- tailvision-01's `/shot.jpg` is 2.0-2.1 MB (`docs/lichee-load-rss.md`),
  against 0.70 MB here. Read through the pipe, that gives a `Shot.jpeg`
  capacity of 2 MiB (below 2 097 152 B) or 4 MiB (above it). The decoder's
  internal copy is another ~2 MB, but it is gone before the peak. Estimated
  take_debug heap peak on the board: 2 x 8 957 952 + 2-4 MiB = **20.0-22.1 MB**.
- The debug JPEG is up to 1.7 MB on the board. During the reply phase this
  gives about 3.0 MB of JPEG capacity (746 496 doubled twice), 2.3 MB of
  base64 and up to ~4.5 MB of JSON. That is ~10 MB, plus whatever copies
  rmcp/hyper make for SSE framing (not modelled). It comes after the frames
  are freed, so it is not at the peak today, but it is the next-highest phase
  once the frame phase shrinks.

That leaves ~8-10 MB of the 30 MB RSS rise that the heap peak does not
explain. Candidates, none measured here:

- **Allocator retention (musl mallocng, static binary).** Blocks above musl's
  mmap threshold (~128 KiB) are mapped one by one and unmapped on free, so
  the frames come back; that fits RSS returning to ~3 MB after each call.
  Most of detection's blocks are below the threshold or only just above it
  (129 600 B, 259 200 B, ...). They come from mallocng groups, which can stay
  resident during the call and for a while after it.
- **Short-lived overlaps not counted here.** `realloc` copies (Shot.jpeg
  growing on the drain thread, the output JPEG, the JSON) hold old and new
  block together for a moment. A 1 Hz RSS sampler may catch those.
- **Thread stacks.** These are the spawn_blocking thread that runs the path,
  the two pipe-drain threads of `run_locked` and the tokio workers. Each
  reserves up to 2 MiB, but only touched pages count. VmSize rises by ~30 MB
  while a call runs (`docs/lichee-load-rss.md`), which is mostly reserved,
  untouched address space.
- **File-backed pages.** Code of the static binary (image, imageproc,
  jpeg-encoder) paged in on the first call counts in VmRSS as RssFile.

b-board can tell these apart by sampling `RssAnon`, `RssFile` and `VmHWM`
from `/proc/$PID/status` (or `smaps_rollup`) along with VmRSS.

## Candidate reductions in src/pipeline.rs and src/main.rs (for b-reduce)

Status after b-reduce: 1 done, 2 done as 2b (in place, full size, same
output), 3 done, 4 not needed (see "main.rs: nothing to change" above),
5 and 6 left as written. Savings are host bytes for tv02_01 unless stated.

1. **Drop the camera JPEG right after decoding** (pipeline.rs, both paths).
   Copy `shot.fourcc` and `shot.crop` first (frame_lens needs the crop), then
   `drop(shot)` or `shot.jpeg = Vec::new()`. This saves the Shot.jpeg
   capacity at every later stage: 1 048 576 B here, 2-4 MiB on the board. The
   take_debug peak drops to ~17.09 MiB and the take_screen peak to ~12.99 MiB.
   Output does not change.
2. **Do not hold the camera frame and the corrected frame at once**
   (take_debug, the main term: 8 957 952 B). `undistort_image` needs the
   whole source frame while it writes the whole output, so freeing earlier
   does not help. Options:
   - a. Draw the debug image at a lower scale. Warp straight from the camera
     frame into a half-size corrected image (1152x648x3 = 2 239 488 B) with
     `warp_into_with` and the lens mapping scaled by 0.5, then scale the
     corners and outlines for `annotate_owned`. Peak about
     9.0 + 2.2 + (JPEG) MB instead of 18.0 + (JPEG). This changes the debug
     JPEG's size and pixel scale (the fixtures' `*_baseline_debug.jpg` were
     already scaled to 1152x648 by hand), so it needs a decision, and
     `describe` must keep reporting corners in full-frame pixels.
   - b. Keep full size and undistort band by band. Hold the camera frame as
     row bands and free each source band once no output row needs it. For
     λ = -0.02 an output row reads source rows within a few percent of its
     own, so only a few bands overlap, not a whole frame. This needs a custom
     frame type and warp (imageproc has no band-wise warp): much more work
     than (a) for a similar saving.

   Either option brings the take_debug peak down to the detection stage,
   which is #472's (below).
3. **Encode from the borrowed buffer, drop before the reply**. This is already
   true for the pixels: `encode_jpeg(&out)` borrows, and no RGB copy is made.
   What stays alive afterwards is `out` until `take_debug` returns. Drop
   `out` (and `frame` in take_screen) right after `encode_jpeg` instead of at
   the end of the function. This changes no peak today and helps only if the
   reply phase becomes the peak.
4. **Shrink the reply phase** (main.rs `image_result`). Pass the JPEG by value
   and drop it once the base64 string exists. `ScreenShot` is `Clone`, and
   the queue's coalescing may hand out clones, so check who still holds it.
   This saves the output JPEG's capacity during JSON serialisation:
   746 496 B here, ~3 MB on the board for a 1.7 MB debug JPEG.
5. **Avoid the second detection in take_debug**. With no region and no screen
   number, `resolve_corners` runs `screen::detect` after `detect_all` has
   already run. This costs no extra peak (the two run one after the other),
   but it doubles detection CPU, about 1.8 s per detection on the C906
   (`.cargo/config.toml`). It is out of this
   item's memory scope and noted for the planner.

   *2026-12-29, plan #615 (d-host-timing): not timed.* Plan #615's
   b-debug-once found that `screen::detect` is not a function of
   `screen::detect_all` (docs/take-debug-detect-once.md), so it wrote a
   handoff for #472 instead of a fix; src/pipeline.rs still detects twice
   (tip 9c6c952, last pipeline.rs change af43ff7). There is no before/after
   pair of commits to compare, so no host timing was taken. The board timing
   on rt1170-01-tailvision is also still open: the unit was not reachable
   from the farm. Both can be measured once #472 exposes a single call that
   returns both answers.
6. **Lower working resolution for detection** is not a candidate on the
   pipeline side. Detection already runs on a 480 px copy (DETECT_SIZE). The
   full-size frame is needed for `plausibility`, `refine` and `rectify`, which
   work on the camera's own pixels.

## Handoff for #472 (src/screen*)

Before b-reduce the take_debug peak was in `lens::undistort_image` called
from pipeline.rs, not in src/screen*. After b-reduce both the take_screen and
the take_debug peak are inside `screen::detect` (12.99 MiB on tv02_01,
confirmed by the per-stage run above), or `detect_all` with a screen number. These screen-side buffers are #472's:

- **`bright_content_mask` (src/screen.rs:265-300), its `connected_components`
  call.** On the 480x270 mask, imageproc's labelling allocates a
  `DisjointSetForest` (two `Vec<usize>`, 2 x 1 036 800 B) plus two u32
  label buffers (2 x 518 400 B). That is 3 110 400 B, two thirds of
  detection's 4.45 MiB at the peak. Suggested fix: the function only needs
  the bright components' sizes to keep the large ones. It could use its own
  4-/8-connected flood fill with a u32 label image and a reused stack, or a
  two-pass labelling with u32 parents. Either needs ~0.5 MB instead of
  3.1 MB and gives the same mask. Check it against the rig and scene tests.
- **`encode_jpeg` (src/screen.rs:1924)** reserves `w*h/4` (746 496 B for
  2304x1296). On the board, debug JPEGs reach 1.7 MB and grow by doubling to
  ~3 MB, with a realloc copy on the way. A capacity estimate closer to
  quality 85's real output for a camera frame (~0.6-0.75 byte per pixel at
  that size), or `shrink_to_fit` after encoding, avoids the copy and the
  slack. This is small, and only matters for the reply phase.
- `detect_all`'s own peak (2.85 MiB on top of the frame) is below `detect`'s
  and needs nothing now.

## Reproduce

```
cargo test --test debug_peak_alloc
```

(There is no libtest harness, so the output is never captured and test
filters do not apply.)

Each run prints, per path and frame, the stage table (before / peak / after
in MiB) and the big blocks at each stage's peak with their names.

## Board measurement

Item b-board of plan #597. **This section ran on a board**: tailvision-02
(LicheeRV Nano W, SG2002, 1 core, 128 MB, Camera Module 3 Wide), 2026-12-24
12:48-13:18 UTC, over ssh as root. Everything above this section is host
only. Nothing was changed in the unit's configuration
(`/var/lib/tailvision/config.json`, `/etc/default/tailvision` does not exist),
the M5Stack and the FRDM-MCXA153 were not touched, and the unit runs its
original binary again (see [Restore](#restore)).

### Binaries compared

| label | built from | md5 of `/usr/bin/tailvision` | size |
|---|---|---|---:|
| **unit** (installed before this item, 2026-12-23 14:05) | unknown (`--version` prints only `tailvision 0.1.0`) | `6ee1906b209289a54634df4e6148909f` | 5 921 368 B |
| **pre-fix** | `a05204f` (parent of b-reduce's fix `436eb07`; contains the refactor `54f8861` and the failing bound test) | `ce16e4294e234693caf78f022256943f` | 5 877 424 B |
| **tip** | `26218a9` (main tip, contains b-reduce's fix `436eb07`) | `094db12f447f9af16762fb93cd7d1d76` | 5 879 856 B |

Both host builds: `cargo build --release --target riscv64gc-unknown-linux-musl`
(rust-lld from `.cargo/config.toml`, no cross gcc); the pre-fix one from a
`git worktree` of `a05204f` with its own `CARGO_TARGET_DIR`. The unit's own
binary is a different, older build, so **the effect of b-reduce's fix is
pre-fix against tip**; the unit row only shows where the unit stood.

`/usr/bin/tailvision.orig` already existed (md5
`9c9afa0a88e71cf17d54ac9cd89e4d4e`, 6 482 488 B, an older original from an
earlier task) and was left as it was. Because restoring it would not give back
the binary that was running, the running binary was also copied with `cp -p`
to `/usr/bin/tailvision.b-board.orig` and restored from that copy; the copy and
the two test binaries were deleted at the end.

### Method

For each binary and each of `/debug.jpg`, MCP `capture_debug {}` and MCP
`take_screenshot {}`: restart `/etc/init.d/S96tailvision` (so VmHWM counts only
this run), wait for the service plus 5 s, then 10 sequential calls over
loopback with the unit's Bearer key (read on the unit, kept in a mode-600 file
under `/tmp` that is deleted on exit; the key is not in this document), while
sampling once a second `VmRSS`, `VmHWM`, `RssAnon`, `RssFile` of tailvision
from `/proc/$PID/status` and `MemAvailable` from `/proc/meminfo`. VmHWM is read
at the end of the run, so it catches peaks between samples; the RSS and
MemAvailable columns are 1 s samples. Per-call time is curl's `time_total`.
All 90 + 20 calls returned HTTP 200; no MCP reply had `"isError":true`.

```
# on the host, one run per tool and binary
ssh root@tailvision-02 -- "TOOL=debug.jpg N=10 sh -s" < measure.sh > before-debug.jpg.log
#   TOOL=capture_debug, TOOL=take_screenshot likewise
# between binaries
scp target/riscv64gc-unknown-linux-musl/release/tailvision root@tailvision-02:/usr/bin/tailvision.b-board.tip
ssh root@tailvision-02 -- 'cp /usr/bin/tailvision.b-board.tip /usr/bin/tailvision'
```

`measure.sh` (piped to `sh -s`, not stored on the unit), core part:

```sh
/etc/init.d/S96tailvision restart; sleep ...; PID=$(pidof tailvision)
( while :; do
    echo "S $(date +%s) $(awk '/^VmRSS/{r=$2}/^VmHWM/{h=$2}/^RssAnon/{a=$2}/^RssFile/{f=$2}END{print r,h,a,f}' /proc/$PID/status) \
      $(awk '/^MemAvailable/{print $2}' /proc/meminfo)"
    sleep 1
  done ) &
# /debug.jpg
for i in $(seq 1 $N); do curl -s -m120 -o /dev/null -H @$AUTH -w '%{http_code} %{time_total} %{size_download}\n' http://127.0.0.1/debug.jpg; done
# MCP: initialize, notifications/initialized (as in recording-check.md), then
for i in $(seq 1 $N); do curl -s -m120 -o out -H @$AUTH -H "$A" -H "$C" -H "Mcp-Session-Id: $S" \
  -w '%{http_code} %{time_total}\n' http://127.0.0.1/mcp \
  -d '{"jsonrpc":"2.0","id":'$i',"method":"tools/call","params":{"name":"'$TOOL'","arguments":{}}}'; done
grep -E VmHWM /proc/$PID/status
```

### Results (kB; 10 calls per row)

| binary | path | idle RSS | VmRSS peak (1 s) | RssAnon peak | **VmHWM** | MemAvailable idle → min (drop) | time per call mean (min-max) |
|---|---|---:|---:|---:|---:|---|---|
| unit | /debug.jpg | 4 352 | 33 032 | 30 372 | **33 124** | 63 004 → 31 160 (31 844) | 13.50 s (12.97-14.96) |
| unit | capture_debug | 4 360 | 34 180 | 30 656 | **35 184** | 60 612 → 29 240 (31 372) | 13.93 s (12.99-14.90) |
| unit | take_screenshot | 4 404 | 25 880 | 21 728 | **25 880** | 62 268 → 39 620 (22 648) | 10.53 s (9.44-11.22) |
| pre-fix | /debug.jpg | 4 524 | 23 044 | 19 456 | **24 496** | 60 680 → 39 796 (20 884) | 13.03 s (12.54-13.57) |
| pre-fix | /debug.jpg, 2nd run | 4 020 | 22 056 | 20 104 | **24 084** | 58 280 → 39 968 (18 312) | 12.94 s (12.45-13.67) |
| pre-fix | capture_debug | 4 340 | 24 072 | 19 928 | **24 816** | 58 428 → 40 120 (18 308) | 12.91 s (12.59-13.11) |
| pre-fix | take_screenshot | 4 164 | 22 732 | 19 312 | **23 548** | 58 160 → 39 112 (19 048) | 11.03 s (10.75-12.00) |
| tip | /debug.jpg | 4 528 | 17 260 | 12 988 | **17 804** | 59 424 → 47 716 (11 708) | 12.35 s (11.95-13.22) |
| tip | /debug.jpg, 2nd run | 4 528 | 17 924 | 13 540 | **18 188** | 61 064 → 47 596 (13 468) | 12.12 s (11.93-12.54) |
| tip | capture_debug | 4 340 | 17 696 | 13 844 | **18 572** | 59 344 → 47 280 (12 064) | 12.06 s (11.39-12.83) |
| tip | take_screenshot | 4 084 | 19 112 | 15 612 | **19 924** | 59 308 → 41 504 (17 804) | 10.62 s (9.20-11.54) |

Replies: `/debug.jpg` 1.65-1.66 MB, `capture_debug` 2.21-2.22 MB (base64
inside JSON), `take_screenshot` 0.5-1.8 MB. The scene was whatever the camera
saw at the time (nothing was put on a screen); `take_screenshot` without a
region picked a large outline (1591x1086 to 1915x1263 px output) in 28 of the
30 calls and a 606-619 x 1373-1379 one in 2 (unit run call 1, tip run call 2),
so its warp output size, and with it its peak, varies from call to call.

### What the numbers say

- **b-reduce's fix (pre-fix → tip), on the board:** VmHWM of the debug path
  falls by about 6.3 MB, from 24.1-24.8 MB to 17.8-18.6 MB (-26 %), and the
  MemAvailable drop per call from 18.3-20.9 MB to 11.7-13.5 MB. That matches
  the host estimate above (two frames → one, and the camera JPEG freed;
  5.3-6.5 MiB on the host). `take_screenshot` falls by 3.6 MB VmHWM (23.5 →
  19.9 MB), more than the host's 1 MiB because the board's camera JPEG is
  2.1 MB (the `/shot.jpg` after restore was 2 075 952 B) and the warp output
  here is ~1800x1170 instead of 541x462. The time per call did not get worse
  (debug 13.0 → 12.1-12.4 s, take_screenshot 11.0 → 10.6 s).
- **Unit binary → pre-fix:** VmHWM also differs by 8.6-10.4 MB on the debug
  path (33.1-35.2 → 24.1-24.8 MB). That difference comes from changes between
  the unit's unknown build and `a05204f`, not from b-reduce; this item did not
  find out which. Against the unit's binary the tip saves about 15-17 MB on
  the debug path, so the handoff's "3 → 33 MB" becomes "4.5 → 18 MB" and
  MemAvailable no longer falls below 47 MB on that path (it fell to 29-31 MB).
- **RssFile** (mapped binary pages) dropped to 0.8-1.6 MB at the unit
  binary's peaks and to 2.5-3.1 MB at the tip's: under memory pressure the
  kernel evicts tailvision's own text pages, which then fault back in. With
  the tip that happens less.
- The highest point on the board is now the take_screenshot path (19.9 MB),
  driven by the warp output for a large outline plus the screen detection
  inside `screen::detect` (#472's, see the handoff above).

### Restore

```
ssh root@tailvision-02 -- 'cp /usr/bin/tailvision.b-board.orig /usr/bin/tailvision; /etc/init.d/S96tailvision restart; sleep 15;
  md5sum /usr/bin/tailvision; curl -s -o /dev/null -H "Authorization: Bearer $K" -w "%{http_code} %{time_total}s %{size_download}B\n" http://127.0.0.1/shot.jpg'
6ee1906b209289a54634df4e6148909f  /usr/bin/tailvision
200 4.653976s 2075952B
```

The md5 equals the value recorded before the item started. The restored file
came back with mode 0700 and a new mtime (the earlier `cp` over the running
binary had recreated the file); it was set back to 0755 and the mtime to
2026-12-23 14:05:00, the minute `ls` had shown before. The helper copies
(`tailvision.b-board.{orig,pre,tip}`) were removed; `tailvision.orig`,
`tailvision.maincheck02.orig` and `tailvision.before-setup-console` are as
they were. The services restarted by the measurement script inherited its
`umask 077`; the final restart ran from a plain ssh shell, whose umask was
not checked.

Not run on the board: the host bound test (`tests/debug_peak_alloc.rs`), any
`record`, `/screen.jpg`, and concurrent clients. No heap profiler ran on the
board; the per-buffer attribution is the host's.
