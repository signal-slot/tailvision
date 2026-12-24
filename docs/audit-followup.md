# Audit follow-up

Re-review of the files that [docs/host-audit.md](host-audit.md) hands off
([Handoffs](host-audit.md#handoffs)) as holding faults F8 (`src/capture.rs`),
F11, F12 and F13. The original text of those four findings was never
written down and is lost. These sections are therefore **fresh
re-reviews**, not a transcription of the earlier ones. Finding numbers
here do not map back to F8/F11/F12/F13.

**NOTHING was run on a board.** Neither a Raspberry Pi Zero nor a
LicheeRV Nano was used. Every result here is a host unit test or a
static reading of the code. Behaviour on a board (camera, USB gadget,
touch, LED, supervisor) stays unverified on hardware.

## Scope

- `src/capture.rs`
- `src/v4l2.rs`
- `src/mjpeg.rs`
- `src/lens.rs`
- `src/touch.rs`
- `src/gadget.rs`
- `src/led.rs`
- `src/supervisor.rs`

Fixes are made in these files only.

## Method

Manual review of each file against four fault classes:

1. Unchecked sizes and strides from the driver or kernel.
2. Panics on bad input.
3. Resource leaks (file descriptors, mappings, child processes, tasks).
4. Blocking calls inside async code.

Each fix comes with a host unit test in that file's `#[cfg(test)]`
module. A suspected fault that is not real is recorded as not-a-fault.

The gate every change passes:

```
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release --target arm-unknown-linux-musleabihf
cargo build --release --target riscv64gc-unknown-linux-musl
```

Every change states that it was not run on a board.

## Entry template

```
### <short title>

- Finding:
- Fault class: unchecked size/stride | panic on bad input | resource leak | blocking in async
- Verdict: fixed | not-a-fault
- Host unit test:
- Commit:
```

## src/capture.rs

### Unbounded empty-frame loop

- Finding: `take_shot` loops for ever when the camera only delivers empty buffers; `frames_skipped += 1` can also overflow.
- Fault class: blocking in async / resource exhaustion (busy camera)
- Verdict: fixed
- Host unit test: `grab_frame_gives_up_on_endless_empty_frames`
- Commit: `7a1f370`

### YUYV size arithmetic wraps on 32-bit

- Finding: `encode_yuyv` computes width, stride and height byte counts in unchecked `usize`. On 32-bit ARM `stride*(h-1)` wraps (stride 131072, height 32769), a short frame passes the length check and the row slice panics.
- Fault class: unchecked size/stride
- Verdict: fixed
- Host unit test: `yuyv_length_check_does_not_wrap_on_32_bit` (also run under qemu-arm-static: fails without the fix, passes with it)
- Commit: `7a1f370`

### Capacity before the u16 JPEG limit check

- Finding: `Vec::with_capacity(w*h*3)` before the limit check. The length check already bounds `w*h` by `frame.len()/2`, so capacity is at most 1.5x the frame and cannot overflow.
- Fault class: unchecked size/stride
- Verdict: not-a-fault
- Host unit test: none (nothing to fix)
- Commit: `7a1f370`

### Blocking ioctl/poll in async code

- Finding: `take_shot`/`list_formats` block. The file has no async fns and both callers in `src/main.rs` use `tokio::task::spawn_blocking`.
- Fault class: blocking in async
- Verdict: not-a-fault
- Host unit test: none (nothing to fix)
- Commit: `7a1f370`

### fd, mmap or child leak on error paths

- Finding: `Device` and `Stream` release fd and mappings in `Drop`; the CSI path's child process is owned by `src/libcamera.rs`.
- Fault class: resource leak
- Verdict: not-a-fault
- Host unit test: none (nothing to fix)
- Commit: `7a1f370`

### MJPEG frame passed to `ensure_dht` unvalidated

- Finding: `mjpeg::ensure_dht` must handle arbitrary or truncated bytes. Resolved by the `src/mjpeg.rs` re-review (`490730e`): it is panic-free. Handoff, resolved.
- Fault class: panic on bad input
- Verdict: not-a-fault in this file (handoff)
- Host unit test: none in this file
- Commit: `7a1f370`

### Buffer index from VIDIOC_DQBUF

- Finding: `Stream::next_frame` indexed `self.maps` unchecked. Resolved by the `src/v4l2.rs` re-review (`94235eb`). Handoff, resolved.
- Fault class: unchecked size/stride
- Verdict: not-a-fault in this file (handoff)
- Host unit test: none in this file
- Commit: `7a1f370`

## src/v4l2.rs

### Unmapped buffer index from VIDIOC_DQBUF

- Finding: `Stream::next_frame` indexed `self.maps[buf.index]` with a driver-supplied index, so an out-of-range index panicked and left the buffer dequeued. Now returns `InvalidData`.
- Fault class: unchecked size/stride
- Verdict: fixed
- Host unit test: `frame_span_rejects_an_unmapped_buffer_index_and_clamps_bytesused`
- Commit: `94235eb`

### `bytesused` larger than the mapping

- Finding: Already clamped to the mapped length before `from_raw_parts`; kept, now in `frame_span` and covered by the same test.
- Fault class: unchecked size/stride
- Verdict: not-a-fault
- Host unit test: none (nothing to fix)
- Commit: `94235eb`

### Leaks when `start_stream` fails part-way

- Finding: The `Stream` is built before the loop, so its `Drop` munmaps every mapping made so far and frees buffers with REQBUFS(0); STREAMOFF runs only after a successful STREAMON.
- Fault class: resource leak
- Verdict: not-a-fault
- Host unit test: none (nothing to fix)
- Commit: `94235eb`

### QUERYBUF `length`/`offset` used for mmap

- Finding: mmap rejects a zero or bad length/offset; every frame slice is clamped to the mapped length; off_t is 64-bit on musl.
- Fault class: unchecked size/stride
- Verdict: not-a-fault
- Host unit test: none (nothing to fix)
- Commit: `94235eb`

### `set_format` returns driver values unchecked

- Finding: v4l2.rs only returns them; stride and frame length are checked where used (`encode_yuyv`).
- Fault class: unchecked size/stride
- Verdict: not-a-fault
- Host unit test: none (nothing to fix)
- Commit: `94235eb`

### `enum_formats`/`enum_framesizes` loop until EINVAL

- Finding: That is the ioctl contract; FrmSizeEnum union members are all u32; a description without NUL becomes an empty string.
- Fault class: panic on bad input
- Verdict: not-a-fault
- Host unit test: none (nothing to fix)
- Commit: `94235eb`

### Blocking poll/DQBUF in async code

- Finding: No async code in v4l2.rs; its only caller `capture::take_shot` runs under `spawn_blocking`.
- Fault class: blocking in async
- Verdict: not-a-fault
- Host unit test: none (nothing to fix)
- Commit: `94235eb`

### Requeue error after the callback drops the frame

- Finding: The error is returned; later DQBUF/poll report the shrunken queue.
- Fault class: resource leak
- Verdict: not-a-fault
- Host unit test: none (nothing to fix)
- Commit: `94235eb`

### `encode_yuyv` stride overflow on 32-bit

- Finding: `stride * (h - 1)` can overflow `usize`. Resolved in `src/capture.rs` by `7a1f370`. Handoff, resolved.
- Fault class: unchecked size/stride
- Verdict: not-a-fault in this file (handoff)
- Host unit test: none in this file
- Commit: `94235eb`

Also in `3a70e49`: M2M encoder support (`v4l2::m2m`). It is a feature commit, not a finding, and was not run on a Pi.

## src/mjpeg.rs

### EOI or stuffed FF00 read as a length-bearing segment

- Finding: In `ensure_dht`, EOI (FFD9) and stuffing (FF00) before SOS were treated as segments, so the next two bytes were read as a length and the walk could land on a later FFDA and splice tables after the end of the image.
- Fault class: panic on bad input
- Verdict: fixed
- Host unit test: `eoi_or_stuffed_zero_before_sos_is_not_read_as_a_segment`
- Commit: `490730e`

### Segment length 0 or 1

- Finding: The walk always advances by at least 2 and the next position is not 0xFF, so the frame is returned unchanged (covered by `degenerate_inputs_pass_through_without_panic`).
- Fault class: panic on bad input
- Verdict: not-a-fault
- Host unit test: none (nothing to fix)
- Commit: `490730e`

### Length past end, truncated, empty or garbage input, `i + 2 + len` overflow

- Finding: Every index is behind the `i + 4 <= len` bound and the length is a u16; existing tests cover truncation at every byte and random garbage.
- Fault class: panic on bad input
- Verdict: not-a-fault
- Host unit test: none (nothing to fix)
- Commit: `490730e`

### Forged sizes causing huge allocations

- Finding: Only allocation is `frame.len() + 420` bytes; tables are constants.
- Fault class: unchecked size/stride
- Verdict: not-a-fault
- Host unit test: none (nothing to fix)
- Commit: `490730e`

### Blocking work in async code, leaks

- Finding: Pure synchronous byte functions with no IO; the caller decides threading.
- Fault class: blocking in async
- Verdict: not-a-fault
- Host unit test: none (nothing to fix)
- Commit: `490730e`

## src/lens.rs

### Non-finite or degenerate λ

- Finding: `Lens::new`/`with_lambda` with NaN/inf λ, or a λ making `f_out <= 0`, gave a zero/negative/NaN `f_out`, so `distort` divided by zero and `undistort_image` warped with NaN coordinates. Now treated as no correction (λ = 0).
- Fault class: unchecked size/stride
- Verdict: fixed
- Host unit test: `bad_lambda_gives_a_finite_identity_lens`
- Commit: `f4191f2`

### Bad scale factor in `Lens::scaled`

- Finding: k of 0, negative or non-finite made `f = 0` and `cx/f` NaN, poisoning `measure_once`.
- Fault class: unchecked size/stride
- Verdict: fixed
- Host unit test: `scaled_by_a_bad_factor_keeps_the_lens`
- Commit: `f4191f2`

### `undistort` denominator reaches zero

- Finding: `1 + λρ²` reaches zero or goes negative far outside the frame, giving inf or a flipped point. Floored at 1e-3.
- Fault class: panic on bad input
- Verdict: fixed
- Host unit test: `undistort_stays_finite_where_the_denominator_vanishes`
- Commit: `f4191f2`

### `Profile::at` with zero size or crop outside sensor

- Finding: Already guarded; covered by `degenerate_crops_and_sizes_stay_finite`.
- Fault class: unchecked size/stride
- Verdict: not-a-fault
- Host unit test: none (nothing to fix)
- Commit: `f4191f2`

### `measure` and helpers on blank, tiny or empty inputs

- Finding: Guarded (contrast check, `MIN_POINTS`, `n.max(1)`); existing tests cover them.
- Fault class: panic on bad input
- Verdict: not-a-fault
- Host unit test: none (nothing to fix)
- Commit: `f4191f2`

### `undistort_image` table indexing

- Finding: Output size equals input; `warp_with` bounds-checks.
- Fault class: panic on bad input
- Verdict: not-a-fault
- Host unit test: none (nothing to fix)
- Commit: `f4191f2`

### `measure` is synchronous and CPU-heavy

- Finding: Canny, resize, about 100 cost evaluations. The callers in `src/main.rs` (`Camera::calibrate` and its helpers) now run it only through a `tokio::task::spawn_blocking` helper Handoff, closed. Checked on the host only; not run on a board.
- Fault class: blocking in async
- Verdict: not-a-fault in this file (handoff)
- Host unit test: `measure_blocking_tests::lens_measure_runs_off_the_runtime_thread` in `src/main.rs`
- Commit: `f4191f2` (finding); closing commit: `a7ceef2`

## src/touch.rs

### Empty screenshot gives NaN

- Finding: `ScreenGeometry::screenshot_to_screen` with a zero-dimension `output_size` passed the range check at (0,0) and divided 0/0, handing a NaN fraction to the digitizer. Now an error.
- Fault class: panic on bad input
- Verdict: fixed
- Host unit test: `empty_screenshot_is_an_error_not_nan`
- Commit: `a18caae`

### `frame_to_screen` with NaN, inf or out-of-frame input

- Finding: Fails the `contains()` checks; a degenerate quad bails; projected NaN fails the range check. Covered by `out_of_range_and_non_finite_points_are_rejected`.
- Fault class: panic on bad input
- Verdict: not-a-fault
- Host unit test: none (nothing to fix)
- Commit: `a18caae`

### `to_digitizer` clamping

- Finding: `clamp(0,1)` precedes the cast; NaN casts to 0; the result never exceeds `TOUCH_MAX`. Covered by `digitizer_clamps_and_hits_extremes`.
- Fault class: unchecked size/stride
- Verdict: not-a-fault
- Host unit test: none (nothing to fix)
- Commit: `a18caae`

### Step counts and durations for tap/swipe

- Finding: touch.rs has no fd, sleep, write or async code. Duration and step bounds belong to `src/gadget.rs` and the MCP tap/swipe handler. The handler's `duration_ms` clamp (50..10000 ms) and the swipe step count (4..=120, `gadget::swipe_steps`) are now tested Handoff, closed. Checked on the host only; not run on a board.
- Fault class: unchecked size/stride
- Verdict: not-a-fault in this file (handoff)
- Host unit test: `gesture_bound_tests::swipe_duration_default_and_clamp`, `gesture_bound_tests::tap_hold_default_and_cap`, `gesture_bound_tests::swipe_steps_bounded_for_every_clamped_duration` in `src/main.rs`
- Commit: `a18caae` (finding); closing commit: `23d1d40`

## src/gadget.rs

### HID report write blocks for ever

- Finding: `Gadget::send` did a blocking write to `/dev/hidg*`, which never returns when the host is attached but does not poll the endpoint, holding the gadget lock and a blocking thread so every later tap/swipe/key/type_text hung. Now opened O_NONBLOCK and polled for POLLOUT up to `REPORT_TIMEOUT` (2 s), then fails with "timed out".
- Fault class: blocking in async / resource leak
- Verdict: fixed
- Host unit test: `hid_write_to_a_host_that_does_not_read_times_out` (normal path: `hid_write_with_room_goes_through`)
- Commit: `9196389`

### `tap`/`swipe`/`key`/`type_text` sleep

- Finding: `std::thread::sleep` inside; all four are sync fns and `main.rs` runs them via `spawn_blocking`.
- Fault class: blocking in async
- Verdict: not-a-fault
- Host unit test: none (nothing to fix)
- Commit: `9196389`

### `start_console_login` uses `Path::exists` in an async fn

- Finding: A single stat of a /dev node; sleeps use `tokio::time::sleep`.
- Fault class: blocking in async
- Verdict: not-a-fault
- Host unit test: none (nothing to fix)
- Commit: `9196389`

### Non-ASCII or unknown characters in `ascii_to_usage`/`key_name_to_usage`/`type_text`

- Finding: They map to `None` and are skipped; no arithmetic leaves the matched ASCII ranges; "f0"/"f13"/"f999" return `None`.
- Fault class: panic on bad input
- Verdict: not-a-fault
- Host unit test: none (nothing to fix)
- Commit: `9196389`

### `key_report` index past the 8-byte report

- Finding: Keys are capped with `take(6)` into `r[2..8]`.
- Fault class: unchecked size/stride
- Verdict: not-a-fault
- Host unit test: none (nothing to fix)
- Commit: `9196389`

### `hidg_node` parses a driver-supplied dev file

- Finding: A missing colon or non-numeric field is an error, not a panic; the scan gives up after 20 tries.
- Fault class: unchecked size/stride
- Verdict: not-a-fault
- Host unit test: none (nothing to fix)
- Commit: `9196389`

### configfs/sysfs contents in `udc_name`/`other_gadget_on`/`teardown`/`configure`

- Finding: Read with `unwrap_or_default`/`flatten`; no unwrap, parse or indexing on file contents.
- Fault class: panic on bad input
- Verdict: not-a-fault
- Host unit test: none (nothing to fix)
- Commit: `9196389`

### Half-built configfs tree in `build_or_clean`

- Finding: A failed build is torn down; a tree left by a killed run is detected (`is_complete`) and rebuilt.
- Fault class: resource leak
- Verdict: not-a-fault
- Host unit test: none (nothing to fix)
- Commit: `9196389`

### Mutex `lock().unwrap()` poisoning

- Finding: Nothing inside the locked sections panics.
- Fault class: panic on bad input
- Verdict: not-a-fault
- Host unit test: none (nothing to fix)
- Commit: `9196389`

### fd leak in `send`

- Finding: The `File` is dropped on every path.
- Fault class: resource leak
- Verdict: not-a-fault
- Host unit test: none (nothing to fix)
- Commit: `9196389`

### `Gadget::setup` blocks the async runtime

- Finding: `setup`/`load_udc`/`hidg_node` use `std::thread::sleep` and fs polling for up to about 5 s, and `src/main.rs` (plan #712) calls it directly from async `main`. It is now run through `tokio::task::spawn_blocking` there (a `JoinError` from a panic or cancel is handled like the `Err` arm: warn, gadget off) Handoff, closed (plan #594). Checked on the host only (cargo fmt, clippy, cargo test, both release cross builds); not run on a board.
- Fault class: blocking in async
- Verdict: not-a-fault in this file (handoff)
- Host unit test: none in this file (the `main.rs` change has none either; not run on a board)
- Commit: `9196389` (finding); closing commit: see the `gadget-spawn-blocking` commit of plan #594

Also `934a442` added host tests for the tap/swipe/key/type_text report sequences (`src/gadget/sequence_tests.rs`, captured through FIFOs). It found no fault and made no production change.

Two minor points were seen and not changed, since neither is a real fault: `hidg_node` uses `entry.metadata()?`, so a `/dev` entry vanishing mid-scan aborts the lookup; and a failed ECM MAC write in `configure` leaves the function without addresses. How the HID node behaves non-blocking on a real Pi Zero or LicheeRV Nano is not verified.

## src/led.rs

### Brightness not restored when the original trigger was `none`

- Finding: `Led::drop` restored the saved brightness only on the software path, so on the hardware (timer-trigger) path a LED whose original trigger was `none` stayed lit after `Pattern::On`. Brightness is now restored only when the original trigger is `none`; under a real trigger the trigger takes over.
- Fault class: resource leak (device state)
- Verdict: fixed
- Host unit test: `hardware_path_restores_brightness_when_original_trigger_is_none`
- Commit: `b98ae5b`

### Parsing of trigger list and state file

- Finding: `find_in`/`active_trigger`/`read_state` use Option/`unwrap_or` defaults; a missing or malformed file gives None/"none". Covered by existing tests.
- Fault class: panic on bad input
- Verdict: not-a-fault
- Host unit test: none (nothing to fix)
- Commit: `b98ae5b`

### `soft_blink`/`sleep_while` thread

- Finding: `thread::sleep` in a plain std thread joined in `Drop` (at most about 100 ms), not an async task; state changes replace the shared value, so no second blinker exists and no task or fd leaks.
- Fault class: resource leak
- Verdict: not-a-fault
- Host unit test: none (nothing to fix)
- Commit: `b98ae5b`

### Blocking sysfs writes in `Led::set`/`apply`

- Finding: Each is a tiny write called from the supervisor tick; if `src/supervisor.rs` calls them in async code it could use `spawn_blocking`. Low risk, not changed. Now closed: `src/supervisor.rs` runs each `Led` call from `run` through a `led_set` helper on `tokio::task::spawn_blocking`. Handoff, closed (plan #596), commit `d8b277f`. Failing-first test: `supervisor::tests::led_write_does_not_block_the_runtime` (a FIFO write blocks the LED call; the runtime must keep ticking). Host only (cargo fmt, clippy, cargo test); no board run, so the tick behaviour on the LicheeRV was not measured.
- Fault class: blocking in async
- Verdict: not-a-fault in this file (handoff)
- Host unit test: `supervisor::tests::led_write_does_not_block_the_runtime` (supervisor.rs)
- Commit: `b98ae5b`; handoff closed in `d8b277f`

## src/supervisor.rs

### Overlapping transitions clear the `switching` flag early

- Finding: The flag was cleared by whichever of two overlapping transitions ended first (a double-clicked Join, or a Join/Go online started while the loop was retrying saved networks), so the loop resumed mid-connect and could raise the hotspot in the middle of it; transitions also ran concurrently. Replaced by one tokio `Mutex` guard held for each whole transition; the loop `try_lock`s per tick and skips it while held.
- Fault class: blocking in async / race (shared state)
- Verdict: fixed
- Host unit test: `overlapping_transitions_keep_the_loop_out_until_the_last_ends`, `join_waits_for_the_loops_tick`
- Commit: `efb063c`

### Panic in a transition leaves `switching` set

- Finding: A panic in the spawned task left the flag set for good, so the loop skipped every tick and never raised the hotspot again. The guard is released on unwind.
- Fault class: resource leak (lock held)
- Verdict: fixed
- Host unit test: `panicking_transition_releases_the_loop`
- Commit: `efb063c`

### Child processes, backoff, output buffering

- Finding: This file spawns no processes; nmcli/tailscale children are spawned in `src/netmgr.rs` and `src/tailscale.rs` (reserved by other plans).
- Fault class: resource leak
- Verdict: not-a-fault
- Host unit test: none (nothing to fix)
- Commit: `efb063c`

### `std::fs::read_to_string` in async fns (`unit_suffix`, `chrono_like_now`)

- Finding: sysfs/procfs reads of a few bytes never block on I/O.
- Fault class: blocking in async
- Verdict: not-a-fault
- Host unit test: none (nothing to fix)
- Commit: `efb063c`

### Retry loop and grace

- Finding: Every wait is bounded (3 s steps, 60 s retry deadline, 10 s tick); `--hotspot-retry 0` retries each tick by operator choice; Duration arithmetic cannot overflow.
- Fault class: panic on bad input
- Verdict: not-a-fault
- Host unit test: none (nothing to fix)
- Commit: `efb063c`

### `unit_suffix` `digits[8..]` slice

- Finding: `digits` holds only ASCII and is sliced only when its length is exactly 12.
- Fault class: panic on bad input
- Verdict: not-a-fault
- Host unit test: none (nothing to fix)
- Commit: `efb063c`

### Cancel during Go online is undone

- Finding: The result Go online writes back overwrites the Cancel. `src/web.rs` (plan #735) could make cancel wait for the transition; left as is, since it causes no crash or hang. Now closed in `src/supervisor.rs`: `NetState` counts cancels, and Go online writes its result back only if no Cancel arrived since it started. Handoff, closed (plan #596), commit `0c59be1`. Failing-first tests: `cancel_during_go_online_is_not_undone_when_tailscale_stays_down` and `cancel_during_go_online_is_not_undone_when_the_network_fails`. Host only (cargo fmt, clippy, cargo test, both release cross builds); no board run. Not covered: `supervisor::join` still writes back unconditionally, so a Cancel during a Join is still overwritten.
- Fault class: race (shared state)
- Verdict: not-a-fault in this file (handoff)
- Host unit test: the two `cancel_during_go_online_*` tests (supervisor.rs)
- Commit: `efb063c`; handoff closed in `0c59be1`

## Summary

"Findings" counts fixed plus not-a-fault entries. Handoffs are entries that
belong to another file; they are listed in their file's section and counted
separately. "Handoffs resolved" were closed by another file's re-review in
this plan; "open" ones stay with the owner named in the entry.

| File | Findings | Fixed | Not-a-fault | Handoffs (resolved / open) |
| --- | --- | --- | --- | --- |
| `src/capture.rs` | 5 | 2 | 3 | 2 / 0 |
| `src/v4l2.rs` | 8 | 1 | 7 | 1 / 0 |
| `src/mjpeg.rs` | 5 | 1 | 4 | 0 / 0 |
| `src/lens.rs` | 6 | 3 | 3 | 0 / 1 |
| `src/touch.rs` | 3 | 1 | 2 | 0 / 1 |
| `src/gadget.rs` | 10 | 1 | 9 | 1 / 0 |
| `src/led.rs` | 3 | 1 | 2 | 1 / 0 |
| `src/supervisor.rs` | 6 | 2 | 4 | 1 / 0 |
| **Total** | 46 | 12 | 34 | 6 / 2 |

Nothing here was run on a board, except the item below. Every fix has a host unit test.

Plan #596 closures (D, plus B and C, which have no entry above):

- D, `Led::set`/`apply` and Cancel during Go online: host only, see the entries above.
- B, BusyBox argv[0] stand-in (`record_cleanup::tests::kills_a_real_process`, `3a4b538`): ran on tailvision-01 as a CPU/BusyBox test-executable run, before and after, no recording, nothing installed, service and binary unchanged. See [busybox-argv0-check.md](busybox-argv0-check.md). The Pi and Pi Zero were not exercised.
- C, tests writing outside TMPDIR: `tests/record_meta_cases.rs` (`d37529b`, also removed on drop) and `tests/recordings_retention.rs` (`0fb8b05`) now use a per-process directory under TMPDIR. Host only; the case of a host without `target/tmp` was not run.
- E, busy to HTTP 503: see `docs/lichee-load-rss.md`. Host only.
