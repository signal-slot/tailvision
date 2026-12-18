# Mutation testing: src/pipeline.rs

Owner: **unowned**. `pipeline.rs` has no video-recording code (capture -> decode -> detect -> rectify -> JPEG, the corner cache, `describe`), so none of its gaps belong to #495.

## Run

- Tool: cargo-mutants 27.1.0 (`cargo install --locked cargo-mutants --root "$TMPDIR/tools"`), stable x86_64-unknown-linux-gnu, host only.
- Command:

  ```
  cargo mutants --file src/pipeline.rs --jobs 4 --timeout 120 --build-timeout 600 \
      --output "$TMPDIR/mutants2" -- --bin tailvision -- pipeline::
  ```

- Wall time: 24 min 30 s (4 jobs, machine shared with other measurement items).
- Mutants: 56. **Caught 33, missed 10, timeout 0, unviable 13.**

### What was scoped, and why

The test run is not the full `cargo test`. It is `cargo test --bin tailvision -- pipeline::`, i.e. only the unit tests of the binary crate whose path starts with `pipeline::`.

- A first run with the full `cargo test` was stopped by the session's time limit after 20 of 56 mutants, because each mutant rebuilds every integration-test binary.
- A second run with `--bin tailvision` (all unit tests) failed the baseline: the unmutated `screen::tests::*` take over 120 s under load.
- The integration tests in `tests/*.rs` drive the built binary or scripts and cannot reach `pipeline.rs`. In `src/`, only `main.rs` (`take_debug`, `take_screen`, `describe` in the MCP handlers) and `web.rs` (`CornerCache::default()`) use it. The only test there that goes near it is `web::tests` calling `take_screenshot` with no camera. That fails inside `capture::take_shot`, before any mutated line.
- So the `pipeline::` filter should lose no kills. It is not a literal full `cargo test`.

## Survivors (10 MISSED, 0 TIMEOUT)

| # | Mutant | Class | Reason |
|---|--------|-------|--------|
| 1 | 109:26 `p.0 < 0.0` -> `<=` | real gap | No test uses a corner exactly on x = 0; the test only uses -1.0 and -0.5. |
| 2 | 109:39 `p.1 < 0.0` -> `<=` | real gap | Same, for y = 0. |
| 3 | 109:52 `p.0 > w` -> `>=` | real gap | No test uses x == frame width; the test uses 101. |
| 4 | 109:63 `p.1 > h` -> `>=` | real gap | Same, for y == frame height. |
| 5 | 151:5 `frame_lens` -> `None` | real gap | The lens path (`req.lens` set) is never run in a unit test. `take_screen`/`take_debug` need a camera, and `frame_lens` is not called directly. |
| 6 | 161:33 `take_screen`: `t0.elapsed() - t_capture` -> `+` | equivalent (output) | `t_decode` is only used for the `tracing::info!` timing fields and for `t_detect`. It affects no returned value or error. |
| 7 | 164:33 `t0.elapsed() - t_capture - t_decode` first `-` -> `+` | equivalent (output) | `t_detect` is only logged. |
| 8 | 164:45 same expression, second `-` -> `+` | equivalent (output) | `t_detect` is only logged. |
| 9 | 226:24 `describe`: `fill < 0.15` -> `<=` | real gap | No test has a fill of exactly 0.15; the tests use 0.25, 0.01 and 0.98. |
| 10 | 228:20 `describe`: `fill > 0.85` -> `>=` | real gap | Same, for exactly 0.85. |

Notes on the equivalent ones (6-8): in `Duration`, `a + b` does not panic here, so the mutation changes only logged millisecond numbers. It could be killed only by capturing the tracing output, which is not worth a test. `take_screen`/`take_debug` themselves cannot run on the host (they call `capture::take_shot`, which needs a camera). Everything in them is covered only through the pure helpers (`pick`, `resolve_corners`, `describe`, `CornerCache`), and mutants of those helpers are mostly caught.

Counts: 7 real gaps, 3 equivalent (log-timing only).

## Failing-test sketches

All live in `src/pipeline.rs` `mod tests`, next to the existing tests. None has been written. Each one fails on the named mutant and passes on the current code.

1. **`manual_corners_on_the_frame_edge_are_accepted`** (kills 1-4)
   - Frame `RgbImage::new(100, 80)`, `ScreenRequest { manual_corners: Some([(0.0, 0.0), (100.0, 0.0), (100.0, 80.0), (0.0, 80.0)]), .. }`.
   - Assert `resolve_corners(..).is_ok()`, `src == Source::Manual`, and `cache.get((100, 80)).is_some()`.
   - Kills `<`->`<=` (x = 0 or y = 0 rejected) and `>`->`>=` (x = 100 or y = 80 rejected).
   - To pin each of the four operands separately, add one variant per axis, e.g. one corner (0.0, 40.0) only (kills 1), (50.0, 0.0) only (kills 2), (100.0, 40.0) only (kills 3), (50.0, 80.0) only (kills 4). The other corners stay inside the frame.

2. **`frame_lens_builds_the_profile_for_this_frame_size`** (kills 5)
   - Build a `ScreenRequest` with `lens: Some(<a real Profile from lens.rs>)`, a `capture::Shot` with `crop: None` (fill the other fields with dummies), and a 640x480 `RgbImage`.
   - Assert `frame_lens(&req, &shot, &frame).is_some()`, and that it equals `profile.at(640, 480, None)`. Compare a distinguishing output such as `undistort_point`, if `Lens` has no `PartialEq`.
   - A second assertion with `req.lens = None` -> `None`.
   - Needs a `Shot` constructor or a `#[cfg(test)]` default. If `Shot` is awkward to build, extract `frame_lens(lens, w, h, crop)` first. That is a refactor for the file's owner.

3. **`describe_hint_boundaries_are_exclusive`** (kills 9, 10)
   - `shot()` with `frame_size (100, 100)`.
   - Corners `quad(0,0,50,30)` -> area 1500 -> fill exactly 0.15: assert `!describe(&s).contains("small in the frame")`.
   - Corners `quad(0,0,100,85)` -> area 8500 -> fill exactly 0.85: assert `!describe(&s).contains("nearly fills")`.
   - Assert the hint appears for a slightly smaller or larger quad (e.g. 49x30, 100x86).
   - `1500/10000` and `8500/10000` round to the f32 literals 0.15/0.85. If the exact equality turns out not to hold, pick a frame size where `area / (w*h)` is exact, and state that in the test.

## Handoff

- Unowned file. All 7 gaps are cheap unit tests, in the same `mod tests`; none needs a camera or a device.
- The only structural obstacle is gap 5 (`capture::Shot` construction).
- `take_screen` / `take_debug` have no host coverage at all. A test seam (a trait or a closure for `take_shot`) would be needed for real coverage; this plan does not change code.
