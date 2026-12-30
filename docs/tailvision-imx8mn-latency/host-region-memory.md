# Host peak-memory profile of the large-region screenshot path (plan #635, item mem-profile)

**Host numbers only (x86-64, `cargo test --release`). No device was touched. The allocator counts bytes the program asks
for; it says nothing about the unit's RSS, its allocator (musl), its page rounding or what else is resident there.** What
the host does confirm is the unit's observation: the large region peaks at **55.79 MiB** here, and
docs/tailvision-imx8mn-latency/imx8mn-observe.md saw the process OOM-killed at about 55 MB anon.

Commit used: `36c101d4ec7c` (main). Nothing under `src/` or `tests/` was changed; the harness was a scratch copy of
`tests/debug_peak_alloc.rs` (per-thread counting `#[global_allocator]`, live bytes and high-water mark per stage, every
block >= 64 KiB listed at the peak) in a `git archive HEAD` copy under `$TMPDIR`, with a region path added. valgrind and
heaptrack are not on this machine. Run: `RAW=docs/tailvision-imx8mn-check/raw.jpg cargo test --release --test
debug_peak_alloc -- --nocapture`. It runs the same calls as the tool, stage by stage (`decode_jpeg`, `detect_in` or `detect`,
`rectify`, `encode_jpeg`, `image_result`, `serde_json::to_vec` of the `CallToolResult`), and also the real
`pipeline::screen_from_shot` with `req.region` set; the real function's peak equals the replay's peak in every case
(55.79 / 13.18 / 15.63 / 14.03 MiB).

Input: `docs/tailvision-imx8mn-check/raw.jpg`, 2304x1296 (1.0 MiB, so the camera-JPEG buffer is 1 MiB here; the unit's
`Shot.jpeg` holds 2-4 MiB of capacity per `decode_shot`). It is the lens-corrected `capture_debug` frame with overlays; sizes
are what matter here. Request as `screen_request` builds it on the LicheeRV: IMX708 wide lens, quality 85, natural output size.
(A second run with no lens gave the same detect peaks; only the output size differs.)

## 1. Peak live heap per stage (MiB, lens on)

"Peak" is the stage's high-water mark including what earlier stages still hold ("before").

| Stage | large [330,260,1410,1250] (1080x990) | small [470,350,1310,1120] (840x770) | small [440,340,1310,1120] (870x780) | no region |
|---|---|---|---|---|
| camera JPEG (`Shot.jpeg`) | 1.00 | 1.00 | 1.00 | 1.00 |
| `decode_jpeg` -> frame | 10.64 | 10.64 | 10.64 | 10.64 |
| drop camera JPEG (`decode_shot`) | 9.54 -> 8.54 | same | same | same |
| **detect (`resolve_corners`)** | **55.79** | 13.18 | 15.63 | 12.99 |
| rectify -> warp output | 9.97 | 9.12 | 9.83 | 14.03 |
| encode_jpeg (frame dropped first) | 1.69 | 0.70 | 1.52 | 6.03 |
| `image_result` (base64) | 0.42 | 0.17 | 0.36 | 0.98 |
| serialize reply (serde_json) | 0.77 | 0.33 | 0.65 | 2.01 |
| **overall peak** | **55.79 (detect)** | 13.18 (detect) | 15.63 (detect) | 14.03 (rectify) |
| rectify output size / JPEG / base64 / JSON | 639x779 / 140 593 B / 187 460 B / 187 828 B | 413x491 / 59 618 / - / 79 857 | 583x769 / 112 872 / - / 150 866 | 1877x1022 / 407 028 / - / 543 005 |

Only the large region is out of line: its detect stage peaks at 47.3 MiB above the frame, against 4.6, 7.1 and 4.4 MiB for the
others. Everything after detection is under 11 MiB for every region.

## 2. Buffers alive at the large region's detect peak (bytes)

| Buffer | bytes | MiB | Where |
|---|---|---|---|
| frame RGB (2304x1296x3), held by `screen_from_shot` for the warp | 8 957 952 | 8.54 | src/pipeline.rs (`decode_shot`) |
| intermediate of `imageops::resize` (2304x1152 pixels as RGBA f32: 2304x1152x16) | 42 467 328 | 40.50 | `image` crate, called from `detect_in` in src/screen.rs |
| resized copy `scaled` (2048x1152x3; g = min(2f,1), f = 480/1080) | 7 077 888 | 6.75 | src/screen.rs `detect_in` |
| crop (480x440x3) and edge/gradient work at 480 px, once resize is done | ~0.6 + a few 0.2 MB | <1 | src/screen.rs / src/screen/multi.rs |
| **sum at peak** | 58 503 184 | **55.79** | |

The 42 MB block is a `calloc`, allocated inside `resize` before the first line after it runs (checked with markers in a
scratch copy of `detect_in`); the arithmetic (2304 x 1152 x 4 channels x 4 bytes = 42 467 328) matches to the byte. It is
the `image` crate's vertical pass for the `Triangle` resize of the whole frame, which `detect_in` does only when the box's
long side exceeds `2 * DETECT_SIZE = 960` px (`g < 1`); that is the same step docs/tailvision-imx8mn-latency/host-region-timing.md
found costing ~180 ms. Boxes of 960 px or less take `g == 1`, skip the resize, and peak at 4-7 MiB over the frame.
The `scaled` copy (6.75 MiB) is also from that step. Together the resize accounts for 47.25 of the 47.25 MiB the large region
adds over the frame.

After detection: rectify output 1 493 343 B (639x779x3), output JPEG buffer 248 890 B capacity (140 593 B used), base64
187 460 B (`image_result`), serde_json copy 375 040 B capacity (187 828 B used) while the JPEG and base64 are alive: 0.8 MiB
together. The camera JPEG is already freed by `decode_shot`, and the frame by `screen_from_shot` before `encode_jpeg`.

## 3. Attribution

| Peak part | File |
|---|---|
| 40.5 MiB resize intermediate + 6.75 MiB scaled copy (47.25 MiB) | **src/screen.rs `detect_in`** (inside `image::imageops::resize`) -> handoff to #472 |
| 8.54 MiB frame | src/pipeline.rs; needed again by `rectify` after detection, cannot be dropped earlier |
| camera JPEG 1-4 MiB | src/pipeline.rs `decode_shot`, already dropped before detection |
| rectify output (1.4 MiB here) | src/screen.rs `rectify`, one buffer, no copy |
| encode, base64 (0.18 MiB), JSON (0.37 MiB) | src/screen.rs `encode_jpeg`; src/main.rs `image_result`; rmcp serialisation. Under 1 MiB, not the problem |
| src/mcp_content.rs | `stills_content` is for stills/recordings; `take_screenshot` does not use it |

Nothing in src/pipeline.rs, src/main.rs or src/mcp_content.rs holds memory that matters for this failure: the pipeline code
already frees the camera JPEG before detection and the frame before the encode (that is why 'before' at detect is exactly the
8.54 MiB frame).

## 4. Handoff paragraph for plan #472 (src/screen*; nothing changed here)

`screen::detect_in` is where the large region's memory goes. When `max(rw, rh) > 960` it builds `scaled = imageops::resize(frame,
(fw*g, fh*g), Triangle)` of the whole 2304x1296 camera frame. For the 1080x990 box that is a 2048x1152 copy (6.75 MiB), and
`image`'s resize needs a 2304x1152 RGBA f32 intermediate (40.5 MiB) on top, so detection peaks at 55.8 MiB against 8.5 MiB for
the frame alone; on the 128 MB unit with tailscaled at ~48 MB that is the OOM kill. Only the crop (480x440) is used by the
detector; the resize is just a pre-filter so the bilinear crop warp does not skip thin lines. Fixes that stay inside #472's
files: sample the crop directly from the frame with a small box prefilter (as the `g == 1` path does), or resize only the box
(plus the `EDGE_PAD` margin), not the whole frame, or filter the crop in row strips, or lower `g` so the intermediate is small.
Any of them takes the large region to the 13-16 MiB the smaller boxes already show (4-7 MiB over the frame). Edges will move
slightly with a different prefilter: re-run `tv02_region_corners_within_2px` and the `region_edge_tests`. It is also what
removes the ~180 ms step of host-region-timing.md.

## 5. Recommendation for a fix outside src/screen* (mem-fix)

The options named in the item, with the expected peak (host, lens on, same input):

| Option | Peak after | Verdict |
|---|---|---|
| Drop buffers earlier (pipeline) | 55.79 MiB, no change | Nothing left to drop: at detect only the frame is live besides the resize buffers, and `rectify` needs it. |
| Avoid double copies of the reply (base64 + JSON) | saves about 0.2-0.4 MiB, off a stage that peaks at 0.8 MiB | Not the cause; do not spend the item on it. |
| Cap the output size | no change at detect; the large region's output is only 1.4 MiB | Irrelevant to this failure (it helps the no-region 14 MiB rectify, not a kill). |
| **Check memory and refuse before detection** | stays at the frame, **~8.5-10.6 MiB** (the decode peak), the call returns an error at once | **Do this in src/pipeline.rs.** |

Concrete shape for mem-fix: in `screen_from_shot`/`detect_corners` (src/pipeline.rs), before calling `screen::detect_in`, compute
the extra heap `detect_in` will take from the frame size and `region`: when `max(rw, rh) > 960`, `fw*g * fh * 16` (the
resize intermediate, `g = min(2*480/max(rw,rh), 1)`; 2304x1152x16 here) plus `fw*g * fh*g * 3` (the copy), else a few MiB.
Read `MemAvailable` from `/proc/meminfo`; if the estimate plus a margin (say 8 MiB) exceeds it, `bail!` with a clear text ("region
1080x990 needs about 48 MiB for detection but only N MiB are available; use a region of at most 960 px on the long side, or
pass manual_corners"). Since `detect_corners` already skips detection for `manual_corners` and for `reuse_detection` hits,
the advice is usable. The estimate is host arithmetic, matching the counter to the byte at 42 467 328 + 7 077 888; a test with
a counting allocator (as `tests/debug_peak_alloc.rs`) can pin that the refused call never allocates past the frame, and a
test seam for the available-memory reader keeps the check off the host's real meminfo. Without #472's change the large region
will always be refused on a unit this size, so with it the best result is: refuse now (peak ~10.6 MiB), then drop the refusal
threshold to nothing once #472's change lands (peak ~13-16 MiB, a 4-7 MiB detect over the frame). If the real MemAvailable on
the unit at idle is under the estimate, the refusal still gives the client an answer instead of the ~124 s dead stream.

Not measured: the unit's actual MemAvailable during a call, RSS (the counter says live heap, the unit's 55 MB was RSS anon,
which agrees but is not the same number), and the behaviour of musl's allocator.
