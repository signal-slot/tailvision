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
