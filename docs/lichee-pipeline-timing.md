# Pipeline timing on fixtures: x86 host, and the riscv64 test binary

All timings here come from test-harness runs on the repository's fixtures (tests/fixtures), not from the tailvision service looking at a screen.

Status: the x86 half and the riscv64 build check are done. The LicheeRV Nano (C906) numbers and the live `/shot.jpg` / `/debug.jpg` numbers are **not yet measured** (see the two sections below). No board number appears anywhere in this file.

For context only: `docs/pi-board-check.md` recorded 67 s for `/debug.jpg` and 39 s for `/screen.jpg` on a Raspberry Pi. Those were live service requests on a Pi and are not comparable to the test-harness numbers below.

- Commit: `ea0bd76a686e` (main, "tests/record_queue_stress.rs: bounded queue ...")
- Host: AMD Ryzen Threadripper PRO 5975WX 32-Cores, 8 CPUs visible to this task machine
- `rustc 1.100.1 (20ddd0171 2026-11-25)`, `--release` profile of the repository

## Commands

```sh
cargo test --release --no-run          # host; prints the test binary paths
M=target/release/build/tailvision/b6af1a70c8ff0d63/out/tailvision-b6af1a70c8ff0d63   # unittests src/main.rs
# per test, 3 runs each:
/usr/bin/time -f "%e %M" $M --exact <test path> --test-threads=1      # wall s, max RSS KiB
# tv02_timing is #[ignore]d, so it gets an extra flag:
/usr/bin/time -f "%e %M" $M --exact screen::timing_tests::tv02_timing --test-threads=1 --ignored
cargo test --release --target riscv64gc-unknown-linux-musl --no-run
```

The detector lives in the binary crate, so all pipeline tests are in the `tailvision` unittests binary (`src/main.rs`). Hash directory names change with toolchain and flags; take the path from the `--no-run` output.

## Fixture-based tests

Which stage each one exercises. The suite has **no test that encodes a JPEG from a fixture**: fixtures are JPEG/PNG *decoded* by `image::open` (that cost is inside every number below). JPEG encoding on the service path (`/shot.jpg`, `/debug.jpg`) is only covered by the live measurement, still to do.

| Test (in the `tailvision` unittests binary) | Stage exercised |
|---|---|
| `screen::tests::detects_the_lcd_in_the_fixture_photos` | decode + single-screen detection on the am62p/lens_tv01 photos |
| `screen::tests::finds_every_screen_in_a_wide_frame` | decode + multi-screen detection, scene04 (wide) |
| `screen::tests::finds_every_screen_in_a_lit_cluttered_frame` | decode + multi-screen detection, scene05 |
| `screen::tests::finds_the_screen_in_a_rough_region` | decode + region-guided detection and refine (crop, rectify) |
| `screen::rig_tests::tv02_truth_parses_and_is_sane` | tv02_rig.json parsing only (no image) |
| `screen::rig_tests::tv02_matching_helpers` | truth JSON + matching helpers only (no image) |
| `screen::rig_tests::tv02_finds_exactly_the_two_panels` | decode + detect_all on tv02 frames, lens-corrected |
| `screen::rig_tests::tv02_corners_within_2px` | same, plus corner accuracy |
| `screen::rig_tests::tv02_region_corners_within_2px` | decode + region detection (several grow factors), refine |
| `screen::rig_tests::tv02_region_tight_box_within_2px` | same, tight region box |
| `screen::multi::candidates::tests::candidates_hold_both_tv02_panels` | decode + candidate generator |
| `screen::multi::candidates::tests::candidates_cost_little_next_to_detect_all` | candidate generator vs `detect_all`, repeated timing loops inside the test |
| `screen::plausibility::tests::plausibility_scene_screens_pass` | decode + plausibility check (rectify/warp of candidate quads) on scene fixtures |
| `screen::plausibility::tests::plausibility_tv02_truth_panels_pass` | decode + plausibility on tv02 panels |
| `screen::plausibility::tests::plausibility_tv02_false_outlines_fail` | same, false outlines |
| `screen::plausibility::tests::plausibility_tv02_m5stack_face_fails` | same, M5Stack face |
| `screen::timing_tests::tv02_timing` (`#[ignore]`, `--ignored`) | decode + full detect over every png/jpg in tests/fixtures, repeated; the closest thing to a whole-pipeline benchmark |

Also reading fixtures, but not the image pipeline, so timed separately: `tests/tv02_fixture_limits.rs` (`rig_json_lists_the_frames_with_both_panels`, `tv02_jpegs_are_real_jpegs_within_size_limits`) and `tests/glitch_clip_fixture.rs` (`clips_match_expected_json`) each ran in under 10 ms (reported 0.00 s) with about 2.7-5 MiB RSS. `screen::tests::dump_region` and `dump_scene` are `#[ignore]` debug dumps that need `TV_SCENE`; not timed.

## x86 timings (3 runs each, `--test-threads=1`)

Wall seconds from `/usr/bin/time`; RSS (from `%M`, KiB, converted to MiB) is the max over the 3 runs. Tests below 10 ms show 0.00.

| Test | min s | median s | max RSS MiB |
|---|---|---|---|
| `screen::tests::detects_the_lcd_in_the_fixture_photos` | 1.31 | 1.39 | 132 |
| `screen::tests::finds_every_screen_in_a_wide_frame` | 1.26 | 1.26 | 178 |
| `screen::tests::finds_every_screen_in_a_lit_cluttered_frame` | 0.50 | 0.53 | 75 |
| `screen::tests::finds_the_screen_in_a_rough_region` | 1.76 | 1.80 | 162 |
| `screen::rig_tests::tv02_truth_parses_and_is_sane` | 0.00 | 0.00 | 6 |
| `screen::rig_tests::tv02_matching_helpers` | 0.00 | 0.00 | 6 |
| `screen::rig_tests::tv02_finds_exactly_the_two_panels` | 0.60 | 0.63 | 38 |
| `screen::rig_tests::tv02_corners_within_2px` | 0.58 | 0.64 | 38 |
| `screen::rig_tests::tv02_region_corners_within_2px` | 0.63 | 0.80 | 29 |
| `screen::rig_tests::tv02_region_tight_box_within_2px` | 0.42 | 0.49 | 28 |
| `screen::multi::candidates::tests::candidates_hold_both_tv02_panels` | 0.35 | 0.35 | 37 |
| `screen::multi::candidates::tests::candidates_cost_little_next_to_detect_all` | 2.17 | 2.26 | 37 |
| `screen::plausibility::tests::plausibility_scene_screens_pass` | 0.51 | 0.54 | 204 |
| `screen::plausibility::tests::plausibility_tv02_truth_panels_pass` | 0.12 | 0.12 | 50 |
| `screen::plausibility::tests::plausibility_tv02_false_outlines_fail` | 0.10 | 0.10 | 50 |
| `screen::plausibility::tests::plausibility_tv02_m5stack_face_fails` | 0.09 | 0.09 | 50 |
| `screen::timing_tests::tv02_timing` | 29.67 | 33.93 | 120 |

Caveats: wall time includes process start, fixture decode and the test's own assertions; the first run of a test can be slower from cold file cache (e.g. 2.55 s for the first `detects_the_lcd...` run, 1.31 s after). The machine is a shared task host, so run-to-run noise is real. `tv02_timing` and `candidates_cost_little_next_to_detect_all` loop internally, so they are not per-frame numbers.

## riscv64 test binary build

`cargo test --release --target riscv64gc-unknown-linux-musl --no-run` succeeded (rust-lld, per `.cargo/config.toml`; about 11.5 min cold).

- Binary (unittests `src/main.rs`): `target/riscv64gc-unknown-linux-musl/release/build/tailvision/b69a5515b3378753/out/tailvision-b69a5515b3378753`
- `ls -l`: 11 340 584 bytes
- `file`: ELF 64-bit LSB executable, UCB RISC-V, RVC, double-float ABI, version 1 (SYSV), statically linked, stripped
- For comparison, the x86 test binary is 13 702 352 bytes.
- Not run: no riscv64 machine was available here, and qemu timings are deliberately not recorded.

The board run needs this binary plus `tests/fixtures` copied to a scratch directory, since tests find fixtures via `CARGO_MANIFEST_DIR` baked in at build time (`/…/tests/fixtures/`). The scratch directory on the unit must therefore reproduce that absolute path (or the binary be rebuilt with a matching manifest dir). Write output goes to `<manifest dir>/target/...` too.

## LicheeRV Nano (C906) on tailvision-01

Not yet measured: tailvision-01 could not be reached from the farm when this was written.

To fill in: run the same tests, same commit, one at a time, 3 runs each, with the riscv64 binary above, and re-run the x86 table next to it.

## Live /shot.jpg and /debug.jpg

Not yet measured: tailvision-01 could not be reached from the farm when this was written.

To fill in: time and size of one `/shot.jpg` and one `/debug.jpg` from the running service (the Pi reference is above).
