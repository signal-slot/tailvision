# Mutation testing: src/capture.rs and src/v4l2.rs

Host only, no camera. Nothing under src/, tests/ or Cargo.* was changed.

## Run

- Tool: `cargo-mutants 27.1.0`, installed with `cargo install --locked cargo-mutants --root "$TMPDIR/tools"`. There was no copy in `$CONNECTED_DEPS_DIR`.
- Command:
  ```
  cargo mutants --file src/capture.rs --file src/v4l2.rs --jobs 4 --timeout 120 --build-timeout 600 \
      --output $TMPDIR/mout -- --bin tailvision --test http_surface -- --skip screen::
  ```
- **Test scoping (deviation from the full `cargo test`).** The unscoped baseline takes about 156 s, and `screen::tests::*` alone takes about 150 s of that. A first full-suite attempt got through 12 of 118 mutants in 20 minutes, so I scoped the run to what can reach these two files:
  - the whole `tailvision` bin unit-test target, minus `screen::` (image processing, which never calls `capture` or `v4l2`);
  - the `http_surface` integration test, the only file under `tests/` that references `take_shot`, `list_formats` or `capture::`.
  - Skipped: `pi_*`, `image_lichee_*`, `lichee_*` and `setup_page`. They do not link against these modules' logic.
  - Baseline with this scope: 115 s build + 21 s test.
- Wall time: 32 m 50 s (118 mutants, 4 jobs, 8-core host).
- Counts: **118 mutants: 71 caught, 38 missed, 9 unviable, 0 timeouts** (src/capture.rs and src/v4l2.rs together).
- Ownership: src/capture.rs holds no video-recording code (it is a single-frame grab plus a YUYV to JPEG encoder), so real gaps are **unowned**. #495 does not apply.

## Result in short

- **2 real gaps**, both in capture.rs: the `choose_size` area ordering and the `encode_yuyv` stride check.
- **6 equivalent** mutants (1 in capture.rs, 5 in v4l2.rs).
- **30 not host-testable** (need a V4L2 device or a fake one): 12 in capture.rs, 18 in v4l2.rs. 11 of the capture.rs ones are in `take_shot`, whose pure decisions could be extracted into host-testable helpers.
- 2 + 6 + 30 = 38 survivors.
- Unviable (9): `Default::default()` replacements for types without `Default`. The list is at the end.

## Survivors

Class legend: **GAP** = real test gap, **EQUIV** = equivalent mutant, **NHT** = not host-testable (needs a real or fake `/dev/video*`).

### src/capture.rs (15 survivors)

| # | Line | Mutant | Class | Reason |
|---|------|--------|-------|--------|
| 1 | 104 | `*` -> `+` in `choose_size` (area key) | **GAP** | All test size lists have the same ordering by area and by w+h. A list where the two orderings differ would kill it. See G1. |
| 2 | 227 | `*` -> `+` in `encode_yuyv` (`stride < w * 2`) | **GAP** | No test uses a stride in `[w+2, 2w)`, so the "stride shorter than a row" check is only hit by stride 4 for w=4 (4 < 6 is also true). See G2. |
| 3 | 108 | match guard `sizes.contains(&w)` -> `false` in `choose_size` | EQUIV | If the exact size is offered, the fallback branch picks "largest of sizes that fit inside w x h". Every size that fits has area <= the exact size's area, with equality only for the exact size itself. The result is the same. |
| 4 | 86 | `formats_of` -> `Ok(vec![])` | NHT | Needs `enum_formats` to succeed, so it needs a device. The mutant only changes output for a working device. |
| 5 | 147 | `==` -> `!=` in `take_shot` (MJPG preference) | NHT | Format selection runs after `Device::open`. See seam note S1. |
| 6 | 148 | `==` -> `!=` in `take_shot` (YUYV fallback) | NHT | Same. |
| 7 | 160 | delete arm `(Some(w), Some(h))` in `take_shot` | NHT | Request-size pairing sits after `Device::open`. See S1. |
| 8 | 161 | delete arm `(None, None)` in `take_shot` | NHT | Same. |
| 9 | 171 | `!=` -> `==` (driver changed pixel format) in `take_shot` | NHT | Needs `set_format`. |
| 10 | 182 | `>=` -> `<` (skip-frame count) in `take_shot` | NHT | Skip loop is inline around `stream.next_frame`. See S1. |
| 11 | 182 | `&&` -> `\|\|` in `take_shot` | NHT | Same. |
| 12 | 182 | delete `!` (`!frame.is_empty()`) in `take_shot` | NHT | Same. |
| 13 | 185 | `+=` -> `-=` in `take_shot` | NHT | Same. |
| 14 | 185 | `+=` -> `*=` in `take_shot` | NHT | Same. |
| 15 | 189 | `==` -> `!=` (MJPG vs YUYV branch) in `take_shot` | NHT | Needs a device that delivers frames. |

### src/v4l2.rs (23 survivors)

| # | Line | Mutant | Class | Reason |
|---|------|--------|-------|--------|
| 16 | 183 | `\|` -> `^` (3 mutants, col 17/41/62) in `ioc` | EQUIV | The `dir<<30`, `size<<16`, `'V'<<8` and `nr` fields occupy disjoint bits, so `\|` and `^` give identical values. The ioctl-number tests already pin the results. |
| 17 | 191 | `\|` -> `^` in `iowr` (`IOC_READ \| IOC_WRITE`) | EQUIV | 2 and 1 are disjoint bits. |
| 18 | 337 | `\|` -> `^` in `start_stream` (`PROT_READ \| PROT_WRITE`) | EQUIV | 1 and 2 are disjoint bits. |
| 19 | 337 | `\|` -> `&` in `start_stream` (`PROT_NONE`) | NHT | Only matters when `mmap` is reached, which needs a driver that grants buffers. |
| 20-22 | 235 | `Device::fd` -> `-1` / `0` / `1` | NHT | Tests use a `/dev/null` fd, where every V4L2 ioctl fails (ENOTTY) whichever fd is used. A device is needed to tell them apart. |
| 23 | 248 | guard `raw_os_error()==Some(EINVAL)` -> `false` in `enum_formats` | NHT | Needs a driver that returns EINVAL at the end of the format list. `/dev/null` returns ENOTTY. |
| 24 | 274 | same guard -> `false` in `enum_framesizes` | NHT | Same. |
| 25 | 279 | `==` -> `!=` (`FRMSIZE_TYPE_DISCRETE`) in `enum_framesizes` | NHT | Needs a driver that fills the size union. |
| 26-28 | 296/297/298 | delete `width` / `height` / `pixelformat` field in `set_format` | NHT | Needs the S_FMT ioctl to succeed so the request can be inspected. |
| 29 | 318 | `==` -> `!=` (`req.count == 0`) in `start_stream` | NHT | Needs REQBUFS to succeed. |
| 30 | 343 | `==` -> `!=` (`p == MAP_FAILED`) in `start_stream` | NHT | Needs QUERYBUF and mmap. |
| 31-33 | 391 | `>` -> `==` / `<` / `>=` in `next_frame` (`poll` result) | NHT | Needs a pollable V4L2 fd. |
| 34 | 394 | `==` -> `!=` (`r == 0`, timeout) in `next_frame` | NHT | Same. |
| 35 | 401 | `!=` -> `==` (EINTR) in `next_frame` | NHT | Same, and EINTR cannot be injected portably. |
| 36 | 422 | `Drop for Stream` -> `()` | NHT | STREAMOFF, munmap and REQBUFS(0) are only observable against a real device. |

Row 16 stands for three mutants (three `|` -> `^` columns on line 183), so 15 + 23 = 38 survivors.

## Failing-test sketches for the real gaps (G = gap)

Neither gap has an owning open plan: capture.rs has no video-recording code, so **unowned**. Both go in `src/capture.rs` `mod tests`.

### G1: `choose_size` area key (`*` -> `+`, line 104)

- Test name: `choose_size_ranks_by_area_not_by_perimeter`
- Location: `src/capture.rs`, `mod tests`.
- Input: `let sizes = [(2000, 100), (1000, 500)];`. Areas are 200 000 and 500 000. Sums are 2100 and 1500.
- Assertions:
  - `choose_size(&sizes, None) == Some((1000, 500))`. The mutant picks (2000, 100).
  - `choose_size(&sizes, Some((2000, 600))) == Some((1000, 500))`. Both sizes fit, and the area winner is the fallback branch's answer.
- Both fail under the mutant.

### G2: `encode_yuyv` stride check (`w * 2` -> `w + 2`, line 227)

- Test name: `yuyv_rejects_stride_shorter_than_a_row_but_longer_than_w_plus_2`
- Location: `src/capture.rs`, `mod tests`.
- Input: `w=4, h=2` (a row is 8 bytes), `stride=6`, and a frame of `vec![0u8; 6 + 8]`, so the length check on line 230 passes. Use w=8 and stride 12 (a row is 16 bytes, w+2 = 10) if a case with more margin is wanted.
- Assertion: `encode_yuyv(&frame, 4, 2, 6, 80)` is `Err` and its message contains `"stride 6 is shorter"`.
- Under the mutant the check passes (6 >= 6), and `row[..w*2]` then slices a 6-byte chunk out of bounds, which is a panic instead of an `Err`. The test therefore fails the mutant run.

## Seam note for the not-host-testable `take_shot` mutants (S1)

Rows 5-15 survive only because the pure decisions in `take_shot` run after `Device::open`, and no test can supply a device. These are not gaps in the current tests' reach, but they are cheap to cover if the owner of capture.rs extracts three helpers. This is a suggestion only. No code was changed here.

- `pick_format(&[FormatInfo]) -> Option<&FormatInfo>` (MJPG, then YUYV, else None). It kills rows 5 and 6.
- `want_size(Option<u32>, Option<u32>) -> Result<Option<(u32, u32)>>` (both, neither, or an error for one). It kills rows 7 and 8.
- `skip_until_keepable(frames: impl Iterator<Item = Vec<u8>>, skip: u32) -> (Vec<u8>, u32)`. It kills rows 10-14.

A test sketch for the third: `skip_frames = 2`, frames `[x, x, empty, x]` gives `frames_skipped == 3` and returns the last frame. An empty frame is skipped even when `skip` is 0.

Rows 19-36 (v4l2.rs) need a V4L2 device. `vivid` or `v4l2loopback` on a CI host would cover most of them, but that is not a host unit test. The CSI / libcamera path is not in these files' mutants at all.

## Unviable mutants (9, not counted as survivors)

- capture.rs: `formats_of`, `list_formats` -> `Ok(vec![Default::default()])`; `take_shot` -> `Ok(Default::default())`; `timeout_hint` -> `Default::default()`.
- v4l2.rs: `Device::open`, `Device::enum_formats`, `Device::start_stream`, `Stream::next_frame` (`Ok(Default::default())`); `new_buffer` -> `Default::default()`.

## capture.rs re-measured at 80c7f79 (plan #600)

cargo-mutants 27.1.0, `--file src/capture.rs -j2 --timeout 120 -- --bin tailvision capture::`. Host only; nothing ran on a board. Lines are from 80c7f79, so survivors are matched by function.

| | mutants | caught | missed | unviable |
|---|---|---|---|---|
| before (tests at 80c7f79) | 69 | 51 | 13 | 5 |
| after (+2 tests) | 69 | 52 | 12 | 5 |

New tests in `mod tests`: `choose_size_ranks_by_area_not_by_perimeter` (G1) and `yuyv_rejects_stride_shorter_than_a_row_but_longer_than_w_plus_2` (G2). G1 failed first: the `*` -> `+` mutant in `choose_size` was MISSED before and is CAUGHT after.

G2: `encode_yuyv` has since been refactored (`row_bytes = w.checked_mul(2)`, check `stride < row_bytes`), so the `w * 2` vs `w + 2` mutant no longer exists and cargo-mutants does not generate it. The test cannot fail first against the current code. It is kept as a regression test and was run against the old expression by hand reasoning only (the old `w + 2` check let stride 6 through, then sliced out of bounds); that old form was not rebuilt. Verdict: gap closed by the refactor, test added.

Verdict per remaining survivor (12, all in capture.rs; v4l2.rs not touched):

| Mutant (function) | Verdict |
|---|---|
| `formats_of` -> `Ok(vec![])` | device-only: needs a V4L2 device |
| `choose_size` match guard `sizes.contains(&w)` -> `false` | EQUIV: the fallback branch picks the largest size that fits, which is the exact size when it is offered |
| `take_shot` `==`/`!=` at the three comparisons (161, 162, 200), `!=` at 185 | device-only: decisions after `Device::open` |
| `take_shot` delete arms `(Some(w), Some(h))`, `(None, None)` | device-only: same; the `_` arm covers them without a device |
| `open_camera` delete arms ENODEV/ENXIO, EBUSY, EACCES/EPERM | device-only: errno mapping of `Device::open`; the fallback arm gives a generic error, message text differs |
| `open_camera` delete arm `ErrorKind::PermissionDenied` | device-only: same (overlaps the EACCES arm) |

Suggestion for the planner (not done, outside contract): extract the `take_shot` decisions and the errno-to-message mapping of `open_camera` into pure helpers to make these testable on the host.

## Re-measured at 9b2e5fc (2026-12-25, plan #604, item capture-gaps)

Host only; nothing ran on a board or a V4L2 device. cargo-mutants 27.1.0, `mutants --file src/capture.rs --file src/v4l2.rs -j 1 --timeout 120 -- --bin tailvision -- capture:: v4l2::`, `CARGO_PROFILE_DEV_DEBUG=0`. Line numbers are from 9b2e5fc, so survivors are matched by function.

Method notes:

- The run was split into four `--shard k/4` runs, each with its own `CARGO_TARGET_DIR`. A first attempt with `-j 2` and one shared target dir gave false MISSED results (e.g. `FourCC::code -> 0`, which the tests do catch) and was discarded. Four shards at once ran out of memory on the 8 GB host (SIGKILL in rustc), so two ran at a time.
- "Before" is the unmodified tip. "After" for src/capture.rs is a full re-run of that file on the edited tree. src/v4l2.rs was not re-run in full: its "derived after" numbers below counted mutants that targeted runs showed caught by tests added to src/v4l2.rs. Those tests were later removed (plan #600 keeps src/v4l2.rs unchanged), so the v4l2.rs "after" rows are void: v4l2.rs is at its "before" numbers (305 / 194 / 81 / 1 / 29) and the mutants in the table below marked REOPENED are open again.

| | mutants | caught | missed | timeout | unviable |
|---|---|---|---|---|---|
| src/capture.rs before | 69 | 53 | 11 | 0 | 5 |
| src/capture.rs after (re-run) | 81 | 72 | 3 | 0 | 6 |
| src/v4l2.rs before | 305 | 194 | 81 | 1 | 29 |
| src/v4l2.rs after (derived) | 305 | 199 | 76 | 1 | 29 |
| **both before** | 374 | 247 | 92 | 1 | 34 |
| **both after** | 386 | 271 | 79 | 1 | 35 |

capture.rs grew by 12 mutants because five pure helpers were extracted (below). The earlier handoff's G1 and G2 tests are already in the tree.

### Production change (seams, behaviour unchanged)

In src/capture.rs only, to make the decisions in `take_shot` and `open_camera` testable without a device: `pick_format` (MJPG, then YUYV, else the "neither MJPG nor YUYV (has: ...)" error), `want_size` (width and height together or neither), `check_driver_format`, `frame_to_jpeg` (MJPG goes through `ensure_dht`, YUYV through `encode_yuyv`) and `open_error_message` (errno and `ErrorKind` to the plain sentence). Messages and control flow are the same as before. No fault was found in production code.

### New tests

- src/capture.rs: `pick_format_prefers_mjpg_then_yuyv_and_names_what_is_offered`, `want_size_needs_both_sides_or_neither`, `driver_changing_the_pixel_format_is_an_error`, `frame_to_jpeg_takes_the_mjpg_path_only_for_mjpg`, `open_errors_map_to_plain_sentences`.
- src/v4l2.rs: none. Tests for `m2m::wait`, `m2m::set_frame_rate` and `CID_MPEG_VIDEO_BITRATE_PEAK` (and later an EINTR test) were added and then removed again, because plan #600 must leave src/v4l2.rs unchanged. The v4l2.rs survivors they caught are open again (REOPENED below).
- Failing-first: the mutants listed as CAUGHT-NOW below were MISSED in the before run on the same code and are caught after. For the capture.rs helpers the pre-extraction mutants were MISSED and the equivalent mutants in the helpers are caught.

### Verdict per survivor

src/capture.rs (11 before, 3 after):

| Survivor (function) | Verdict |
|---|---|
| `take_shot` `==`/`!=` in the MJPG preference and the YUYV fallback (2) | CAUGHT-NOW (`pick_format` test) |
| `take_shot` delete arm `(Some(w), Some(h))` | CAUGHT-NOW (`want_size` test) |
| `take_shot` `!=` -> `==` (driver changed pixel format) | CAUGHT-NOW (`check_driver_format` test) |
| `take_shot` `==` -> `!=` (MJPG vs YUYV branch) | CAUGHT-NOW (`frame_to_jpeg` test) |
| `open_camera` delete arm ENODEV/ENXIO, EBUSY, `ErrorKind::PermissionDenied` (3) | CAUGHT-NOW (`open_errors_map_to_plain_sentences`) |
| `open_camera` delete arm EACCES/EPERM (now in `open_error_message`) | EQUIV: EACCES and EPERM map to `ErrorKind::PermissionDenied`, whose arm gives the same sentence |
| `choose_size` guard `sizes.contains(&w)` -> `false` | EQUIV: the fallback picks the largest size that fits, which is the exact size when offered |
| `formats_of` -> `Ok(vec![])` | device-only: needs `enum_formats` to succeed on a real device (an fd that is not a V4L2 node fails with ENOTTY) |

src/v4l2.rs (81 before; the tests that took it to 76 were removed, so it is 81 again):

| Survivor (function) | Count | Verdict |
|---|---|---|
| `ioc` and `iowr` `\|` -> `^` | 4 | EQUIV: the OR-ed fields occupy disjoint bits |
| `m2m::check_m2m_caps` `\|` -> `^` | 2 | EQUIV: the OR-ed capability flags are distinct bits |
| `Device::start_stream` `\|` -> `^` (PROT_READ\|PROT_WRITE) | 1 | EQUIV: disjoint bits |
| `wait_readable` `>` -> `>=` on `r > 0` | 1 | EQUIV: `r == 0` returns above, so `r >= 0` and `r > 0` agree in that branch |
| `m2m::wait` -> `Ok(1)` / `Ok(-1)`, `>=` -> `<` | 3 | REOPENED (the pipe test was removed to keep v4l2.rs out of scope; host-testable) |
| `m2m::set_frame_rate` `==` -> `!=` | 1 | REOPENED (the zero-fraction test was removed; host-testable) |
| `CID_MPEG_VIDEO_BITRATE_PEAK` `+` -> `-` | 1 | REOPENED (the constant assert was removed; host-testable) |
| `m2m::wait` `!=` -> `==` on EINTR | 1 | device-only / not deterministic on the host: needs a signal delivered while poll blocks |
| `Device::enum_formats`, `enum_framesizes` EINVAL guard -> `false` | 2 | device-only: the end-of-list EINVAL comes from a driver |
| `Device::start_stream` `==`/`!=` (2) and `\|` -> `&` (PROT_NONE) | 3 | device-only: after `REQBUFS`/`QUERYBUF` succeeded, mmap needs granted buffers |
| `m2m::Encoder::*`: `configure` (19), `next_packet` (23), `map`, `allocate`, `queue_frame_with`, `queue_dmabuf`, `reclaim_output`, `free_output`, `stream_on`, `request`, `control`, `set_control`, `queue_capture`, `output_format`, `capture_format`, `fd`, `Drop` | 62 | device-only: every one needs a real V4L2 mem-to-mem encoder node (ioctls, mmap'ed buffers, dequeue flags). `vivid`-class or loopback devices do not provide M2M encoders; a fake-ioctl seam would be a larger refactor than this item allows |

### For the planner (not done, outside the contract)

- The 62 `m2m::Encoder` survivors dominate what is left. Covering them on the host needs an ioctl trait or fd seam in `m2m::Encoder`, or a run on a board with a hardware encoder.
- The reflexive `-j 2` with a shared `CARGO_TARGET_DIR` produces false MISSED results; plans that scope with `-j N` need one target dir per job, or `--shard` runs.

## src/v4l2.rs re-measured at 66f4638 (2026-12-26, plan #604, item v4l2-rest)

Host only; nothing ran on a board or a V4L2 device. cargo-mutants 27.1.0, `mutants -C --bin=tailvision --file src/v4l2.rs --shard k/2 -j 1 --timeout 120 -- --bin tailvision -- v4l2::` (two shards, each with its own `CARGO_TARGET_DIR`), `CARGO_PROFILE_DEV_DEBUG=0`. Survivors are matched by function; line numbers are from 66f4638.

| | mutants | caught | missed | timeout | unviable |
|---|---|---|---|---|---|
| before (tip 66f4638) | 305 | 196 | 79 | 1 | 29 |
| after (one new test) | 305 | 197 | 78 | 1 | 29 |

"After" is derived: the one mutant the new test targets (`m2m::wait` EINTR guard) was MISSED in the full run, and the test fails when that mutant is applied by hand (`!=` -> `==`); the rest was not re-run.
This full run was made with those tests present. They were removed afterwards (plan #600: src/v4l2.rs stays unchanged), so the 'after' column here and the verdict table below describe the tree with the tests; the mutants they catch are REOPENED.

Removed again (not in the tree): `m2m::tests::wait_retries_after_a_signal_interrupts_the_poll`. A thread blocks in `wait` on an empty pipe, the test sends it SIGUSR2 (no-op handler, no SA_RESTART) so poll returns EINTR, checks the wait did not end, then writes a byte and expects `POLLIN`. With the guard inverted the wait returns the EINTR error and the test fails.

No production code changed. No fault was found.

### Verdict per survivor (78 after)

| Survivor (function) | Count | Verdict |
|---|---|---|
| `ioc` `\|` -> `^` (3), `iowr` `\|` -> `^` (1) | 4 | EQUIV: the OR-ed fields occupy disjoint bits |
| `m2m::check_m2m_caps` `\|` -> `^` | 2 | EQUIV: distinct capability bits |
| `Device::start_stream` `\|` -> `^` (PROT_READ\|PROT_WRITE) | 1 | EQUIV: disjoint bits |
| `wait_readable` `>` -> `>=` on `r > 0` | 1 | EQUIV: `r == 0` returns earlier, so the two agree in that branch |
| `poll_timeout_ms` -> `-1` | 1 (timeout) | DETECTED: the mutant makes poll block forever, so the tests hang until the 120 s limit; cargo-mutants lists it as TIMEOUT, not as a survivor |
| `m2m::wait` `!=` -> `==` on EINTR | 1 | REOPENED (the signal test was removed; host-testable) |
| `Device::enum_formats`, `enum_framesizes` EINVAL guard -> `false` | 2 | device-only: the end-of-list EINVAL comes from a V4L2 driver |
| `Device::start_stream` `==`/`!=` (2), `\|` -> `&` (PROT_NONE) | 3 | device-only: after REQBUFS/QUERYBUF succeeded, mmap needs granted buffers |
| `m2m::Encoder::*` (`fd`, `configure` incl. the struct-field deletions, `request`, `map`, `allocate`, `queue_capture`, `stream_on`, `output_format`, `capture_format`) and `<impl Drop for Encoder>::drop` | 65 | device-only: each needs a real V4L2 mem-to-mem encoder node (ioctls, mmap'ed buffers). Covering them needs an ioctl/fd seam in `m2m::Encoder`, a larger refactor than this item allows, or a board with a hardware encoder |

Remaining after (with the tests present; they were removed, see above): 78 missed = 8 EQUIV + 5 device-only `Device` mutants + 65 device-only `m2m::Encoder` mutants. With the tests removed, 6 more (the `m2m::wait` x4 incl. EINTR, `set_frame_rate`, `CID_MPEG_VIDEO_BITRATE_PEAK`) are REOPENED and host-testable. The 1 timeout is detected by hang.

### For the planner (not done)

- An ioctl/fd trait seam in `m2m::Encoder` would let about 60 of the 65 device-only mutants be tested on the host; separate item.
- Two shards at a time took about 80 minutes each on this host; the first builds are slow (200-300 s) and mutant runs are mostly 10 s.

## src/v4l2.rs re-measured at 3a7bf31, after the FakeKernel tests (2026-12-29, plan #604, item m2m-measure)

Host only; nothing ran on a board or a V4L2 device. No code changed. The FakeKernel seam and its tests (m2m-seam, m2m-tests-setup, m2m-tests-encode) are in this tree.

Command (cargo-mutants 27.1.0, installed with `cargo install cargo-mutants --version 27.1.0 --locked --root $CONNECTED_DEPS_DIR/cm`), run for k = 0, 1, 2 in parallel, each with its own target dir:

```
CARGO_PROFILE_DEV_DEBUG=0 CARGO_TARGET_DIR=<own dir per shard> \
  $CONNECTED_DEPS_DIR/cm/bin/cargo-mutants mutants -C --bin=tailvision --file src/v4l2.rs \
  --shard k/3 -j 1 --timeout 120 -- --bin tailvision -- v4l2::
```

Commit: 3a7bf31 (tip of main when the item started). Survivors are matched by function; line numbers are from 3a7bf31. Each shard took about 25 minutes.

| v4l2.rs | mutants | caught | missed | timeout | unviable |
|---|---|---|---|---|---|
| before (66f4638, with the removed EINTR test) | 305 | 197 | 78 | 1 | 29 |
| after (3a7bf31) | 305 | 259 | 16 | 1 | 29 |
| after the BITRATE_PEAK test (plan #604, v4l2-bitrate-peak; counts adjusted from the verdict rows, not a full re-run) | 305 | 261 | 14 | 1 | 29 |

m2m (`m2m::` and `m2m::Encoder`, 177 mutants in the list): before, 65 device-only survivors plus the 4 `m2m::wait`/`set_frame_rate`/`BITRATE_PEAK` items that were reopened. After, 4 missed (`check_m2m_caps` x2, `Encoder::map`, `Encoder::next_packet`, all `|` -> `^`, all equivalent). The rest of the m2m mutants are caught or unviable. The `BITRATE_PEAK` constant is outside the `m2m` module path in the mutant name (`replace + with -`, no function), so it is counted in the non-m2m rows below.

### Verdict per survivor (16 missed, 1 timeout at 3a7bf31; 14 missed after the BITRATE_PEAK test)

| Survivor (function) | Count | Verdict |
|---|---|---|
| `ioc` `\|` -> `^` (215:17, 215:62), `iowr` `\|` -> `^` (223:18) | 3 | EQUIVALENT: the OR-ed fields occupy disjoint bits, so `\|` and `^` agree |
| `wait_readable` `>` -> `>=` on `r > 0` (420) | 1 | EQUIVALENT: `r == 0` returns earlier, so the branches agree |
| `m2m::check_m2m_caps` `\|` -> `^` (2067, 2068) | 2 | EQUIVALENT: distinct capability bits |
| `m2m::Encoder::map` `\|` -> `^` (PROT_READ\|PROT_WRITE, 2451) | 1 | EQUIVALENT: disjoint bits |
| `m2m::Encoder::next_packet` `\|` -> `^` (POLLERR\|POLLHUP, 2747) | 1 | EQUIVALENT: disjoint bits (same finding as m2m-tests-encode) |
| `Device::start_stream` `\|` -> `^` (PROT_READ\|PROT_WRITE, 578) | 1 | EQUIVALENT: disjoint bits |
| `Device::start_stream` `\|` -> `&` (PROT_NONE, 578) | 1 | device-only: after REQBUFS/QUERYBUF succeeded, mmap needs buffers a real driver grants; no host fake exists for `Device` |
| `Device::start_stream` `==` -> `!=` (559, 584) | 2 | device-only: `req.count == 0` and `p == MAP_FAILED` need a driver that grants zero buffers or fails mmap |
| `Device::enum_formats`, `Device::enum_framesizes` EINVAL guard -> `false` (514, 537) | 2 | device-only: the end-of-list EINVAL comes from a V4L2 driver |
| `CID_MPEG_VIDEO_BITRATE_PEAK` `+` -> `-` and `+` -> `*` (1763) | 2 | CAUGHT since plan #604 (v4l2-bitrate-peak; see the last section). Was a host-testable gap: nothing asserted the control id value (the FakeKernel does not check it). A one-line `assert_eq!(CID_MPEG_VIDEO_BITRATE_PEAK, 0x0099_0900 + 208)`-style test, or a fake that records the SET_CTRL id, closes it. Not done here (non-goal: no code changes) |
| `poll_timeout_ms` -> `-1` (346) | 1 (timeout) | DETECTED by hang: the mutant makes poll block forever and the tests hit the 120 s limit; cargo-mutants lists it as TIMEOUT |

Totals of the 16 missed at 3a7bf31: 9 EQUIVALENT, 5 device-only, 2 host-testable (the BITRATE_PEAK constant). With those 2 now caught: 305 mutants = 261 caught + 14 missed (9 EQUIVALENT, 5 device-only, 0 open host-testable) + 1 timeout + 29 unviable. All other mutants are caught or unviable.

### Notes for the planner

- Flaky test (from m2m-tests-encode, not fixed here): `next_frame_fails_before_calling_the_closure_and_drop_unmaps` can fail when a parallel test's FakeKernel mmap reuses the address the test probes with `msync` after the stream drops. It did not fail in this run (baselines passed in all three shards).
- Each shard built in 6-30 s per mutant and tested in under 30 s; the whole run took about 27 minutes with three shards at once on 8 cores.

### BITRATE_PEAK closed (plan #604, item v4l2-bitrate-peak)

Host only; nothing ran on a board. Production code unchanged: `CID_MPEG_VIDEO_BITRATE_PEAK` is not used by the encoder, so the FakeKernel cannot see it. The new test `m2m::tests::peak_bitrate_control_id_matches_the_kernel_header` asserts the value (0x0099_09d0 = CODEC_BASE + 208) and its place next to `CID_MPEG_VIDEO_BITRATE`. cargo-mutants 27.1.0 (`-f src/v4l2.rs -j 1 -C --bin=tailvision -- --bin tailvision v4l2::`): the regex `BITRATE_PEAK` does not match these mutants (the mutant name is `replace + with -` with no function, and the file filter does not carry the constant's name), so they were selected by position with `--re '1782:65'`. Both `+` -> `-` and `+` -> `*` at 1782:65 are caught (15 mutants matched in that run, 15 caught; the 13 others are unrelated and were caught too). The two host-testable gaps above are closed. Figures after the test: 261 caught, 14 missed, 1 timeout, 29 unviable = 305, with 0 open host-testable gaps (the figures are derived from the verdict rows plus the targeted run, tip 3a7bf31 plus the merged test).
