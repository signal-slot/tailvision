# Unsafe kernel-interface audit

Commit: `626defa` (main). Section 3 was first written against `b1dd22d`; its
line numbers were refreshed to `626defa` with `grep -n` (see section 3).

Status: **complete (host-only) as first written; every failing-test sketch
(F1-F7, H1, H2) was run on the host in a scratch copy of `2fce634` (section 3.3
and the H1/H2 entries give each verdict).** Originally this audit changed no
file in `src/` and ran nothing on a board; since then H1 and H2 were fixed in
`src/netmgr/wpa.rs` (commits in the status paragraph below) and board checks
ran on tailvision-01 (see "What stays open"). All three checks of plan #550 are
done: the ABI comparison (section 4, both targets), the soundness review
(section 3 for `src/v4l2.rs`, section 4 for `src/libcamera.rs` and
`src/netmgr/wpa.rs`) and Miri (section 4). Originally every fault found was a
handoff (#495 for `src/v4l2.rs`, #536 for `src/netmgr/wpa.rs`). The V4L2
behaviours in this file still need a check on tailvision-01 or tailvision-02
(section 2); only the items listed under "What stays open" were run on a board.

**Status in the current tree (2026-12-24, plan #591): H1 and H2
(`src/netmgr/wpa.rs`) are fixed in `6b0b6b6` and checked on tailvision-01
(results under "What stays open").** Fix option: the identity check
(argv[0] from `/proc/<pid>/cmdline` through the `Sys` seam, repeated before
SIGKILL); no pidfd. Regression tests were added in `6b0b6b6`, `1b6eeac`
(also the pre-SIGTERM check in `stop_procs`) and `0efd50b` (mutation
survivors). The board check of cvi-still and PDEATHSIG found a **failure on
the recording path** (1 of 3 runs, see "What stays open"). Still open: that
recording-path failure, the Pi Zero checks of the pi-image faults 1-3 (no Pi
Zero on the farm) and `panic=abort` (waits for the owner,
`docs/binary-size-2.md`). The hotspot side of H1/H2 was not run on a board.

**Status in the current tree (2026-12-23, plan #588 item v4l2-faults):** all
seven `src/v4l2.rs` faults are now fixed or closed in the tree. F4 was fixed
earlier (`94235eb`). F2, F3, F5 and F6 are fixed, F7's open half is fixed, and
F1 has a corrected comment and a layout pin (the time32 layout is kept on
purpose). Each fault in section 3.3 has its own status line naming the fix and
the test. These are host-only fixes: `cargo test` on x86_64, and the release
builds for arm32 and riscv64. **Not run on a board**: the V4L2 capture path is
used on the Pi, and no Pi Zero was free. The board questions in section 2 are
still open.

## 1. Intro and scope

tailvision talks to the kernel through hand-written `unsafe` code, not through
generated bindings. Nobody had checked it before. This file records that
check. It was done **on the host only**, with no device, for the two release
targets:

- `arm-unknown-linux-musleabihf` (32-bit ARM, Raspberry Pi Zero class)
- `riscv64gc-unknown-linux-musl` (SG2002 C906, LicheeRV Nano)

Scope, 29 `unsafe` sites:

| File | Sites | What they are |
|---|---|---|
| `src/v4l2.rs` | 23 | `xioctl`, the hand-written `Format`/`FmtDesc`/`FrmSizeEnum`/`Buffer` structs and `zeroed()` of them, the `VIDIOC_*` request numbers, `mmap`/`munmap`, `poll`, `slice::from_raw_parts` on the dequeued buffer |
| `src/libcamera.rs` | 3 | `getpid`, the `PDEATHSIG`/`kill` block |
| `src/netmgr/wpa.rs` | 3 | `kill` on a pid read from a file |

Three kinds of check were made: ABI (struct size, alignment, field offsets
and `VIDIOC_*` numbers against `linux/videodev2.h`, section 4), soundness (a
review of each block, sections 3 and 4), and Miri on the pure-Rust parts that
need no kernel (section 4). Since the review was first written, `src/v4l2.rs`
has grown an M2M encoder (commit `3a70e49`) with more `unsafe` sites. Its
structs and `VIDIOC_*` numbers are in the ABI tables; its `unsafe` blocks were
**not** part of the 23-site review (see the end of section 3.1).

## 2. What was not run: no board

**NOTHING ran on a board.** Every result here is a code reading or a host
build. No camera was attached and no device of the farm was used.

Nothing in this file says how V4L2 behaves on real hardware. A later board
check on **tailvision-01** or **tailvision-02** is needed. These questions are
open and only a board can answer them:

1. **What happens after `POLLERR`.** Unplug the UVC camera while a stream runs.
   Does `poll` report `POLLERR`/`POLLHUP`, does `DQBUF` then fail with
   `ENODEV`, and does `Stream::drop` finish without hanging? (See F2.)
2. **Whether the driver writes into dequeued buffers.** The code builds a
   `&[u8]` over a buffer after `DQBUF` and assumes the driver leaves it alone
   until `QBUF`. Check with a driver that is known to do late writes (e.g. a
   UVC camera that completes a short frame twice). (See point (d).)
3. **Whether `PROT_READ` alone works.** The code maps with
   `PROT_READ | PROT_WRITE`. Capture buffers are only read. Check that a
   read-only mapping is accepted by the UVC and the Pi/Unicam drivers before
   narrowing it. (See point (f).)

Also for the board (section 4.4): on arm32 the code uses the 68-byte time32
`v4l2_buffer`, not the 80-byte one that a musl 1.2 uapi build gives (F1).
Check that `VIDIOC_QUERYBUF` = `0xc0445609`, `VIDIOC_QBUF` = `0xc044560f` and
`VIDIOC_DQBUF` = `0xc0445611` are accepted by the running kernel, and read
`CONFIG_COMPAT_32BIT_TIME` of that kernel. No kernel was queried here.

## 3. `src/v4l2.rs`: soundness review

Result: 23 sites reviewed. All of them are sound for a well-behaved driver. No
site has undefined behaviour reachable from safe code with a conforming
driver. Seven faults (F1 to F7) are robustness or hardening faults that matter
once the stream becomes long-lived. Line numbers were refreshed against
`626defa` with `grep -n`; the fault text is as first written, except where a
"Status in the current tree" line says otherwise (F4 and part of F7 were
fixed first; F1-F3 and F5-F7 were then closed by plan #588 on 2026-12-23,
host only, see each fault's status line). The per-site table below still
gives the `626defa` line numbers and the verdicts as first written.

**Every fault is in `src/v4l2.rs`, which open plan #495 (video recording)
owns. None was edited here.** Each is a handoff to #495 with a failing-test
sketch (section 3.3).

### 3.1 Per-site table

| # | Line | Site | Verdict |
|---|---|---|---|
| 1 | 228 | `unsafe fn xioctl<T>` | Sound given its contract. The type `T` is not tied to `req`; see F7. |
| 2 | 231 | `libc::ioctl(fd, req as _, arg)` | Sound. `req as _` fits `c_ulong`/`c_int` of both musl targets. EINTR is retried. |
| 3 | 330 | `zeroed()` `FmtDesc` | Sound: integers and a byte array only. |
| 4 | 334 | `xioctl` `ENUM_FMT` | Sound. Loop not bounded; see F6. |
| 5 | 350 | `zeroed()` `FrmSizeEnum` | Sound: the union members are plain `u32`s. |
| 6 | 354 | `xioctl` `ENUM_FRAMESIZES` | Sound. Loop not bounded; see F6. |
| 7 | 267 | read `fs.size.discrete` / `.stepwise` | Sound: both members are all-integer, any bit pattern is valid. The `typ` selector is trusted for meaning only, not for safety. |
| 8 | 283 | `zeroed()` `Format` | Sound. |
| 9 | 372 | `xioctl` `S_FMT` | Sound. Size 204 (32-bit) and 208 (LP64) from the `usize` union member; see F7 for offsets. |
| 10 | 374 | read `f.fmt.pix` | Sound: `PixFormat` is all `u32`. |
| 11 | 380 | `xioctl` `REQBUFS` | Sound. `req.count == 0` is rejected. |
| 12 | 393 | `xioctl` `QUERYBUF` | Sound. Size depends on F1. |
| 13 | 396 | `libc::mmap` | Sound. `len` and `m.offset` come from QUERYBUF. `MAP_FAILED` is checked. Length 0 gives EINVAL, an error, not UB. |
| 14 | 412 | `xioctl` `QBUF` (start) | Sound. A `?` here leaves the stream to `Drop`, which cleans up (point (a)). |
| 15 | 417 | `xioctl` `STREAMON` | Sound. `i32` is the `int` the kernel reads. |
| 16 | 425 | `zeroed()` `Buffer` | Sound: integers, a `[c_long; 2]` and a union of integers. |
| 17 | 477 | `libc::poll` | Sound: one valid `pollfd`. EINTR is retried but restarts the timeout (F5). `revents` is not read (F2). |
| 18 | 495 | `xioctl` `DQBUF` | Sound. |
| 19 | 507 | `slice::from_raw_parts(p, used)` | Sound: `frame_span` has checked the index and clamped `used <= len`, the mapping outlives the slice, `u8` has alignment 1. (When first written the index was unchecked; fixed, see F4.) |
| 20 | 510 | `xioctl` `QBUF` (requeue) | Sound. Skipped if `f` panics (F3). |
| 21 | 520 | `xioctl` `STREAMOFF` | Sound. Result ignored on purpose in `Drop`. |
| 22 | 524 | `libc::munmap` | Sound: each pair came from one `mmap`. Never freed twice. |
| 23 | 529 | `xioctl` `REQBUFS` count 0 | Sound. Runs after `munmap`, which the kernel needs (a mapped buffer makes it fail with `EBUSY`). |

Line numbers are those of `626defa`. The fix for F4 added one more `unsafe`
block that is not in the table: `xioctl` `QBUF` at line 501, which hands the
buffer back when `frame_span` rejects the index. It is sound for the same
reason as site 20 and its result is ignored on purpose (the error path
already returns the `frame_span` error).

**Not reviewed: the M2M encoder.** Commit `3a70e49` added further
`unsafe` sites to `src/v4l2.rs` after the 23-site scope was fixed (`zeroed()`
of `Capability`/`MplaneFormat`/`StreamParm`/`Plane`, `xioctl` for QUERYCAP,
G/S_FMT, S_PARM, controls, ENCODER_CMD, the `mmap`/`munmap` of the OUTPUT and
CAPTURE queues, `slice::from_raw_parts(_mut)` over them and
`unsafe impl Send for Encoder`). Their structs and `VIDIOC_*` numbers are
checked in section 4; their soundness is **not** covered by this audit and is
left to a later review.

### 3.2 Points checked

- **(a) Lifetime of the mmap'd buffers against Drop order.** `Stream<'a>`
  borrows `&'a Device`, so the `File` outlives every mapping. `Drop` runs
  STREAMOFF, then `munmap` of every mapping, then `REQBUFS(0)`. That is the
  order the kernel needs. A failed `start_stream` moves the half-built
  `Stream` out through `?`, and its `Drop` cleans up the maps already made.
  The raw pointers make `Stream` `!Send` and `!Sync`, which is the safe
  default. `unsafe impl Send for Stream` would be sound if a recording thread
  needs it: the mappings are not thread-bound and `&mut self` serialises all
  use.
- **(b) The `bytesused` bound before `from_raw_parts`.**
  `used = (bytesused as usize).min(len)` is applied before the slice is made
  (`frame_span`, L452; the slice is built at L507), so a driver that reports too many bytes cannot cause an
  out-of-bounds read. `len` is the QUERYBUF length used for the same mmap.
  `bytesused` is read from the kernel's reply to DQBUF, not from the old
  value. The index is checked by `frame_span` as well (F4, fixed).
- **(c) EINTR handling.** `xioctl` retries on EINTR, correct for the V4L2
  ioctls used (none is a restartable state change). `poll` retries on EINTR
  too, but it restarts with the full timeout (F5). `Drop` ignores the
  STREAMOFF and REQBUFS results, which is acceptable in a destructor.
- **(d) The `&[u8]` over driver memory.** `f: impl FnOnce(&[u8]) -> R` takes a
  higher-ranked lifetime, so `R` cannot borrow from the slice. The slice
  therefore does not escape `next_frame`, and the buffer is requeued only
  after `f` returns. Between DQBUF and QBUF the driver owns nothing of that
  buffer. Whether a real driver honours that is a board question (section 2,
  item 2).
- **(e) `zeroed()` validity.** All four `zeroed()` targets (`FmtDesc`,
  `FrmSizeEnum`, `Format`, `Buffer`) contain only integers, byte arrays and
  unions of integers. All-zero is valid for each.
- **(f) mmap protection and union reads.** The code maps `PROT_READ |
  PROT_WRITE`. This is wider than needed, never unsound. Whether `PROT_READ`
  alone works is a board question (section 2, item 3). The two union reads
  (sites 7 and 10) are of plain-integer members, so they cannot produce an
  invalid value.

### 3.3 Faults F1 to F7: handoff to #495

All are in `src/v4l2.rs`. Plan #495 (video recording) may touch that file, so
none was fixed. Each entry gives the fault, why it matters, a fix direction
and a failing-test sketch. The sketches are written for the shape of today's
code; they are unit tests in `src/v4l2.rs`'s `mod tests`, need no device, and
were written to fail on `b1dd22d`. F4's sketch no longer applies (fixed). F2 to F6 need a small split of `next_frame` so
the logic can be tested without a kernel; the split is part of the fix.

**F1: the arm32 `Buffer` is the time32 `v4l2_buffer`, and the comment gives
the wrong reason (L162-163).**
**Confirmed by the C probe (section 4.4), not just by reading.** On
`arm-unknown-linux-musleabihf` the C reference `struct v4l2_buffer` is 80
bytes, alignment 8, `VIDIOC_QBUF` = `0xc050560f`; the Rust `Buffer` is 68
bytes, alignment 4, `0xc044560f`. The numbers below are exactly those. One
addition to the text below: the C struct is not only 12 bytes longer, it also
moves every field after `timestamp` (`timestamp` 24 vs 20, `m` 64 vs 52,
`length` 68 vs 56). On riscv64 nothing differs (88 bytes, all offsets
match).

`timestamp: [c_long; 2]` is 8 bytes on arm32, giving `size_of::<Buffer>()` ==
68 and `VIDIOC_QBUF` = `0xc044560f`. The comment says that is "whatever libc's
time_t is". It is not: musl 1.2 on arm32 has a 64-bit `time_t`, so the uapi
header compiled by userspace gives an 80-byte struct and `0xc050560f`. The
code uses the layout of the kernel's old (time32) interface. Corrected
after the probe: `CONFIG_COMPAT_32BIT_TIME` is the option of a 32-bit kernel (it
keeps the time32 requests next to the time64 ones); a 64-bit kernel serving a
32-bit process uses its compat32 path instead. Neither was checked on a
kernel (section 4.4, 4.5). A kernel built without that option would reject
the time32 numbers. The
timestamp is never read, so the layout works, but the comment is wrong and a
later change that reads `timestamp` would read the wrong field. Fix direction:
correct the comment, name the time32 choice, and record the kernel option.
Failing-test sketch (the message is the failing part, since the comment is
what is wrong; assert the claim the comment makes):
```rust
#[test]
fn buffer_comment_matches_layout() {
    // the doc comment promises "two longs"; pin the choice so a change to
    // a 64-bit timeval on arm32 fails here, not on the board
    use std::mem::offset_of;
    assert_eq!(offset_of!(Buffer, timestamp), 20);
    assert_eq!(size_of::<[libc::c_long; 2]>(), 2 * size_of::<usize>());
    if size_of::<usize>() == 4 {
        assert_eq!(VIDIOC_QBUF, 0xc044_560f); // time32 layout, 68 bytes
    }
}
```
**Host run (2fce634, x86_64, `cargo test buffer_comment_matches_layout`):
fails, but for the wrong reason:** `assertion left == right failed, left: 24,
right: 20`. The sketch pins the 32-bit offset (20), so it fails on any 64-bit
host and says nothing about the fault. The earlier "passes today" holds only
on a 32-bit target, where it is a regression pin of the *current* (time32)
layout and therefore never fails: it asserts what the code already does.
**F1 cannot be reproduced by a host test.** The fault exists only on the
`arm-unknown-linux-musleabihf` layout (80-byte C struct vs 68-byte `Buffer`),
and a x86_64 test binary sees neither musl's 64-bit `time_t` on arm32 nor the
arm32 struct. The test that really fails today and passes after switching to
the time64 layout is the `#[cfg(all(target_arch = "arm", target_env =
"musl"))]` test `buffer_matches_the_time64_uapi_header` of section 4.4
(`size_of::<Buffer>() == 80`, `VIDIOC_QBUF == 0xc050560f`; today 68 /
`0xc044560f`). It needs an arm musl test binary, so it is not run here. If
#495 keeps time32 on purpose, the fix is the comment plus a pin of the time32
values. Whether the kernel accepts the time32 numbers on the board is the
board check (tailvision-01 or tailvision-02; section 2, last paragraph, and
section 4.5); the host cannot show it.

**Status in the current tree (2026-12-23, plan #588): comment corrected, layout
pinned, time32 kept on purpose (no ABI change).** The doc comment on
`Buffer::timestamp` now says that the arm32 struct is deliberately the
kernel's old time32 `v4l2_buffer` (68 bytes, `VIDIOC_QBUF` `0xc044560f`),
not musl 1.2's 80-byte time64 one. It also says that this layout needs
`CONFIG_COMPAT_32BIT_TIME` on a 32-bit kernel, or the compat32 path of a
64-bit kernel. The new test
`buffer_is_the_time32_layout_on_32_bit_and_lp64_elsewhere` pins size 68,
`timestamp` offset 20 and `QUERYBUF`/`QBUF`/`DQBUF` `0xc044_56{09,0f,11}`
under `#[cfg(target_pointer_width = "32")]`. On 64-bit it pins 88, 24 and
`0xc058_56{09,0f,11}`. This is a regression pin, not a fault trigger: the
fault was the comment, so the test passes on the old code too. The arm32 test
binary was compiled but not run (no arm runner on the host). **Not run on a
board** (no Pi Zero free), so whether the running kernel accepts the time32
numbers is still the section 2 / 4.5 check.

**F2: `poll` result is not checked for `POLLERR`, `POLLHUP`, `POLLNVAL`
(L475-491; `revents` is still not read in `Stream::next_frame`).**
Any `r > 0` breaks out of the loop and calls `DQBUF`. After an unplug the
fd reports `POLLERR` (UVC) without `POLLIN`; `DQBUF` then fails and the error
is returned, but the error is `ENODEV`/`EIO` from the ioctl, not a clear
"device gone". On a driver that sets `POLLERR` and leaves `DQBUF` blocking,
a blocking fd would hang. Fix direction: read `pfd.revents`, return an error
for `POLLERR | POLLHUP | POLLNVAL` before `DQBUF`. What the board does is
section 2, item 1. Failing-test sketch (needs the wait split out as
`fn wait_readable(fd: i32, timeout: Duration) -> io::Result<()>`):
```rust
#[test]
fn wait_readable_reports_hangup() {
    let mut fds = [0i32; 2];
    assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
    unsafe { libc::close(fds[1]) }; // write end closed -> POLLHUP on read end
    let err = wait_readable(fds[0], Duration::from_millis(50)).unwrap_err();
    assert_ne!(err.kind(), io::ErrorKind::TimedOut);
    unsafe { libc::close(fds[0]) };
}
```
It fails today in the sense that there is no such function and the inline
code would treat the hangup as "readable". Skip it under Miri (real syscalls).
**Host run:** as written it does not compile (`cannot find function
wait_readable`). With a shim `wait_readable` that copies today's inline poll
loop: **fails today: yes**, `panicked at src/v4l2.rs:3014:68` (`unwrap_err` on
`Ok(())`: poll returned `POLLHUP` and the loop took it as "readable").

**Status in the current tree (2026-12-23, plan #588): fixed, host only.**
`Stream::next_frame` now calls `wait_readable(fd, timeout)`, which reads
`revents` through `readable_from_revents`:
- `POLLNVAL` always fails with `BrokenPipe`, "video device fd is not open
  (POLLNVAL)".
- `POLLHUP` without `POLLIN` fails with `BrokenPipe`, "video device gone
  (POLLHUP)". `POLLERR` without `POLLIN` fails the same way ("... (POLLERR)").
  Neither is reported as `TimedOut`.
- `POLLIN` together with `POLLERR`/`POLLHUP` is taken as readable. A finished
  buffer can still be dequeued, and `DQBUF` reports the device error itself
  if the device really is gone.

Tests: `wait_readable_reports_hangup` (the sketch),
`next_frame_reports_a_hangup_before_dequeuing`,
`revents_error_bits_fail_only_without_pollin` and
`wait_readable_returns_for_data_and_times_out_on_an_empty_pipe`. Checked
against the old behaviour with a shim `wait_readable` that copies the old
loop. The first test failed (`unwrap_err` on `Ok`). The second failed with
`left: Uncategorized` (`ENOTTY` from `DQBUF`), `right: BrokenPipe`. **Not run
on a board** (no Pi Zero free): what an unplugged camera really reports is
still section 2, item 1.

**F3: no requeue guard in `next_frame` (L495-511).**
After `DQBUF` succeeds, a panic in `f` skips the `QBUF`, and the buffer is
lost to the kernel queue for the life of the stream. With a caller that
catches the panic and loops, the queue drains one buffer per panic until
`poll` times out for good. The same happens if the final `QBUF` fails: the
`?` returns an error but the frame result is dropped. This becomes real with
a long-lived recording stream. Fix direction: a small guard object whose
`Drop` issues `QBUF`, created right after `DQBUF`. Failing-test sketch (the
guard takes the requeue as a closure so no kernel is needed):
```rust
#[test]
fn requeue_guard_requeues_on_panic() {
    let requeued = std::cell::Cell::new(0);
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _g = RequeueGuard::new(|| requeued.set(requeued.get() + 1));
        panic!("consumer failed");
    }));
    assert!(r.is_err());
    assert_eq!(requeued.get(), 1);
}
```
**Host run:** **fails today: yes**, only in the sense that it does not
compile: `error[E0433]: cannot find type RequeueGuard in this scope`. Today's
`next_frame` has no guard, and its `QBUF` needs a real fd, so no host mock of
the current code exists; the sketch is a spec for the fix.

**Status in the current tree (2026-12-23, plan #588): fixed, host only.**
`next_frame` creates a `RequeueGuard` right after `DQBUF` succeeds. The guard
owns the `QBUF` closure. On the normal path `guard.requeue()?` issues it and
returns its result, so a failed final `QBUF` is still reported as before, and
the guard is then disarmed. The `frame_span` error path calls
`guard.requeue()` and ignores the result, as before. If `f` panics, the
guard's `Drop` requeues the buffer once. Tests:
`requeue_guard_requeues_on_panic` (the sketch, unchanged) and
`requeue_guard_reports_an_explicit_requeue_and_runs_once`. On the old code
neither compiles: there is no `RequeueGuard`. **Not run on a board** (no Pi
Zero free).

**F4: unchecked `self.maps[buf.index as usize]` (was L409; fixed).**
**Host run: not applicable, FIXED in the tree.** Commit `94235eb` ("v4l2:
reject a dequeued buffer index we never mapped instead of panicking",
2026-12-14) added `frame_span`; the in-tree test
`frame_span_rejects_an_unmapped_buffer_index_and_clamps_bytesused` passes. The
old `mapping` sketch below is history only (it would not compile: there is no
`mapping` function).
**Status in the current tree: fixed by commit `94235eb`.** `Stream::next_frame`
now calls `frame_span` (L435-455, called at L496), which does the checked
lookup and the `bytesused` clamp; an out-of-range index returns
`InvalidData` and the buffer is handed back with `QBUF` (L501). The text
below is the fault as first found, kept for the record; its `mapping` sketch
is superseded by the in-tree test
`frame_span_rejects_an_unmapped_buffer_index_and_clamps_bytesused`. F3 (no
requeue after a panic in `f` or a failed final `QBUF`) is not affected.
`buf.index` is written by the kernel. A driver that returns an index at or
above `maps.len()` makes this a panic in safe code, and the panic skips the
requeue as well (F3). Not UB, since Rust bounds-checks, but a panic in a
capture loop. Fix direction: `self.maps.get(i).ok_or_else(...)` and still
requeue. Failing-test sketch (needs the lookup split out as
`fn mapping(maps: &[(*mut u8, usize)], index: u32) -> io::Result<(*mut u8, usize)>`):
```rust
#[test]
fn out_of_range_buffer_index_is_an_error() {
    let maps = [(std::ptr::null_mut(), 16usize), (std::ptr::null_mut(), 16)];
    assert!(mapping(&maps, 2).is_err());
    assert!(mapping(&maps, u32::MAX).is_err());
    assert!(mapping(&maps, 1).is_ok());
}
```
Plain-Rust and Miri-clean once the function exists. (History only; see the
status above.)

**F5: `poll` restarts the full timeout after EINTR (L475-491).**
The loop passes `ms` again after each EINTR. A caller who sets a 2 s timeout
and gets a signal every second (a timer, SIGCHLD from `rpicam-still`) waits
forever without a timeout error. Fix direction: compute a deadline with
`Instant` once and pass the remaining time. Failing-test sketch (on top of
the `wait_readable` split of F2, using an empty pipe and a periodic
`SIGALRM` handler installed with `SA_RESTART` off):
```rust
#[test]
fn eintr_does_not_extend_the_timeout() {
    // pipe with no data; an itimer fires SIGALRM every 20 ms, interrupting poll
    let (r, _w) = make_pipe_and_install_alarm(Duration::from_millis(20));
    let t = std::time::Instant::now();
    let e = wait_readable(r, Duration::from_millis(200)).unwrap_err();
    assert_eq!(e.kind(), io::ErrorKind::TimedOut);
    assert!(t.elapsed() < Duration::from_millis(400));
}
```
It fails today: each EINTR restarts the 200 ms and the call never returns
while the alarm keeps firing. Skip under Miri.
**Host run:** as written it does not compile (`wait_readable`,
`make_pipe_and_install_alarm` missing). With a shim `wait_readable` copying
today's loop and a helper that sends `SIGUSR1` to the test thread every 20 ms
(no `SA_RESTART`): **fails today: yes**, the test never returns (it was killed
after 10 minutes; the 200 ms timeout restarts at every EINTR). Note that a
process-wide `setitimer(SIGALRM)` as the sketch says is not enough under the
test harness: the signal lands on another thread, poll is not interrupted and
the test passes (0.20 s). Use `pthread_kill` on the test thread. Because the
failure is a hang, the real test needs an outer timeout.

**Status in the current tree (2026-12-23, plan #588): fixed, host only.**
`wait_readable` fixes `Instant::now() + timeout` once. After an `EINTR` it
polls again with `remaining_poll_ms(deadline, now)`, or returns `TimedOut`
once the deadline has passed. A remainder rounds down to whole milliseconds,
as `poll_timeout_ms` does, so a remainder under 1 ms gives one non-blocking
poll and then a timeout, never a spin. A timeout too large for `Instant`
keeps the saturated `i32::MAX` ms. Tests:
- `eintr_does_not_extend_the_timeout`. It installs a no-op `SIGUSR1` handler
  without `SA_RESTART`, runs `wait_readable(empty pipe, 200 ms)` in a spawned
  thread, and sends that thread `pthread_kill(SIGUSR1)` every 20 ms. It waits
  with `recv_timeout` and a 5 s outer limit, and asserts that a signal
  arrived, that the result is `TimedOut`, and that the elapsed time is
  between 190 ms and 3 s.
- `remaining_poll_ms_counts_down_to_the_deadline_and_never_negative`.

With the old-loop shim the first test failed after 5.01 s, through the
outer limit; it did not hang. **Not run on a board** (no Pi Zero free).

**F6: the enumeration loops are not bounded (L328, L348).**
`for index in 0..` ends on `EINVAL`. A driver or a stub that never returns
`EINVAL` makes `enum_formats` and `enum_framesizes` loop and grow the `Vec`
without limit. Real drivers end the list, so this is hardening only. Fix
direction: stop at a cap (e.g. 256, far above any real device). Failing-test
sketch (needs the loop to take an `FnMut(u32) -> io::Result<Option<T>>`
callback so it can be driven without an fd):
```rust
#[test]
fn enumeration_stops_for_a_driver_that_never_says_einval() {
    let n = enumerate(|i| Ok(Some(i)));   // never ends
    assert!(n.unwrap().len() <= 256);
}
```
It does not terminate (or exhausts memory) on the current loop shape.
**Host run:** as written it does not compile (`enumerate` missing). With a shim
`enumerate` copying the `for index in 0..` loop: **fails today: yes**, `memory
allocation of 4294967296 bytes failed` (SIGABRT) under `ulimit -v 4000000`.

**Status in the current tree (2026-12-23, plan #588): fixed, host only.**
`enum_formats` and `enum_framesizes` now go through `enumerate(f)`. It calls
`f(0)`, `f(1)`, and so on, and stops at the first `None` (the driver's
`EINVAL`), at the first error, or after `ENUM_LIMIT` = 256 entries. Reaching
the cap returns the entries found, not an error: they are real entries, and a
caller that is choosing a format is better served by them. `enum_framesizes`
still stops right after a stepwise or continuous entry, without asking for
index 1. Tests: `enumeration_stops_for_a_driver_that_never_says_einval` (the
sketch, plus a check that exactly indices 0..256 come back) and
`enumeration_ends_at_none_and_passes_errors_through`. With the old-loop shim
the first test aborted again with `memory allocation of 4294967296 bytes
failed` under `ulimit -v 4000000`. The existing
`a_node_that_is_not_v4l2_gives_enotty_not_an_empty_list` still passes, so
`ENOTTY` still surfaces. **Not run on a board** (no Pi Zero free).

**F7: size-only assertions; `xioctl` does not tie `T` to `req` (L174-203,
L228).**
The `const _` block checks sizes only. A struct with two fields swapped, a
`u32` that should be `i32`, or a wrong padding keeps the same size and the
ioctl number, but the kernel then reads the wrong bytes. `xioctl<T>` also
accepts any `req` with any `T`. Fix direction: add `offset_of!` assertions
for every field the code reads or writes, and make the ioctls typed
(`fn ioctl_buffer(fd, req, &mut Buffer)` or a trait with the request as an
associated constant). The ABI table of section 4 gives the offsets to pin.
Failing-test sketch (the offsets here are from the Rust side; the expected
values must be confirmed against the C probe):
```rust
#[test]
fn field_offsets_are_pinned() {
    use std::mem::offset_of;
    let p = size_of::<usize>();
    assert_eq!(offset_of!(Buffer, bytesused), 8);
    assert_eq!(offset_of!(Buffer, m), if p == 8 { 64 } else { 52 });
    assert_eq!(offset_of!(Buffer, length), if p == 8 { 72 } else { 56 });
    assert_eq!(offset_of!(FmtDesc, pixelformat), 44);
    assert_eq!(offset_of!(FrmSizeEnum, size), 12);
}
```
This test passes today by luck of the current layout; it is a *regression
pin*, not a bug trigger. **Host run (x86_64): fails today: no**,
`test field_offsets_are_pinned ... ok`; it only pins the 64-bit values and the
arm32 values are checked at compile time by the `const _` block. It earns its place because no such pin exists. If
#495 reorders a field it fails at once. Run it on both targets.

**Status in the current tree: half fixed.** The `const _` block at L186-203
now asserts `offset_of!` for the fields of `FmtDesc`, `FrmSizeEnum`, `Format`,
`RequestBuffers` and `Buffer`, and the encoder structs have their own block
(L1436-1453). The sketch's pin therefore exists as a compile-time check on
every build, including both cross builds. The ABI tables of section 4 confirm
every one of those values except the arm32 `Buffer` (F1). What is still open:
`xioctl<T>` does not tie `T` to `req`, so a wrong struct passed with a right
number still compiles. The in-tree `ioctl_table` test (L650) models
`struct timeval` as two `long`s, so it agrees with the code by construction
and cannot catch F1.

**Status in the current tree (2026-12-23, plan #588): the open half is fixed,
host only.** `xioctl<T>` now has
`debug_assert_eq!(ioc_size(req), size_of::<T>())`, where `ioc_size` reads the
14-bit size field of the request. Every debug build, including every
`cargo test` run, therefore rejects a struct whose size differs from the one
the request number encodes. This covers the capture path and the M2M encoder,
which share `xioctl`, and all existing tests that issue ioctls pass with the
check. It cannot tell apart two structs of the same size; the `offset_of!`
blocks cover that. Tests:
- `every_request_encodes_the_size_of_the_struct_it_is_used_with`, for the
  nine capture `VIDIOC_*` constants.
- `m2m::tests::every_encoder_request_encodes_the_size_of_its_struct`, for the
  nine encoder constants.
- `xioctl_rejects_a_struct_that_does_not_match_the_request`, a
  `#[should_panic]` test that passes an `i32` with `VIDIOC_REQBUFS`. Without
  the check (shim) it failed: the call returned `EBADF` and did not panic.

The two table tests do not compile on the old code (no `ioc_size`). Typed
per-request wrappers were not added; the debug check gives the same
protection with no API change. **Not run on a board** (no Pi Zero free).

## 4. ABI, Miri, `libcamera.rs` / `wpa.rs`, reproducing

### 4.1 ABI comparison (both targets)

#### Verdict

For every `repr(C)` struct and every `VIDIOC_*` number in `src/v4l2.rs`
(19 structs, 6 unions, 18 request numbers), the Rust value was compared with
the C value from `linux/videodev2.h`, for `arm-unknown-linux-musleabihf` and
`riscv64gc-unknown-linux-musl`. Result:

- **riscv64gc-unknown-linux-musl (C906): everything matches.** Sizes,
  alignments, all field offsets and all 18 request numbers agree.
- **arm-unknown-linux-musleabihf: one real mismatch, the `Buffer`
  (`struct v4l2_buffer`).** The Rust struct is the time32 layout (68 bytes);
  the uapi header compiled against musl 1.2 gives the time64 layout (80
  bytes). That changes three request numbers: `VIDIOC_QUERYBUF`, `VIDIOC_QBUF`
  and `VIDIOC_DQBUF`. Every other struct and number matches. Discussion and the
  handoff to #495 are in 4.4.
- Two benign alignment differences on both targets: the kernel declares
  `v4l2_plane_pix_format` and `v4l2_pix_format_mplane` packed (alignment 1),
  while the Rust `repr(C)` structs have alignment 4. Size and every offset are
  equal, because every field is naturally aligned, so the kernel reads and
  writes the same bytes. The in-tree comment says the same.

**Nothing here was run on a board.** This is a comparison of compile-time
constants. What a real kernel accepts is a board question (4.5).

#### How the values were obtained

- **C side.** A probe (`abi_probe.c`, verbatim in section 5) includes
  `<linux/videodev2.h>` and defines `const unsigned` arrays holding
  `sizeof`, `alignof` and `offsetof` of each struct and the `VIDIOC_*`
  macros. It is compiled with clang for each target triple; nothing is
  executed. The values are read back from `.rodata` of the object file
  (section 5).
- **Rust side.** `mk_scratch.py` (section 5) copies the struct definitions,
  `ioc`/`iow`/`iowr` and the `VIDIOC_*` constants **verbatim from
  `src/v4l2.rs`** into a `no_std` scratch crate with
  `#[no_mangle] static` arrays of `size_of`, `align_of` and `offset_of!`. It
  is compiled with `rustc --emit=llvm-ir` for each target and the arrays are
  read from the IR. Nothing is executed either.
- **Cross-check.** `cargo check --target <triple>` passes for both targets at
  `626defa`, so the tree's own `const _` assertions (sizes at L174-184,
  offsets at L186-203, encoder block at L1436-1453) hold on both. They agree
  with the Rust columns below.
- **Tools.** clang 22.1.8 as bundled in `zig cc` (ziglang 0.17.1 from PyPI,
  `zig cc --target=<triple>` is `clang --target=<triple>` with zig's bundled
  musl 1.2 headers); rustc 1.100.1 (stable, 2026-11-25); Python 3.12.3.
- **Header sources.** The uapi headers are the Linux headers bundled with that
  ziglang, `lib/libc/include/any-linux-any/linux/videodev2.h`
  (`LINUX_VERSION_CODE` 459264, i.e. 7.2.0), with the musl headers of
  `lib/libc/include/generic-musl` and `arm-linux-musl`/`riscv64-linux-musl`
  for `struct timeval`. Arm `time_t` is `long long` there.
  The kernels on the boards are different ones (their versions are not known
  here); only a board can say what they accept.
- **Deviation from the plan.** The plan asked for `clang --target=<triple>`
  with kernel uapi headers from `$CONNECTED_DEPS_DIR`. This machine had no
  clang and no cross sysroot; zig's bundled clang plus its bundled uapi and
  musl headers was the only complete set that could be fetched. A host
  `/usr/include/linux/videodev2.h` (Ubuntu, x86_64) was not used. This is not
  a host-header comparison.

Each table row is `C value | Rust value | match?`. "offset f" is the byte
offset of field `f`. Where the C field has another name it is given in
parentheses (`typ` is `type`).

### 4.2 Struct tables

**`FmtDesc`** = C `struct v4l2_fmtdesc`

| Item | arm C | arm Rust | arm | riscv64 C | riscv64 Rust | riscv64 |
|---|---|---|---|---|---|---|
| size | 64 | 64 | match | 64 | 64 | match |
| align | 4 | 4 | match | 4 | 4 | match |
| offset index | 0 | 0 | match | 0 | 0 | match |
| offset typ (C `type`) | 4 | 4 | match | 4 | 4 | match |
| offset flags | 8 | 8 | match | 8 | 8 | match |
| offset description | 12 | 12 | match | 12 | 12 | match |
| offset pixelformat | 44 | 44 | match | 44 | 44 | match |
| offset mbus_code | 48 | 48 | match | 48 | 48 | match |
| offset reserved | 52 | 52 | match | 52 | 52 | match |

**`FrmSizeDiscrete`** = C `struct v4l2_frmsize_discrete`

| Item | arm C | arm Rust | arm | riscv64 C | riscv64 Rust | riscv64 |
|---|---|---|---|---|---|---|
| size | 8 | 8 | match | 8 | 8 | match |
| align | 4 | 4 | match | 4 | 4 | match |
| offset width | 0 | 0 | match | 0 | 0 | match |
| offset height | 4 | 4 | match | 4 | 4 | match |

**`FrmSizeStepwise`** = C `struct v4l2_frmsize_stepwise`

| Item | arm C | arm Rust | arm | riscv64 C | riscv64 Rust | riscv64 |
|---|---|---|---|---|---|---|
| size | 24 | 24 | match | 24 | 24 | match |
| align | 4 | 4 | match | 4 | 4 | match |
| offset min_width | 0 | 0 | match | 0 | 0 | match |
| offset max_width | 4 | 4 | match | 4 | 4 | match |
| offset step_width | 8 | 8 | match | 8 | 8 | match |
| offset min_height | 12 | 12 | match | 12 | 12 | match |
| offset max_height | 16 | 16 | match | 16 | 16 | match |
| offset step_height | 20 | 20 | match | 20 | 20 | match |

**`FrmSizeEnum`** = C `struct v4l2_frmsizeenum`

| Item | arm C | arm Rust | arm | riscv64 C | riscv64 Rust | riscv64 |
|---|---|---|---|---|---|---|
| size | 44 | 44 | match | 44 | 44 | match |
| align | 4 | 4 | match | 4 | 4 | match |
| offset index | 0 | 0 | match | 0 | 0 | match |
| offset pixel_format | 4 | 4 | match | 4 | 4 | match |
| offset typ (C `type`) | 8 | 8 | match | 8 | 8 | match |
| offset size (C `discrete`) | 12 | 12 | match | 12 | 12 | match |
| offset reserved | 36 | 36 | match | 36 | 36 | match |

**`PixFormat`** = C `struct v4l2_pix_format`

| Item | arm C | arm Rust | arm | riscv64 C | riscv64 Rust | riscv64 |
|---|---|---|---|---|---|---|
| size | 48 | 48 | match | 48 | 48 | match |
| align | 4 | 4 | match | 4 | 4 | match |
| offset width | 0 | 0 | match | 0 | 0 | match |
| offset height | 4 | 4 | match | 4 | 4 | match |
| offset pixelformat | 8 | 8 | match | 8 | 8 | match |
| offset field | 12 | 12 | match | 12 | 12 | match |
| offset bytesperline | 16 | 16 | match | 16 | 16 | match |
| offset sizeimage | 20 | 20 | match | 20 | 20 | match |
| offset colorspace | 24 | 24 | match | 24 | 24 | match |
| offset private (C `priv`) | 28 | 28 | match | 28 | 28 | match |
| offset flags | 32 | 32 | match | 32 | 32 | match |
| offset ycbcr_enc | 36 | 36 | match | 36 | 36 | match |
| offset quantization | 40 | 40 | match | 40 | 40 | match |
| offset xfer_func | 44 | 44 | match | 44 | 44 | match |

**`Format`** = C `struct v4l2_format`

| Item | arm C | arm Rust | arm | riscv64 C | riscv64 Rust | riscv64 |
|---|---|---|---|---|---|---|
| size | 204 | 204 | match | 208 | 208 | match |
| align | 4 | 4 | match | 8 | 8 | match |
| offset typ (C `type`) | 0 | 0 | match | 0 | 0 | match |
| offset fmt | 4 | 4 | match | 8 | 8 | match |

**`RequestBuffers`** = C `struct v4l2_requestbuffers`

| Item | arm C | arm Rust | arm | riscv64 C | riscv64 Rust | riscv64 |
|---|---|---|---|---|---|---|
| size | 20 | 20 | match | 20 | 20 | match |
| align | 4 | 4 | match | 4 | 4 | match |
| offset count | 0 | 0 | match | 0 | 0 | match |
| offset typ (C `type`) | 4 | 4 | match | 4 | 4 | match |
| offset memory | 8 | 8 | match | 8 | 8 | match |
| offset capabilities | 12 | 12 | match | 12 | 12 | match |
| offset flags | 16 | 16 | match | 16 | 16 | match |
| offset reserved | 17 | 17 | match | 17 | 17 | match |

**`Timecode`** = C `struct v4l2_timecode`

| Item | arm C | arm Rust | arm | riscv64 C | riscv64 Rust | riscv64 |
|---|---|---|---|---|---|---|
| size | 16 | 16 | match | 16 | 16 | match |
| align | 4 | 4 | match | 4 | 4 | match |
| offset typ (C `type`) | 0 | 0 | match | 0 | 0 | match |
| offset flags | 4 | 4 | match | 4 | 4 | match |
| offset frames | 8 | 8 | match | 8 | 8 | match |
| offset seconds | 9 | 9 | match | 9 | 9 | match |
| offset minutes | 10 | 10 | match | 10 | 10 | match |
| offset hours | 11 | 11 | match | 11 | 11 | match |
| offset userbits | 12 | 12 | match | 12 | 12 | match |

**`Buffer`** = C `struct v4l2_buffer`

| Item | arm C | arm Rust | arm | riscv64 C | riscv64 Rust | riscv64 |
|---|---|---|---|---|---|---|
| size | 80 | 68 | **MISMATCH** | 88 | 88 | match |
| align | 8 | 4 | **MISMATCH** | 8 | 8 | match |
| offset index | 0 | 0 | match | 0 | 0 | match |
| offset typ (C `type`) | 4 | 4 | match | 4 | 4 | match |
| offset bytesused | 8 | 8 | match | 8 | 8 | match |
| offset flags | 12 | 12 | match | 12 | 12 | match |
| offset field | 16 | 16 | match | 16 | 16 | match |
| offset timestamp | 24 | 20 | **MISMATCH** | 24 | 24 | match |
| offset timecode | 40 | 28 | **MISMATCH** | 40 | 40 | match |
| offset sequence | 56 | 44 | **MISMATCH** | 56 | 56 | match |
| offset memory | 60 | 48 | **MISMATCH** | 60 | 60 | match |
| offset m | 64 | 52 | **MISMATCH** | 64 | 64 | match |
| offset length | 68 | 56 | **MISMATCH** | 72 | 72 | match |
| offset reserved2 | 72 | 60 | **MISMATCH** | 76 | 76 | match |
| offset request_fd | 76 | 64 | **MISMATCH** | 80 | 80 | match |

**`Capability`** = C `struct v4l2_capability`

| Item | arm C | arm Rust | arm | riscv64 C | riscv64 Rust | riscv64 |
|---|---|---|---|---|---|---|
| size | 104 | 104 | match | 104 | 104 | match |
| align | 4 | 4 | match | 4 | 4 | match |
| offset driver | 0 | 0 | match | 0 | 0 | match |
| offset card | 16 | 16 | match | 16 | 16 | match |
| offset bus_info | 48 | 48 | match | 48 | 48 | match |
| offset version | 80 | 80 | match | 80 | 80 | match |
| offset capabilities | 84 | 84 | match | 84 | 84 | match |
| offset device_caps | 88 | 88 | match | 88 | 88 | match |
| offset reserved | 92 | 92 | match | 92 | 92 | match |

**`PlanePixFormat`** = C `struct v4l2_plane_pix_format`

| Item | arm C | arm Rust | arm | riscv64 C | riscv64 Rust | riscv64 |
|---|---|---|---|---|---|---|
| size | 20 | 20 | match | 20 | 20 | match |
| align | 1 | 4 | **mismatch** (benign: C struct is packed) | 1 | 4 | **mismatch** (benign: C struct is packed) |
| offset sizeimage | 0 | 0 | match | 0 | 0 | match |
| offset bytesperline | 4 | 4 | match | 4 | 4 | match |
| offset reserved | 8 | 8 | match | 8 | 8 | match |

**`PixFormatMplane`** = C `struct v4l2_pix_format_mplane`

| Item | arm C | arm Rust | arm | riscv64 C | riscv64 Rust | riscv64 |
|---|---|---|---|---|---|---|
| size | 192 | 192 | match | 192 | 192 | match |
| align | 1 | 4 | **mismatch** (benign: C struct is packed) | 1 | 4 | **mismatch** (benign: C struct is packed) |
| offset width | 0 | 0 | match | 0 | 0 | match |
| offset height | 4 | 4 | match | 4 | 4 | match |
| offset pixelformat | 8 | 8 | match | 8 | 8 | match |
| offset field | 12 | 12 | match | 12 | 12 | match |
| offset colorspace | 16 | 16 | match | 16 | 16 | match |
| offset plane_fmt | 20 | 20 | match | 20 | 20 | match |
| offset num_planes | 180 | 180 | match | 180 | 180 | match |
| offset flags | 181 | 181 | match | 181 | 181 | match |
| offset ycbcr_enc | 182 | 182 | match | 182 | 182 | match |
| offset quantization | 183 | 183 | match | 183 | 183 | match |
| offset xfer_func | 184 | 184 | match | 184 | 184 | match |
| offset reserved | 185 | 185 | match | 185 | 185 | match |

**`MplaneFormat`** = C `struct v4l2_format (fmt.pix_mp)`

| Item | arm C | arm Rust | arm | riscv64 C | riscv64 Rust | riscv64 |
|---|---|---|---|---|---|---|
| size | 204 | 204 | match | 208 | 208 | match |
| align | 4 | 4 | match | 8 | 8 | match |
| offset typ (C `type`) | 0 | 0 | match | 0 | 0 | match |
| offset fmt (C `fmt`) | 4 | 4 | match | 8 | 8 | match |

**`Plane`** = C `struct v4l2_plane`

| Item | arm C | arm Rust | arm | riscv64 C | riscv64 Rust | riscv64 |
|---|---|---|---|---|---|---|
| size | 60 | 60 | match | 64 | 64 | match |
| align | 4 | 4 | match | 8 | 8 | match |
| offset bytesused | 0 | 0 | match | 0 | 0 | match |
| offset length | 4 | 4 | match | 4 | 4 | match |
| offset m | 8 | 8 | match | 8 | 8 | match |
| offset data_offset | 12 | 12 | match | 16 | 16 | match |
| offset reserved | 16 | 16 | match | 20 | 20 | match |

**`Fract`** = C `struct v4l2_fract`

| Item | arm C | arm Rust | arm | riscv64 C | riscv64 Rust | riscv64 |
|---|---|---|---|---|---|---|
| size | 8 | 8 | match | 8 | 8 | match |
| align | 4 | 4 | match | 4 | 4 | match |
| offset numerator | 0 | 0 | match | 0 | 0 | match |
| offset denominator | 4 | 4 | match | 4 | 4 | match |

**`StreamParmFields`** = C `struct v4l2_captureparm`

| Item | arm C | arm Rust | arm | riscv64 C | riscv64 Rust | riscv64 |
|---|---|---|---|---|---|---|
| size | 40 | 40 | match | 40 | 40 | match |
| align | 4 | 4 | match | 4 | 4 | match |
| offset capability | 0 | 0 | match | 0 | 0 | match |
| offset mode (C `capturemode`) | 4 | 4 | match | 4 | 4 | match |
| offset timeperframe | 8 | 8 | match | 8 | 8 | match |
| offset extendedmode | 16 | 16 | match | 16 | 16 | match |
| offset buffers (C `readbuffers`) | 20 | 20 | match | 20 | 20 | match |
| offset reserved | 24 | 24 | match | 24 | 24 | match |

**`StreamParm`** = C `struct v4l2_streamparm`

| Item | arm C | arm Rust | arm | riscv64 C | riscv64 Rust | riscv64 |
|---|---|---|---|---|---|---|
| size | 204 | 204 | match | 204 | 204 | match |
| align | 4 | 4 | match | 4 | 4 | match |
| offset typ (C `type`) | 0 | 0 | match | 0 | 0 | match |
| offset parm (C `parm`) | 4 | 4 | match | 4 | 4 | match |

**`Control`** = C `struct v4l2_control`

| Item | arm C | arm Rust | arm | riscv64 C | riscv64 Rust | riscv64 |
|---|---|---|---|---|---|---|
| size | 8 | 8 | match | 8 | 8 | match |
| align | 4 | 4 | match | 4 | 4 | match |
| offset id | 0 | 0 | match | 0 | 0 | match |
| offset value | 4 | 4 | match | 4 | 4 | match |

**`EncoderCmd`** = C `struct v4l2_encoder_cmd`

| Item | arm C | arm Rust | arm | riscv64 C | riscv64 Rust | riscv64 |
|---|---|---|---|---|---|---|
| size | 40 | 40 | match | 40 | 40 | match |
| align | 4 | 4 | match | 4 | 4 | match |
| offset cmd | 0 | 0 | match | 0 | 0 | match |
| offset flags | 4 | 4 | match | 4 | 4 | match |
| offset raw | 8 | 8 | match | 8 | 8 | match |

**Unions** (size in bytes; the member that sets the size)

| Rust union | C reference | arm C | arm Rust | arm | riscv64 C | riscv64 Rust | riscv64 |
|---|---|---|---|---|---|---|---|
| BufferM | `v4l2_buffer.m` | 4 | 4 | match | 8 | 8 | match |
| PlaneM | `v4l2_plane.m` | 4 | 4 | match | 8 | 8 | match |
| FormatUnion (and MplaneFormatUnion) | `v4l2_format.fmt` | 200 | 200 | match | 200 | 200 | match |
| StreamParmUnion | `v4l2_streamparm.parm` | 200 | 200 | match | 200 | 200 | match |
| FrmSizeUnion | `v4l2_frmsizeenum` stepwise member | 24 | 24 | match | 24 | 24 | match |


### 4.3 `VIDIOC_*` request numbers

One row per `VIDIOC_*` constant in `src/v4l2.rs`. `VIDIOC_S_FMT_MPLANE` is
the same request as `VIDIOC_S_FMT` in the kernel (the same `_IOWR('V', 5,
struct v4l2_format)`), the Rust side gives it its own constant for the
multi-planar view of the struct. `VIDIOC_G_FMT` likewise reads through
`MplaneFormat`.

| Constant | C name | arm C | arm Rust | arm | riscv64 C | riscv64 Rust | riscv64 |
|---|---|---|---|---|---|---|---|
| `VIDIOC_ENUM_FMT` | `VIDIOC_ENUM_FMT` | `0xc0405602` | `0xc0405602` | match | `0xc0405602` | `0xc0405602` | match |
| `VIDIOC_S_FMT` | `VIDIOC_S_FMT` | `0xc0cc5605` | `0xc0cc5605` | match | `0xc0d05605` | `0xc0d05605` | match |
| `VIDIOC_REQBUFS` | `VIDIOC_REQBUFS` | `0xc0145608` | `0xc0145608` | match | `0xc0145608` | `0xc0145608` | match |
| `VIDIOC_QUERYBUF` | `VIDIOC_QUERYBUF` | `0xc0505609` | `0xc0445609` | **MISMATCH** | `0xc0585609` | `0xc0585609` | match |
| `VIDIOC_QBUF` | `VIDIOC_QBUF` | `0xc050560f` | `0xc044560f` | **MISMATCH** | `0xc058560f` | `0xc058560f` | match |
| `VIDIOC_DQBUF` | `VIDIOC_DQBUF` | `0xc0505611` | `0xc0445611` | **MISMATCH** | `0xc0585611` | `0xc0585611` | match |
| `VIDIOC_STREAMON` | `VIDIOC_STREAMON` | `0x40045612` | `0x40045612` | match | `0x40045612` | `0x40045612` | match |
| `VIDIOC_STREAMOFF` | `VIDIOC_STREAMOFF` | `0x40045613` | `0x40045613` | match | `0x40045613` | `0x40045613` | match |
| `VIDIOC_ENUM_FRAMESIZES` | `VIDIOC_ENUM_FRAMESIZES` | `0xc02c564a` | `0xc02c564a` | match | `0xc02c564a` | `0xc02c564a` | match |
| `VIDIOC_QUERYCAP` | `VIDIOC_QUERYCAP` | `0x80685600` | `0x80685600` | match | `0x80685600` | `0x80685600` | match |
| `VIDIOC_G_FMT` | `VIDIOC_G_FMT` | `0xc0cc5604` | `0xc0cc5604` | match | `0xc0d05604` | `0xc0d05604` | match |
| `VIDIOC_S_FMT_MPLANE` | `VIDIOC_S_FMT` | `0xc0cc5605` | `0xc0cc5605` | match | `0xc0d05605` | `0xc0d05605` | match |
| `VIDIOC_G_PARM` | `VIDIOC_G_PARM` | `0xc0cc5615` | `0xc0cc5615` | match | `0xc0cc5615` | `0xc0cc5615` | match |
| `VIDIOC_S_PARM` | `VIDIOC_S_PARM` | `0xc0cc5616` | `0xc0cc5616` | match | `0xc0cc5616` | `0xc0cc5616` | match |
| `VIDIOC_G_CTRL` | `VIDIOC_G_CTRL` | `0xc008561b` | `0xc008561b` | match | `0xc008561b` | `0xc008561b` | match |
| `VIDIOC_S_CTRL` | `VIDIOC_S_CTRL` | `0xc008561c` | `0xc008561c` | match | `0xc008561c` | `0xc008561c` | match |
| `VIDIOC_ENCODER_CMD` | `VIDIOC_ENCODER_CMD` | `0xc028564d` | `0xc028564d` | match | `0xc028564d` | `0xc028564d` | match |
| `VIDIOC_TRY_ENCODER_CMD` | `VIDIOC_TRY_ENCODER_CMD` | `0xc028564e` | `0xc028564e` | match | `0xc028564e` | `0xc028564e` | match |

### 4.4 `v4l2_buffer` on 32-bit ARM musl: the time32 / time64 question

**Facts from the probe.**

| | arm32 musl, C (uapi) | arm32, Rust `Buffer` | riscv64, C and Rust |
|---|---|---|---|
| `sizeof(struct timeval)` | 16 (`tv_sec` 8, align 8) | 8 (`[c_long; 2]`) | 16 |
| `sizeof(long)` | 4 | 4 | 8 |
| `v4l2_buffer` size / alignment | 80 / 8 | 68 / 4 | 88 / 8 |
| `VIDIOC_QUERYBUF` | `0xc0505609` | `0xc0445609` | `0xc0585609` |
| `VIDIOC_QBUF` | `0xc050560f` | `0xc044560f` | `0xc058560f` |
| `VIDIOC_DQBUF` | `0xc0505611` | `0xc0445611` | `0xc0585611` |

musl 1.2 has a 64-bit `time_t` on 32-bit ARM, so `struct timeval` in the
userspace uapi view is 16 bytes with alignment 8. That makes the whole
`v4l2_buffer` 80 bytes, and the size field of the three buffer ioctls
becomes `0x50` instead of `0x44`. The Rust `Buffer` uses
`timestamp: [c_long; 2]`, which is the layout of the *old* time32 header: 68
bytes. The comment at L162-163 of `src/v4l2.rs` ("two `long`s whatever libc's
`time_t` is") is wrong for musl 1.2 (this is F1).

**What it means for the three ioctls.** `VIDIOC_QUERYBUF`, `VIDIOC_QBUF` and
`VIDIOC_DQBUF` are the only requests whose number contains
`sizeof(struct v4l2_buffer)`. tailvision sends the time32 numbers
(`...5609`, `...560f`, `...5611` with size `0x44`). A request is accepted by
the kernel only if its number is one the kernel knows.

**What the kernel's compat handling implies.** As I understand the kernel's
V4L2 core (I did not have kernel sources here, and I did not verify this on a
board): a 32-bit kernel built with `CONFIG_COMPAT_32BIT_TIME` keeps the
old time32 `v4l2_buffer` requests working next to the time64 ones and
converts the timestamp field by field; a 64-bit kernel serving a 32-bit
process uses its compat32 path, whose `v4l2_buffer32` is also 68 bytes, the
same number as the Rust side. In both cases the Rust numbers would work. If a
32-bit kernel is built **without** `CONFIG_COMPAT_32BIT_TIME`, the time32
numbers are unknown and the three ioctls fail with `ENOTTY` (`QUERYBUF`
first, so `start_stream` fails). Whichever way it goes, **only the ioctl
number is at stake, not data**: the fields tailvision reads after `DQBUF`
(`index`, `bytesused`, `m.offset`, `length`) sit at the offsets of the layout
it sends (0, 8, 52, 56; the kernel's time32 struct has the same offsets), and
the kernel converts the rest. So the `bytesused` and `length` that feed
`from_raw_parts` and `mmap` are not corrupted by this ABI difference. The
timestamp is never read; if it were, it would be read from the time32 field
and must not be taken from the 80-byte layout.

**Classification: harmless with default kernel configs, a latent fault.** It
is a handoff to #495 (owner of `src/v4l2.rs`), not a fix: it is a wrong
comment and a choice of layout that was never verified against a kernel. The
in-tree tests cannot catch it, because `ioctl_table` models `timeval` as two
`long`s (F7, status line).

**Failing-test sketch for #495** (runs only on the 32-bit ARM target, e.g.
under qemu-user or on the board; it fails today because the Rust struct is
the time32 one while the test asks for the time64 uapi layout. If #495
decides to keep time32 on purpose, flip the expected values to 68 / `0x44`,
rename the constants `..._TIME32` and fix the comment; the test then pins the
decision instead):

```rust
#[cfg(all(target_arch = "arm", target_env = "musl"))]
#[test]
fn buffer_matches_the_time64_uapi_header() {
    // musl 1.2: time_t is 64-bit, so uapi struct timeval is 16 bytes, align 8.
    assert_eq!(size_of::<Buffer>(), 80);
    assert_eq!(align_of::<Buffer>(), 8);
    assert_eq!(std::mem::offset_of!(Buffer, m), 64);
    assert_eq!(VIDIOC_QUERYBUF, 0xc050_5609);
    assert_eq!(VIDIOC_QBUF, 0xc050_560f);
    assert_eq!(VIDIOC_DQBUF, 0xc050_5611);
}
```

A host-runnable variant that needs no ARM target is to give the in-tree
`Abi` model a `time_t` size and assert `buffer_layout` for
`Abi { long: 4, time: 8 }`; it fails the same way once the code stops
agreeing with it.

riscv64 (C906) needs nothing: `long` is 64-bit, the Rust struct is 88 bytes
and equals the C struct field by field.

### 4.5 Board check needed for the ABI

**Nothing in section 4.1 to 4.4 was run on a board.** The following need a
later check on **tailvision-01** or **tailvision-02** (or a Pi Zero class
board for the arm32 target):

1. Whether the running kernel accepts `VIDIOC_QUERYBUF` `0xc0445609`,
   `VIDIOC_QBUF` `0xc044560f` and `VIDIOC_DQBUF` `0xc0445611` (the Rust
   numbers), and what it does with the 80-byte forms. Read the
   `CONFIG_COMPAT_32BIT_TIME` setting of that kernel (`/proc/config.gz` or the
   build config) and `uname -r`.
2. The real `struct v4l2_buffer` size the kernel copies in and out: a `strace
   -e trace=ioctl` of a capture shows the request numbers actually used.
3. The V4L2 behaviours listed in section 2 (POLLERR after a UVC unplug, a
   driver that writes into a dequeued buffer, read-only `mmap`).
4. riscv64: that the 88-byte numbers are accepted on the C906 kernel. The
   layouts match the uapi header, but the target kernel's own headers were not
   available.

### Miri

**Verdict: no undefined behaviour was found** in the kernel-free pure-Rust
parts of `src/v4l2.rs`, on the host and under both cross-interpreted targets.
No fault comes out of this step. Miri says nothing about the kernel side
(ioctl, mmap, real driver behaviour); that stays a board question (section 2).

**Toolchain.** `rustc 1.103.0-nightly (1e69bab43 2026-12-19)`,
`miri 0.1.0 (1e69bab43c 2026-12-19)` (components `miri` and `rust-src` on the
nightly channel; stable stays the project toolchain).

**What ran.** Real `mmap`, `ioctl` and `poll` cannot run under Miri, so the
pure logic was split into a scratch crate under `$TMPDIR` (not committed; no
file under `src/` was touched): `frame_span` (copied verbatim from
`src/v4l2.rs`), and a `FakeStream` whose "mappings" are heap blocks from
`alloc_zeroed`, freed in `Drop` as `Stream` does with `munmap`, with the same
`slice::from_raw_parts(p, used)` call as `next_frame`. Commands:

```
cargo +nightly miri test                                        # host x86_64
cargo +nightly miri test --target arm-unknown-linux-musleabihf
cargo +nightly miri test --target riscv64gc-unknown-linux-musl
cargo +nightly miri test -- --ignored                           # the UAF test
```

**Harness source (reproducible).** The scratch crate, in full. Put the two
files in a fresh directory under `$TMPDIR` (never in the repo) as
`Cargo.toml` and `src/lib.rs`, add the targets and Miri, then run the commands
above from that directory:

```
rustup toolchain install nightly --component miri --component rust-src
rustup +nightly target add arm-unknown-linux-musleabihf riscv64gc-unknown-linux-musl
```

`Cargo.toml`:

```toml
[package]
name = "fakestream"
version = "0.0.0"
edition = "2021"
```

`src/lib.rs`:

```rust
use std::alloc::{alloc_zeroed, dealloc, Layout};
use std::io;

/// Copied verbatim from src/v4l2.rs.
pub fn frame_span(
    maps: &[(*mut u8, usize)],
    index: u32,
    bytesused: u32,
) -> io::Result<(*mut u8, usize)> {
    let &(p, len) = usize::try_from(index)
        .ok()
        .and_then(|i| maps.get(i))
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "driver dequeued buffer {index}, but only {} are mapped",
                    maps.len()
                ),
            )
        })?;
    let used = usize::try_from(bytesused).unwrap_or(usize::MAX).min(len);
    Ok((p, used))
}

/// Stand-in for `Stream`: the "mappings" are zeroed heap blocks, freed in Drop
/// as `Stream` munmaps.
pub struct FakeStream {
    pub maps: Vec<(*mut u8, usize)>,
}

impl FakeStream {
    pub fn new(lens: &[usize]) -> Self {
        let maps = lens
            .iter()
            .map(|&l| (unsafe { alloc_zeroed(Layout::array::<u8>(l).unwrap()) }, l))
            .collect();
        FakeStream { maps }
    }

    /// `frame_span`, then the same `from_raw_parts` as `next_frame`, then `f`.
    pub fn next_frame<R>(
        &mut self,
        index: u32,
        bytesused: u32,
        f: impl FnOnce(&[u8]) -> R,
    ) -> io::Result<R> {
        let (p, used) = frame_span(&self.maps, index, bytesused)?;
        let frame = unsafe { std::slice::from_raw_parts(p, used) };
        Ok(f(frame))
    }
}

impl Drop for FakeStream {
    fn drop(&mut self) {
        for &(p, len) in &self.maps {
            unsafe { dealloc(p, Layout::array::<u8>(len).unwrap()) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test] fn index_in_range_ok()            { let mut s = FakeStream::new(&[16, 8]); assert_eq!(s.next_frame(1, 8, |b| b.len()).unwrap(), 8); }
    #[test] fn index_out_of_range_is_error()  { let mut s = FakeStream::new(&[16, 8]); for i in [2, 3, u32::MAX] { assert!(s.next_frame(i, 4, |_| ()).is_err()); } }
    #[test] fn empty_maps_is_error()          { assert!(frame_span(&[], 0, 0).is_err()); }
    #[test] fn bytesused_clamped_to_len()     { let mut s = FakeStream::new(&[16, 8]); assert_eq!(s.next_frame(1, 1000, |b| b.len()).unwrap(), 8); assert_eq!(s.next_frame(0, u32::MAX, |b| b.len()).unwrap(), 16); }
    #[test] fn bytesused_zero_is_empty_slice(){ let mut s = FakeStream::new(&[8]); assert_eq!(s.next_frame(0, 0, |b| b.len()).unwrap(), 0); }
    #[test] fn whole_frame_readable()         { let mut s = FakeStream::new(&[16]); assert_eq!(s.next_frame(0, 16, |b| b.iter().map(|&x| x as u32).sum::<u32>()).unwrap(), 0); }
    #[test] fn drop_frees_every_mapping_once(){ drop(FakeStream::new(&[4, 4, 4])); }
    #[test] #[ignore = "intentional UB: run under Miri to see the report"]
    fn uaf_when_mapping_dropped_before_slice() {
        let s = FakeStream::new(&[16]);
        let (p, n) = frame_span(&s.maps, 0, 16).unwrap();
        let sl = unsafe { std::slice::from_raw_parts(p, n) };
        drop(s);
        assert_eq!(sl[0], 0); // Miri: use after free
    }
}
```

Re-run for this note on `rustc 1.103.0-nightly (47a8f579a 2026-12-20)`,
`miri 0.1.0 (47a8f579a6 2026-12-20)`: host, arm musl and riscv64 musl each give
7 passed, 0 failed, 1 ignored; `-- --ignored` gives `error: Undefined
Behavior: reference not dereferenceable: ... has been freed, so this pointer is
dangling` at the `sl[0]` line of the UAF test (alloc id and line numbers
differ from the report quoted below). Same verdicts as the table.

| Target | Result |
|---|---|
| host `x86_64-unknown-linux-gnu` | 7 passed, 0 failed, 1 ignored (UAF) |
| `arm-unknown-linux-musleabihf` (32-bit, interpreted) | 7 passed, 0 failed, 1 ignored |
| `riscv64gc-unknown-linux-musl` (interpreted) | 7 passed, 0 failed, 1 ignored |

The 7 passes cover: an in-range index; an out-of-range index (2, 3,
`u32::MAX`) giving an error, not a panic; an empty map list; `bytesused`
clamped to the mapping length (1000 and `u32::MAX`); `bytesused == 0` as an
empty slice; reading the whole frame; and `Drop` freeing each mapping exactly
once. The suite also passes at 32-bit width, so the `usize::try_from` and
`min(len)` arithmetic is clean there.

**The intentional use-after-free (proof that Drop order matters).** The 8th
test keeps a slice past the drop of the stream, the order `Stream` must never
have. Miri reports it at once:

```
error: Undefined Behavior: reference not dereferenceable: alloc39903 has been
freed, so this pointer is dangling
  --> src/lib.rs:47:20
47 |         assert_eq!(sl[0], 0);
   |                    ^^^^^ Undefined Behavior occurred here
help: alloc39903 was deallocated here:
26 |  for &(p, len) in &self.maps { unsafe { dealloc(p, Layout::array::<u8>(len).unwrap()) } }
```

So Miri does catch the failure the design avoids: in the real code the slice
is a `&[u8]` with a higher-ranked lifetime inside `next_frame`, and `Stream`
borrows `&Device` (section 3.2 (a) and (d)).

**Pure-logic test sketch for #495.** The 8 scratch tests, as they could be
adopted (`FakeStream::new(&[len, ...])` is the heap stand-in;
`FakeStream::next_frame(index, bytesused, f)` is `frame_span`, then
`from_raw_parts`, then `f`):

```rust
#[test] fn index_in_range_ok()            { let mut s = FakeStream::new(&[16, 8]); assert_eq!(s.next_frame(1, 8, |b| b.len()).unwrap(), 8); }
#[test] fn index_out_of_range_is_error()  { let mut s = FakeStream::new(&[16, 8]); for i in [2, 3, u32::MAX] { assert!(s.next_frame(i, 4, |_| ()).is_err()); } }
#[test] fn empty_maps_is_error()          { assert!(frame_span(&[], 0, 0).is_err()); }
#[test] fn bytesused_clamped_to_len()     { let mut s = FakeStream::new(&[16, 8]); assert_eq!(s.next_frame(1, 1000, |b| b.len()).unwrap(), 8); assert_eq!(s.next_frame(0, u32::MAX, |b| b.len()).unwrap(), 16); }
#[test] fn bytesused_zero_is_empty_slice(){ let mut s = FakeStream::new(&[8]); assert_eq!(s.next_frame(0, 0, |b| b.len()).unwrap(), 0); }
#[test] fn whole_frame_readable()         { let mut s = FakeStream::new(&[16]); assert_eq!(s.next_frame(0, 16, |b| b.iter().map(|&x| x as u32).sum::<u32>()).unwrap(), 0); }
#[test] fn drop_frees_every_mapping_once(){ drop(FakeStream::new(&[4, 4, 4])); }
#[test] #[ignore = "intentional UB: run under Miri to see the report"]
fn uaf_when_mapping_dropped_before_slice() {
    let s = FakeStream::new(&[16]);
    let (p, n) = frame_span(&s.maps, 0, 16).unwrap();
    let sl = unsafe { std::slice::from_raw_parts(p, n) };
    drop(s);
    assert_eq!(sl[0], 0); // Miri: use after free
}
```

In the current tree `frame_span` already is the pure lookup over
`&[(*mut u8, usize)]`, with the host test
`frame_span_rejects_an_unmapped_buffer_index_and_clamps_bytesused`; the
sketch above ports onto it directly.

**Real-crate Miri.** `cargo +nightly miri test --bin tailvision fourcc` and
`v4l2::tests::ioctl_numbers` are usable for later runs. Tests that open files
need `MIRIFLAGS=-Zmiri-disable-isolation`, or are not Miri-testable (real
syscalls: `poll`, `ioctl`, `mmap`).

**Correction to section 3 (F4).** The current tree already has `frame_span`
(commit `94235eb`, "reject a dequeued buffer index we never mapped instead of
panicking"), which does the checked lookup and the `bytesused` clamp. The
statements in section 3 that the index is unchecked (site 19, point (b), F4
and its `mapping` sketch) therefore no longer hold for `next_frame`: an
out-of-range index gives `InvalidData`, and the Miri index tests above run
exactly that. F3 (no requeue after a panic in `f` or a failed final `QBUF`)
is unaffected. Section 3 has since been reconciled: F4 is marked fixed there and the line
numbers are those of `626defa`.

### src/libcamera.rs and src/netmgr/wpa.rs

Note: sound-proc's handoff text was not available to this item, so the table
and H1/H2 below are re-derived from `grep -n unsafe src/libcamera.rs
src/netmgr/wpa.rs` and the code at ccade30. `wpa.rs` has 2 `unsafe` blocks
(`alive`, `signal`), not 3; `signal` is reached from 3 call sites
(`stop_pidfile` twice, `stop_procs` twice). `libcamera.rs` has 3 sites in
non-test code (lines 147, 155, 185) plus 3 in a test (1253, 1262, 1265).

| Site | What it does | Safety argument | Fault? |
|---|---|---|---|
| `src/libcamera.rs:147` `getpid()` | records the parent pid before the fork | No pointers, no preconditions, cannot fail. | No |
| `src/libcamera.rs:155` `pre_exec` closure: `prctl(PR_SET_PDEATHSIG, SIGTERM)`, `getppid`, `signal(SIGTERM, SIG_DFL)`, `raise` | in the forked child: ask for SIGTERM when the parent thread dies; if the parent already died, terminate at once | Only async-signal-safe calls, no allocation (the `Err` path calls `last_os_error`, which reads errno only). The `getppid() != parent` check closes the race where the parent dies between fork and `prctl`: the kernel does not signal a child whose parent was already gone, so the child compares itself. `SIG_DFL` first, because the inherited tokio SIGTERM handler would swallow the signal (fixed in 1d5bcdb, test `orphan_check_kills_the_child_even_when_sigterm_is_handled`). | No |
| `src/libcamera.rs:185` `kill(pid, SIGTERM)` in `stop_child` | polite stop of the still program | The pid is our own child and is not yet reaped, so it cannot be recycled (a zombie keeps its pid). `child.id()` is converted with `try_from`. Result ignored: ESRCH can only mean the child just exited, and the loop then sees it in `try_wait`; EINTR does not occur for `kill`. | No |
| `src/netmgr/wpa.rs:105` `kill(pid, 0)` in `Real::alive` | existence probe | No memory involved. `pid_of` rejects `pid <= 0`; the `stop_procs` pids come from `/proc` and are > 0, so `kill(0/-1/-n, ..)` (process group or everyone) is not reachable. `== 0` is false for ESRCH and also for EPERM (reported as "not alive"; we run as root, so EPERM is not expected). | Weak (H1), fixed in `6b0b6b6`: callers check argv[0] first |
| `src/netmgr/wpa.rs:110` `kill(pid, sig)` in `Real::signal` | SIGTERM, then SIGKILL | Same pid range argument. Return value (ESRCH, EPERM) is discarded; harmless for SIGTERM, but see H1/H2. | Yes (H1, H2), fixed in `6b0b6b6`: callers check argv[0] before SIGTERM and again before SIGKILL |

Points checked:

- **PDEATHSIG parent-death race.** Covered by the `getppid() != parent` check
  above. The signal follows the spawning *thread*, not the process;
  `run_camera` blocks that thread until the child exits, so it only fires when
  tailvision goes away. A remaining window: `getppid()` is read after
  `prctl`, so a parent that dies after the `prctl` is signalled by the kernel
  and one that dies before is caught by the compare. No gap.
- **EINTR.** `kill`, `prctl`, `getppid`, `getpid` do not return EINTR. The
  wait loops use `try_wait` plus 50 ms sleep, and `sleep(...).await`, so none
  depends on a syscall restart.
- **ESRCH.** Ignored on purpose in `libcamera.rs`. In `wpa.rs` it is ignored
  too, which is correct for "already gone" but hides the wrong-target case
  (H1).
- **Pid reuse of `kill` on a pid read from a file.** The pid file under
  `/run/tailvision` or `/run/udhcpc.*.pid` can outlive the daemon (crash,
  SIGKILL, power loss on a tmpfs that is not cleared within one boot).
  `pid_of` only checks `kill(pid, 0)`, so a recycled pid passes, and the
  daemon-stop path then sends SIGTERM and, after 2 s, SIGKILL to an unrelated
  process. On a small embedded system with a 32768 pid space and a bring-up
  that forks a lot, this is unlikely but not impossible.

#### Handoff to #536 (owner of `src/netmgr/wpa.rs`; not edited here)

**H1: a pid file is trusted without checking what the pid is.** `pid_of`
(`wpa.rs:179`) returns any live pid > 0 from the file; `stop_pidfile`
(`wpa.rs:189`) signals it, and sends SIGKILL after 2 s. A stale file whose
pid was recycled kills an unrelated process. Fix options: check
`/proc/<pid>/comm` or `cmdline` against the expected program (works on any
kernel), or open a pidfd at start (`pidfd_open(2)`, Linux >= 5.3; confirm the
board kernel before choosing it) and signal with `pidfd_send_signal`, which
cannot hit a recycled pid. Failing-test sketch (the `Sys` trait already has
a fake in the module tests; add a `comm`/`cmdline` method or reuse
`processes()`):

```rust
#[tokio::test]
async fn stop_pidfile_does_not_signal_a_recycled_pid() {
    let sys = FakeSys::new();
    // pid 4242 is alive but is "sleep", not hostapd
    sys.add_process(4242, &["sleep", "100"]);
    sys.write_file(HOSTAPD_PID, "4242\n");
    stop_pidfile(&sys, HOSTAPD_PID).await;
    assert!(sys.signals().is_empty(), "signalled an unrelated process: {:?}", sys.signals());
}
```

Fails today (SIGTERM, then SIGKILL, are recorded); passes once `pid_of`
verifies the program name or a pidfd is used.

**H2: check-then-kill race in `stop_procs` and `stop_pidfile`, with the result
of `kill` dropped.** `alive(pid)` and the following `signal(pid, SIGKILL)` are
two steps: the process may exit in between and its pid be reused (the pid
space is small and `procs_on` ran up to `grace` earlier). `stop_pidfile` also
re-reads the file in the loop but sends SIGKILL to the *first* pid, so a
daemon that restarted and rewrote the file is killed or a new one is missed.
Fix: make `signal` return `Result` (ESRCH = done, EPERM = report), re-verify
the pid (name or pidfd) immediately before SIGKILL, and compare the re-read
pid with the original. Failing-test sketch:

```rust
#[tokio::test]
async fn sigkill_goes_only_to_the_process_we_asked() {
    let sys = FakeSys::new();
    sys.add_process(500, &["hostapd", "-i", "wlan0"]);
    sys.write_file(HOSTAPD_PID, "500\n");
    // the daemon ignores SIGTERM, then exits; pid 500 is taken by a new
    // unrelated process and the pid file is rewritten before the 2 s are up
    sys.on_sleep(|s| { s.replace_process(500, &["sleep", "1"]); });
    stop_pidfile(&sys, HOSTAPD_PID).await;
    assert!(!sys.signals().contains(&(500, libc::SIGKILL)));
}
```

(The fake helpers `add_process`, `write_file`, `on_sleep`, `signals` are
sketch names; adapt them to the existing fake `Sys` in the module tests.)
Both sketches were not run; they are outlines for the owner.

#### Board check needed

The cvi-still `PR_SET_PDEATHSIG` behaviour on the LicheeRV Nano
(tailvision-01 / tailvision-02) was not run on a board. Host tests
(`die_with_parent_of`, including the orphan case) pass on x86_64 Linux only.
A later board check should kill -9 tailvision while a still is running and
confirm that cvi-still gets SIGTERM, stops its video pipeline and releases
the camera, and should read `uname -r` for the pidfd decision in H1.

#### Second pass: sound-proc result (per-site entries, L1, H1, H2)

The text above was re-derived from the code; the text below is the
sound-proc result. Both are kept; where they differ on line numbers, trust
the current tree.

Result: 5 `unsafe` blocks reviewed in non-test code (3 in `src/libcamera.rs`,
2 in `src/netmgr/wpa.rs`). The scope table in section 1 says 3 for `wpa.rs`;
`grep -n unsafe src/netmgr/wpa.rs` finds only 2 (lines 104 and 109), so the
third is not there at this commit. Nothing in these blocks is undefined
behaviour: no pointer is dereferenced, and the only arguments are integers.
The faults are about **which process receives the signal**. Nothing here ran
on a board.

- `src/libcamera.rs` had one fault (L1). It is fixed in the tree (commit
  `1d5bcdb`), with a test.
- `src/netmgr/wpa.rs` has two faults (H1, H2). The file belonged to plan
  #536 (with `src/supervisor.rs`), so the audit did not edit it. **Both are
  now fixed in `6b0b6b6` (plan #591)**, with the argv[0] identity check (no
  pidfd). Tests: `stop_pidfile_does_not_signal_a_process_that_is_not_the_daemon`,
  `hotspot_running_ignores_a_stranger_in_the_pid_file` (H1);
  `stop_procs_does_not_sigkill_a_pid_reused_during_the_grace_wait`,
  `stop_pidfile_does_not_sigkill_a_pid_reused_during_the_grace_wait` (H2);
  `1b6eeac` added `stop_procs_sends_no_sigterm_to_a_pid_that_is_no_longer_the_daemon`
  and `stop_pidfile_does_not_signal_a_stranger_the_pid_file_names_during_the_wait`.

#### Per-site table

| # | Site | Call | Verdict |
|---|---|---|---|
| 1 | `src/libcamera.rs:147` (`die_with_parent`) | `getpid()` | Sound. Always succeeds, no pointer. |
| 2 | `src/libcamera.rs:155` (`die_with_parent_of`) | `pre_exec` closure: `prctl(PR_SET_PDEATHSIG)`, `getppid`, `signal`, `raise` | Sound after the fix L1. |
| 3 | `src/libcamera.rs:185` (`stop_child`) | `kill(child, SIGTERM)` | Sound. Pid is our own un-reaped child. |
| 4 | `src/netmgr/wpa.rs:104` (`Real::alive`) | `kill(pid, 0)` | Sound call; weak as an identity check (H1). |
| 5 | `src/netmgr/wpa.rs:109` (`Real::signal`) | `kill(pid, sig)` | Call is sound; the pid can be a stranger (H1, H2). |

#### `src/libcamera.rs`

**Site 1, `getpid` (L147).** It is read in the parent, before `spawn`, and
moved into the closure. `getpid` cannot fail and is async-signal-safe. Reading
it in the parent is the right choice: calling it in the child would give the
child's own pid. The comment's "runs before the fork" is correct. Sound.

**Site 2, `pre_exec` with `PR_SET_PDEATHSIG` (L155).** The closure runs in the
forked child between `fork` and `exec`. Only `prctl`, `getppid`, `signal` and
`raise` are called, all async-signal-safe: no allocation, no lock. The
`SIGTERM as c_ulong` argument matches `prctl(2)`'s `unsigned long`. A failed
`prctl` is returned as `Err`, so `spawn` fails; it does not run unprotected.
Points checked:

- *Parent dies between `fork` and `prctl`.* PDEATHSIG is only delivered for a
  parent that dies after it is set, so this window needs the `getppid() !=
  parent` re-check, and the code has it.
- *The thread, not the process.* PDEATHSIG follows the spawning thread. The
  doc comment says so and `run_camera` waits on that thread until the child
  exits (the sound-proc review confirmed this).
- *`PDEATHSIG` survives `exec`*, except when the exec'd file is set-uid/gid.
  `cvi-still` and `rpicam-still` are not.
- **Fault L1 (fixed).** In the orphan branch the code called `raise(SIGTERM)`
  with tailvision's handlers still installed in the child (tokio installs a
  `SIGTERM` handler). The handler swallows the signal; `exec` then resets
  caught signals to default, but the signal was already consumed, so the still
  program ran on orphaned and kept the camera. **Fix:** `signal(SIGTERM,
  SIG_DFL)` before `raise(SIGTERM)` (commit `1d5bcdb`). **Test:**
  `orphan_check_kills_the_child_even_when_sigterm_is_handled` installs a no-op
  `SIGTERM` handler, calls `die_with_parent_of` with a wrong parent pid (`getpid()
  + 1`), spawns `sleep 30` and asserts it ends with `SIGTERM` within 3 s. The
  seam `die_with_parent_of` was added so the test needs no real dying parent.
  The test spawns a child and sets a process-wide signal handler for a short
  time, so it takes the module's `TURN` lock.
- *Open, board only.* The behaviour of `cvi-still` itself on tailvision-01/02
  when it receives `SIGTERM` from PDEATHSIG (does it release the video
  pipeline, within `TERM_GRACE`?) is **unverified**. The host test uses
  `sleep` and a shell `trap`. This needs a later board check on tailvision-01
  or tailvision-02.

**Site 3, `kill(child, SIGTERM)` in `stop_child` (L185).** `child.id()` is
`u32`, converted with `try_from`, so no wrap to a negative pid (which would
signal a process group). The child has not been reaped when `kill` runs, since
`try_wait`/`wait` come after, so the pid cannot have been recycled: a zombie
keeps its pid. This is the one `kill` in the tree that has no pid-reuse race.
`kill`'s result is ignored on purpose; `ESRCH` just means the child is already
gone. Sound.

#### `src/netmgr/wpa.rs`

Both blocks are one-line wrappers in `Real`, behind the `Sys` trait. The
calls are sound. The pids come from two places: `pid_of` (a pid file under
`/run/tailvision/`) and `procs_on` (a scan of `/proc/*/cmdline`).

**Site 4, `kill(pid, 0)` in `alive` (L104).** Signal 0 sends nothing. A pid
`<= 0` would mean a process group or "all processes", but `pid_of` rejects
`pid <= 0`, and `procs_on` only yields parsed positive directory names.
`EPERM` makes `alive` return false; tailvision runs as root, so this is
moot. Sound as a call. As an *identity* test it only says "some process has
this pid" (H1).

**Site 5, `kill(pid, sig)` in `signal` (L109).** Used with `SIGTERM` and
`SIGKILL`. The comment says the pid comes from "our own pid file or /proc".
That is true, but it does not make it *ours*: it is only a number that was
once ours.

**Pid-reuse race.** A pid is a name that the kernel hands out again.
`kill(pid, ...)` has no way to say "the process that had this pid when I
read the file". Two places depend on that.

##### H1: a stale pid file kills an unrelated process. Handoff to #536

**Status in the current tree (plan #591): fixed, host only, commit `6b0b6b6`.**
`Sys::cmdline(pid)` reads the process's argv; the helpers `named`, `is_program`
and `works_on` compare the basename of argv[0] (from `/proc/<pid>/cmdline`) with the expected
program. `pid_of` and `stop_pidfile` now take that program, so a pid file that
names another process is treated as stale and nothing is signalled, and
`hotspot_running` no longer reports a stranger as the hotspot. Tests:
`stop_pidfile_does_not_signal_a_process_that_is_not_the_daemon`,
`hotspot_running_ignores_a_stranger_in_the_pid_file`. Fix option chosen: the
argv[0] check (option 1 below); pidfd was not used. Verified by unit tests
on the host and by the stale-pid-file check on tailvision-01 (see "What stays
open"); the hotspot side was not run on the board.

`pid_of` reads `SUPPLICANT_PID`, `HOSTAPD_PID`, `HOTSPOT_DNSMASQ_PID`,
`USB_DNSMASQ_PID` and `udhcpc_pid(iface)`, and accepts the pid if
`kill(pid, 0) == 0`. It never checks that the process is wpa_supplicant,
hostapd, dnsmasq or udhcpc. After an unclean stop (power loss, OOM,
`SIGKILL` of tailvision) the file stays. If `/run` is not a tmpfs on the
image, it even survives a reboot. A fresh boot hands out small pids again, so
the number in the file is often taken by some other daemon. `stop_pidfile`
then sends it `SIGTERM`, waits 2 s, and sends `SIGKILL` to whatever it is.
`hotspot_running` has the same weakness in the other direction: a live
stranger makes it report the hotspot as running.

Cost: low probability per boot, high impact (it can kill `sshd` or tailvision's
own helper). It needs no device to confirm.

Fix options for #536, cheapest first:

1. Before signalling, read `/proc/<pid>/comm` (or `cmdline` argv[0] as
   `procs_on` already does) and require the expected program name. Works on
   any kernel. Add a `Sys::comm(pid)` or reuse `Sys::processes()`.
2. Open `pidfd_open(pid)` and signal it with `pidfd_send_signal`. This closes
   the race after the check, too. It needs Linux 5.3 or newer: **confirm the
   board kernel before choosing it** (not checked here, no device). If the
   board is older, use option 1.

*Failing-test sketch, addressed to #536.* In the `tests` module of
`src/netmgr/wpa.rs`, on the `Fake` system (its `signal` removes the process on
`SIGTERM`/`SIGKILL`, so a survivor means "not signalled"):

```rust
#[tokio::test]
async fn stop_pidfile_does_not_signal_a_process_that_is_not_the_daemon() {
    let f = Fake::new();
    // pid 4242 is a stranger that reuses the number left in the pid file.
    f.procs.lock().unwrap().insert(
        4242,
        Proc { cmd: vec!["/usr/sbin/sshd".into(), "-D".into()], exits_at: None },
    );
    f.write(HOSTAPD_PID, "4242\n");
    stop_pidfile(&f, HOSTAPD_PID).await;
    // Fails today: sshd was sent SIGTERM and is gone from the fake table.
    assert!(f.procs.lock().unwrap().contains_key(&4242));
    // The stale file is still cleaned up.
    assert!(!Path::new(&f.path(HOSTAPD_PID)).exists());
}
```

This needs `stop_pidfile` to take the expected program (for example
`stop_pidfile(sys, HOSTAPD_PID, "hostapd")`); adapt the call to the signature
chosen. `hotspot_running` deserves the same test with `assert!(!hotspot_running(&f))`.
Run it before the fix to see it fail, then keep it as the regression test.

**Host run (2fce634, scratch copy, test pasted unchanged, `cargo test
stop_pidfile_does_not`): fails today: yes.** `panicked at
src/netmgr/wpa.rs:2388:9: assertion failed:
f.procs.lock().unwrap().contains_key(&4242)`. It compiles with today's
`stop_pidfile(&f, HOSTAPD_PID)` signature.

##### H2: SIGKILL goes to a pid that was last checked up to 2 s earlier. Handoff to #536

**Status in the current tree (plan #591): fixed, host only, commit `6b0b6b6`.**
The identity check of H1 is repeated immediately before SIGKILL in both
`stop_pidfile` and `stop_procs`, so a pid reused during the grace wait is not
killed. Tests: `stop_procs_does_not_sigkill_a_pid_reused_during_the_grace_wait`,
`stop_pidfile_does_not_sigkill_a_pid_reused_during_the_grace_wait`, and
`stop_procs_and_stop_pidfile_still_end_a_daemon_that_ignores_sigterm` (the
real daemon still gets SIGKILL). Verified by unit tests on the host. On
tailvision-01 only the stale-pid-file path of H1 was run (see "What stays
open"); the SIGKILL-after-reuse race of H2 cannot be provoked on a board and was
not run there. No pidfd is used.

`stop_pidfile` and `stop_procs` send `SIGTERM`, poll for up to 2 s (100 ms
steps), and then send `SIGKILL` to the same pid number. Between the
`SIGTERM` and the `SIGKILL` the daemon may have exited and its pid been
reused. The check before `SIGKILL` is `pid_of` (the file is still there) or
`alive` (any process with that pid), neither of which looks at identity.
`stop_procs` also takes its pid list from a `/proc` scan and signals those
pids up to `grace` later (3 s for `wpa_supplicant`), so the first `SIGTERM`
can also hit a pid that has been recycled since the scan.

Pid wrap on a small embedded system is slow (`pid_max` is 32768 by default on
a 32-bit kernel), and the window is about 2 to 5 s, so this is a much smaller
risk than H1. It is listed because the fix is the same code: once H1's
identity check exists, call it again immediately before `SIGKILL`, or hold a
pidfd from the first scan.

*Failing-test sketch, addressed to #536.* The fake clock only moves when the
code sleeps, so the swap can be done in a `sleep` hook. Add to `Fake` an
optional `on_sleep: Mutex<Option<Box<dyn Fn(&Fake) + Send>>>` that
`Sys::sleep` calls after it advances the clock:

```rust
#[tokio::test]
async fn stop_procs_does_not_sigkill_a_pid_reused_during_the_grace_wait() {
    let f = Fake::new();
    let pid = f.spawn(&["wpa_supplicant", "-i", "wlan0"], None, None);
    // After the first sleep the daemon is gone and a stranger has its pid.
    *f.on_sleep.lock().unwrap() = Some(Box::new(move |f: &Fake| {
        f.procs.lock().unwrap().insert(
            pid,
            Proc { cmd: vec!["/usr/sbin/sshd".into()], exits_at: None },
        );
    }));
    stop_procs(&f, "wpa_supplicant", "wlan0", Duration::ZERO).await;
    // Fails today: the stranger gets SIGKILL because alive(pid) is true.
    assert!(f.procs.lock().unwrap().contains_key(&pid));
}
```

**Host run (2fce634, scratch copy): fails today: yes, with two changes the
sketch lacked.** (1) The fake's `signal` removes a process at once on
`SIGTERM`, so the loop never sleeps, the hook never fires and the sketch would
pass vacuously. In the scratch copy `signal` ignored `SIGTERM` while the hook
was armed (a daemon that is slow to exit). (2) `on_sleep` was a
`static ON_SLEEP: Mutex<Option<Box<dyn Fn(&Fake) + Send>>>` called from
`sleep`, not a field. Result: `panicked at src/netmgr/wpa.rs:2403:9: assertion
failed: f.procs.lock().unwrap().contains_key(&pid)` (the reused pid got
`SIGKILL`). A real test needs the fake to be able to delay `SIGTERM` (a knob
on `Fake`), not only the hook.
(As first written the sketch was not compiled; `on_sleep` does not exist. It is a
description of the interleaving. If #536 prefers, test the identity helper
directly: `assert!(!is_program(&f, pid, "wpa_supplicant"))` for a stranger.)

*Not a fault, checked.* `pid_of` rejects `pid <= 0`, so a pid file holding `0`
or `-1` cannot reach `kill(0, ..)` (own process group) or `kill(-1, ..)` (all
processes); `stop_pidfile_removes_a_stale_file_without_signalling` covers a
dead number. A pid file with trailing text or a number above `i32::MAX`
fails to parse and is treated as stale. `kill`'s return value is ignored in
`signal`; the next `alive`/`pid_of` poll observes the outcome, which is fine.

#### What stays open

Board results of plan #591 (tailvision-01, LicheeRV Nano, riscv64; the console
tailvision-01-console was kept as the way back and was not needed).

**Kernel and pidfd.** The board kernel is Linux 5.10.4 per
`docs/recording-check.md` (`5.10.4-tag-20261109`, measured on tailvision-02,
same SD image family). `uname -r` on tailvision-01 itself, measured
2026-12-25 (item board-recheck-doc): **`5.10.4-tag-20261109`**, the same
string. pidfd (Linux >= 5.3) would be available, but
the decision is: **not used**. The argv[0] check works on every kernel and is
enough for H1; H2 is closed by repeating it right before SIGKILL, which
leaves only a very short window.

**Track A (install and service check, done).** `/usr/bin/tailvision` is the
build of `80c7f79` (contains `6b0b6b6`, `1b6eeac`, `0efd50b`). The previous
binary is kept as `/usr/bin/tailvision.orig` and as
`/usr/bin/tailvision.pre591`; `S96tailvision` was restarted and the service
ran. A stale pid file (`USB_DNSMASQ_PID`, reached through the start-up call,
planted between stop and start) pointing at a harmless process (a planted `sleep`): the stop path
left that process alive. The handoff notes of that session report the service
as running but give no `/mcp`, `/shot.jpg` or tailnet output; those were
measured in the re-read below.

*Re-read on 2026-12-25 (item board-recheck-doc).* The board was then running a
later build (5881936 bytes, sha256 `afa3be4a...7124`, installed 2026-12-24 by
other work), and `git log 80c7f79..HEAD -- src Cargo.toml Cargo.lock build.rs`
lists behaviour commits (for example `efee96b` record_cleanup, `54f8861` and
`436eb07` in `src/pipeline.rs`), so the tip `9b2e5fc` was cross-built with
`cargo build --release --target riscv64gc-unknown-linux-musl` and installed as
`/usr/bin/tailvision`: **5883264 bytes, sha256
`3b27b4309336c198c62ad11948bda93d5751fdca82db7582f720bed65562111d`**. Kept
next to it: `/usr/bin/tailvision.orig` (6482488 bytes), `.pre591` (5789088
bytes) and the replaced build as `.pre-recheck`. `S96tailvision` was stopped
and started; tailvision came up. Tailnet: `tailscale status` on the board lists
`tailvision-01` as itself (linux) and `tailscale ip -4` answers. From the task
machine, over the tailnet (the name `tailvision-01` does not resolve there, so
the unit's tailnet address was used):

- `curl -sf -o shot.jpg -w '%{http_code} %{size_download}\n' .../shot.jpg` gives
  **`200 2077855`** (a 2304x1296 baseline JPEG), and `200 2080408` at the end;
- `POST /mcp` JSON-RPC `initialize` (`Content-Type: application/json`,
  `Accept: application/json, text/event-stream`) gives **`HTTP/1.1 200 OK`**,
  `content-type: text/event-stream`, an `mcp-session-id`, and
  `serverInfo` `{"name":"tailvision","version":"0.1.0",...}` with
  protocolVersion `2025-03-26`; no key was needed from the tailnet.

The stale pid file check was not repeated in this re-read. If the change is not merged, restore with
`cp /usr/bin/tailvision.pre591 /usr/bin/tailvision` (or `.orig`) and
`/etc/init.d/S96tailvision restart`. Logs: `grep tailvision /var/log/messages`
(no `logread`). `S96tailvision`'s own `stop_usb_dnsmasq` already checks
`comm == dnsmasq`.
*Later install, 2026-12-26.* A later install put the integration-tip build of
`66f4638` on tailvision-01 as `/usr/bin/tailvision` (sha256 starting `b652283c`,
ending `1ef60`). `/usr/bin/tailvision.orig` is still intact. The previous
binary, built at about `80c7f79`, is kept as `/usr/bin/tailvision.pre-tip`.
After the install the unit served `/mcp` and `/shot.jpg`. This note comes from
the install item's report (board-tip-install); it was not re-run for this doc
change.

**Not run on the board:** the hotspot side (hostapd, `hotspot_running`, the
hotspot dnsmasq) and the H2 SIGKILL-reuse race.

**Track B (cvi-still and PDEATHSIG, done, one failure).** tailvision was
`kill -9`'d during a still capture and during a recording (HTTP `/record.mp4`
with the Bearer key, not the MCP `record` tool), three runs each. The
criterion was that cvi-still exits within 5 s.

- Still capture: **3 of 3** runs; cvi-still received SIGTERM via PDEATHSIG and
  tore down in under 4 s.
- Recording: **1 of 3** runs. In the failing runs cvi-still did not exit
  within 5 s and was still alive when checked for up to 80 s. SIGTERM was
  pending, so PDEATHSIG itself fired; the likely cause is the board's cvi-still
  or kernel video driver (stuck in the kernel in the h264 encode,
  unkillable). The board was rebooted over ssh to clear it.
- Hazard: if tailvision is `kill -9`'d or crashes mid-recording, the camera
  can stay blocked until the board reboots; the service loop and
  `S96tailvision restart` do not recover it.
- The `/tmp/tailvision-meta-*` and `/proc/cvitek/vb` checks and the restart
  were part of the procedure; the handoff notes of those first runs give no
  per-run numbers for them. They were measured in the re-run below.
- Re-run on 2026-12-25 (item board-recheck-doc), build of `9b2e5fc` above,
  kernel `5.10.4-tag-20261109`. Per run: `touch /var/run/tailvision.stop`
  (so the S96 loop does not respawn tailvision and its start-up cleanup
  cannot hide leftovers), start the request from the task machine, wait for
  cvi-still in `ps`, `kill -9` the tailvision pid, look each second for 5 s,
  then `ls /tmp/tailvision-meta-*` and `cat /proc/cvitek/vb`; afterwards
  `rm /var/run/tailvision.stop`, `S96tailvision restart`, and `/shot.jpg`
  answered `200` again each time. The recordings were
  `GET /record.mp4?seconds=20` (recorder `cvi-still --codec h264 --output -
  --timeout 20000 ...`).

  | Run | Path | cvi-still at kill | Kill | cvi-still exited | `/tmp/tailvision-meta-*` after 5 s | `/proc/cvitek/vb` after 5 s |
  |---|---|---|---|---|---|---|
  | 1 | still (`/shot.jpg`) | pid 1693 (`--encoding jpg ... --metadata /tmp/tailvision-meta-1514-1.json`) | 16:20:57, as soon as it appeared | yes, gone at the 1 s look | none | `vb_pool has not inited yet` |
  | 2 | record 20 s | pid 2203 (h264) | 16:21:33, as soon as it appeared | yes, gone at the 1 s look | none | `vb_pool has not inited yet` |
  | 3 | record 20 s | pid 2653 (h264) | 16:22:17, 6 s into the recording | yes, gone at the 1 s look | none | `vb_pool has not inited yet` |

  3 of 3 passed, so the 30 s look was not needed and no reboot was done. The
  earlier recording failure (2 of 3 runs wedged) did **not** reproduce in
  these two recording runs; it is intermittent, not fixed (no code change
  addresses it).
- Final board state: rebooted, running `/usr/bin/tailvision` (Track A build),
  `.orig` and `.pre591` kept; nothing to restore.
- Final board state after the 2026-12-25 re-run (16:22 UTC, uptime 1 day
  1:47, no reboot): tailvision running (pid 2730), `/usr/bin/tailvision` the
  `9b2e5fc` build above, `/usr/bin/tailvision.orig` present, no
  `/var/run/tailvision.stop`; `/shot.jpg` `200 2080408` and `/mcp`
  `initialize` `200`.

**Board results on tailvision-01 (summary).** One result per line; the detail
is in the paragraphs above.

- uname -r on tailvision-01: `5.10.4-tag-20261109` (measured 2026-12-25).
- H1/H2 board check, install: the riscv64 build was installed, `/usr/bin/tailvision.orig` was kept, and `S96tailvision` was restarted. Earlier final install (no longer the current build, see the `3af7202` line below, itself superseded by `741b5a5`): integration tip `eb27959`, sha256 `7a2707449f6c7ea4995ea9280f8ee7f5e2613c1f495708c51c1f123f7069e6a7`, rollback copy `/usr/bin/tailvision.pre-final` (the `bf457f3`-era build, sha256 starting `de20cd3f`). Earlier installs: `80c7f79` (Track A), then `bf457f3` (sha256 `267455282a5f…9144c`). `.orig` was not touched: 6482488 bytes, sha256 starting `8086f4f3`.
- Earlier install (superseded by the `741b5a5` line below; supersedes the `eb27959` line above): a later board session installed the riscv64 release build of commit `3af7202`, sha256 starting `88254fd9`. It added the rollback copy `/usr/bin/tailvision.pre-final2` (the previous build, sha256 starting `4825e383`) and kept `/usr/bin/tailvision.orig`; `/usr/bin/tailvision.pre-final` stays as well. The c5 checks were re-run on the board: the binaries were listed, and `/shot.jpg` and `/mcp` answered when the key was sent (requests without the key get HTTP 401, which is expected). Full sha256 values are not in the repository, so only the prefixes are given. The hotspot side and the H2 race were still not run.
- H1/H2 board check, latest install (current build on tailvision-01): a later board session installed the riscv64 release build of the integration tip `741b5a5`, sha256 starting `a6cbbff8` and ending `ba4c6`; the previous build was `3af7202` (sha256 starting `88254fd9`). It added the rollback copy `/usr/bin/tailvision.pre-c5k` and kept `/usr/bin/tailvision.orig`; `uname -r` on the board: `5.10.4-tag-20261109`. After the install the c5 checks passed: both binaries were listed, and `/shot.jpg` and an MCP `initialize` on `/mcp` answered. They were run on the board over ssh with the unit's access key (the `mcp_key` setting in its config under `/var/lib/tailvision/`), because plain curl from farm workers cannot resolve the hostname. The hotspot side and the H2 race were still not run on the board.
- H1/H2 board check, tailnet: on the `eb27959` build, `tailscale status` on the board lists `tailvision-01` as up.
- H1/H2 board check, `/shot.jpg`: on `eb27959`, `curl -sf` succeeded (exit 0).
- H1/H2 board check, `/mcp`: on `eb27959`, `initialize` returned a JSON-RPC result. These HTTP checks were made on the board over ssh against 127.0.0.1 with the Bearer key, not by hostname from another tailnet machine.
- H1/H2 board check, stale pid file: re-run on `eb27959`. The planted stale pid file (`USB_DNSMASQ_PID`) pointed at a harmless `sleep` process, planted with the service stopped, then the service was started; the `sleep` process survived tailvision's start-up stop path. This covers the USB dnsmasq pid file only (first run on `80c7f79`, Track A).
- PDEATHSIG board check, capture `kill -9`: 3 of 3 first runs, cvi-still exited (SIGTERM via PDEATHSIG, under 4 s); re-run 2026-12-25, 1 capture run: cvi-still gone at the 1 s look, `/tmp/tailvision-meta-*`: none, `/proc/cvitek/vb`: `vb_pool has not inited yet`.
- PDEATHSIG board check, record `kill -9`: first runs 2 of 3 failed (cvi-still stuck in the kernel h264 encode, board rebooted); re-run on 2026-12-25 2 of 2 recording runs passed, 3 of 3 runs counting the capture (cvi-still gone at the 1 s look, `/tmp/tailvision-meta-*`: none, `/proc/cvitek/vb`: `vb_pool has not inited yet`). Intermittent, not fixed.
- H1/H2 board check, not run: the hotspot side (hostapd, `hotspot_running`, hotspot dnsmasq) and the H2 pid-reuse (SIGKILL) race.

**Still open:**

- cvi-still and PDEATHSIG on the LicheeRV: fine for still capture, **fails on
  the recording path**. Not fixed. Candidates: a start-up sweep that refuses to
  record while an orphaned cvi-still is alive (does not help if it is
  unkillable), or a kernel/driver fix. Needs its own plan.
- The Pi Zero checks of the pi-image faults 1-3: no Pi Zero on the farm.
- `panic=abort`: waits for the owner's decision (`docs/binary-size-2.md`).
- Hotspot-side board check of H1 (hostapd and hotspot dnsmasq pid files): not
  run.

## 5. Reproducing

All of the ABI work is host-only and needs no device. `$W` is any empty
work directory (not `/tmp`); `<repo>` is a checkout of tailvision at the
commit named at the top. Tool versions are in 4.1.

**0. Tools.** The rust targets are installed with
`rustup target add arm-unknown-linux-musleabihf riscv64gc-unknown-linux-musl`.
clang is taken from the `ziglang` wheel on PyPI (no root needed):

```
W=$TMPDIR/abi; mkdir -p $W/zig $W/probe $W/scratch
pip download ziglang==0.17.1 --no-deps -d $W/zig
python3 -I -c "import zipfile,glob;zipfile.ZipFile(glob.glob('$W/zig/*.whl')[0]).extractall('$W/zig')"
chmod +x $W/zig/ziglang/zig
Z=$W/zig/ziglang/zig
$Z cc --version            # clang version 22.1.8
```

**1. The C probe.** Save as `$W/probe/abi_probe.c`:

```c
/* abi_probe.c: print size, alignment and field offsets of the videodev2.h
 * structs that src/v4l2.rs mirrors, and the VIDIOC_* request numbers.
 * Nothing is executed on the target: every value is a compile-time constant
 * and is read back from the object code (see "Reproducing"). */
#include <stddef.h>
#include <stdalign.h>
#include <sys/time.h>
#include <linux/videodev2.h>

#define U(x) ((unsigned)(x))
#define HDR(T) U(sizeof(T)), U(alignof(T))
#define O(T, f) U(offsetof(T, f))

#define OUT(name, ...) const unsigned name[] = { __VA_ARGS__ }

OUT(FMTDESC, HDR(struct v4l2_fmtdesc), O(struct v4l2_fmtdesc, index), O(struct v4l2_fmtdesc, type),
    O(struct v4l2_fmtdesc, flags), O(struct v4l2_fmtdesc, description), O(struct v4l2_fmtdesc, pixelformat),
    O(struct v4l2_fmtdesc, mbus_code), O(struct v4l2_fmtdesc, reserved));
OUT(FRMSIZEDISCRETE, HDR(struct v4l2_frmsize_discrete), O(struct v4l2_frmsize_discrete, width),
    O(struct v4l2_frmsize_discrete, height));
OUT(FRMSIZESTEPWISE, HDR(struct v4l2_frmsize_stepwise), O(struct v4l2_frmsize_stepwise, min_width),
    O(struct v4l2_frmsize_stepwise, max_width), O(struct v4l2_frmsize_stepwise, step_width),
    O(struct v4l2_frmsize_stepwise, min_height), O(struct v4l2_frmsize_stepwise, max_height),
    O(struct v4l2_frmsize_stepwise, step_height));
OUT(FRMSIZEENUM, HDR(struct v4l2_frmsizeenum), O(struct v4l2_frmsizeenum, index),
    O(struct v4l2_frmsizeenum, pixel_format), O(struct v4l2_frmsizeenum, type),
    O(struct v4l2_frmsizeenum, discrete), O(struct v4l2_frmsizeenum, reserved));
OUT(PIXFORMAT, HDR(struct v4l2_pix_format), O(struct v4l2_pix_format, width), O(struct v4l2_pix_format, height),
    O(struct v4l2_pix_format, pixelformat), O(struct v4l2_pix_format, field),
    O(struct v4l2_pix_format, bytesperline), O(struct v4l2_pix_format, sizeimage),
    O(struct v4l2_pix_format, colorspace), O(struct v4l2_pix_format, priv), O(struct v4l2_pix_format, flags),
    O(struct v4l2_pix_format, ycbcr_enc), O(struct v4l2_pix_format, quantization),
    O(struct v4l2_pix_format, xfer_func));
OUT(FORMAT, HDR(struct v4l2_format), O(struct v4l2_format, type), O(struct v4l2_format, fmt));
OUT(REQBUFS, HDR(struct v4l2_requestbuffers), O(struct v4l2_requestbuffers, count),
    O(struct v4l2_requestbuffers, type), O(struct v4l2_requestbuffers, memory),
    O(struct v4l2_requestbuffers, capabilities), O(struct v4l2_requestbuffers, flags),
    O(struct v4l2_requestbuffers, reserved));
OUT(TIMECODE, HDR(struct v4l2_timecode), O(struct v4l2_timecode, type), O(struct v4l2_timecode, flags),
    O(struct v4l2_timecode, frames), O(struct v4l2_timecode, seconds), O(struct v4l2_timecode, minutes),
    O(struct v4l2_timecode, hours), O(struct v4l2_timecode, userbits));
OUT(BUFFER, HDR(struct v4l2_buffer), O(struct v4l2_buffer, index), O(struct v4l2_buffer, type),
    O(struct v4l2_buffer, bytesused), O(struct v4l2_buffer, flags), O(struct v4l2_buffer, field),
    O(struct v4l2_buffer, timestamp), O(struct v4l2_buffer, timecode), O(struct v4l2_buffer, sequence),
    O(struct v4l2_buffer, memory), O(struct v4l2_buffer, m), O(struct v4l2_buffer, length),
    O(struct v4l2_buffer, reserved2), O(struct v4l2_buffer, request_fd));
OUT(CAPABILITY, HDR(struct v4l2_capability), O(struct v4l2_capability, driver), O(struct v4l2_capability, card),
    O(struct v4l2_capability, bus_info), O(struct v4l2_capability, version), O(struct v4l2_capability, capabilities),
    O(struct v4l2_capability, device_caps), O(struct v4l2_capability, reserved));
OUT(PLANEPIXFORMAT, HDR(struct v4l2_plane_pix_format), O(struct v4l2_plane_pix_format, sizeimage),
    O(struct v4l2_plane_pix_format, bytesperline), O(struct v4l2_plane_pix_format, reserved));
OUT(PIXFORMATMPLANE, HDR(struct v4l2_pix_format_mplane), O(struct v4l2_pix_format_mplane, width),
    O(struct v4l2_pix_format_mplane, height), O(struct v4l2_pix_format_mplane, pixelformat),
    O(struct v4l2_pix_format_mplane, field), O(struct v4l2_pix_format_mplane, colorspace),
    O(struct v4l2_pix_format_mplane, plane_fmt), O(struct v4l2_pix_format_mplane, num_planes),
    O(struct v4l2_pix_format_mplane, flags), O(struct v4l2_pix_format_mplane, ycbcr_enc),
    O(struct v4l2_pix_format_mplane, quantization), O(struct v4l2_pix_format_mplane, xfer_func),
    O(struct v4l2_pix_format_mplane, reserved));
/* v4l2_format is one struct: Rust's MplaneFormat is the same C type seen through pix_mp */
OUT(MPLANEFORMAT, HDR(struct v4l2_format), O(struct v4l2_format, type), O(struct v4l2_format, fmt.pix_mp));
OUT(PLANE, HDR(struct v4l2_plane), O(struct v4l2_plane, bytesused), O(struct v4l2_plane, length),
    O(struct v4l2_plane, m), O(struct v4l2_plane, data_offset), O(struct v4l2_plane, reserved));
OUT(FRACT, HDR(struct v4l2_fract), O(struct v4l2_fract, numerator), O(struct v4l2_fract, denominator));
OUT(STREAMPARMFIELDS, HDR(struct v4l2_captureparm), O(struct v4l2_captureparm, capability),
    O(struct v4l2_captureparm, capturemode), O(struct v4l2_captureparm, timeperframe),
    O(struct v4l2_captureparm, extendedmode), O(struct v4l2_captureparm, readbuffers),
    O(struct v4l2_captureparm, reserved));
OUT(STREAMPARM, HDR(struct v4l2_streamparm), O(struct v4l2_streamparm, type), O(struct v4l2_streamparm, parm));
OUT(CONTROL, HDR(struct v4l2_control), O(struct v4l2_control, id), O(struct v4l2_control, value));
OUT(ENCODERCMD, HDR(struct v4l2_encoder_cmd), O(struct v4l2_encoder_cmd, cmd), O(struct v4l2_encoder_cmd, flags),
    O(struct v4l2_encoder_cmd, raw));
OUT(UNIONS, U(sizeof(((struct v4l2_buffer *)0)->m)), U(sizeof(((struct v4l2_plane *)0)->m)),
    U(sizeof(((struct v4l2_format *)0)->fmt)), U(sizeof(((struct v4l2_streamparm *)0)->parm)));
/* extra: the pieces that decide the Buffer size */
OUT(EXTRA, U(sizeof(struct timeval)), U(sizeof(((struct timeval *)0)->tv_sec)), U(sizeof(long)),
    U(sizeof(void *)), U(sizeof(((struct v4l2_buffer *)0)->m)),
    U(sizeof(((struct v4l2_frmsizeenum *)0)->discrete)), U(sizeof(((struct v4l2_format *)0)->fmt)),
#ifdef V4L2_BUF_FLAG_TIMESTAMP_MASK
    1
#else
    0
#endif
);
OUT(IOCTLS, U(VIDIOC_ENUM_FMT), U(VIDIOC_S_FMT), U(VIDIOC_REQBUFS), U(VIDIOC_QUERYBUF), U(VIDIOC_QBUF),
    U(VIDIOC_DQBUF), U(VIDIOC_STREAMON), U(VIDIOC_STREAMOFF), U(VIDIOC_ENUM_FRAMESIZES),
    U(VIDIOC_QUERYCAP), U(VIDIOC_G_FMT), U(VIDIOC_S_FMT), U(VIDIOC_G_PARM), U(VIDIOC_S_PARM), U(VIDIOC_G_CTRL),
    U(VIDIOC_S_CTRL), U(VIDIOC_ENCODER_CMD), U(VIDIOC_TRY_ENCODER_CMD));
```

**2. Compile the probe for both targets** (this is `clang --target=<triple>`
with zig's bundled musl and uapi headers; nothing is linked or run):

```
for t in arm-linux-musleabihf riscv64-linux-musl; do
  $Z cc --target=$t -c -O0 -o $W/probe/$t.o $W/probe/abi_probe.c
done
```

The ABI probe was re-run on main at b4c4d22 with identical numbers.

**3. The Rust side.** Save as `$W/mk_scratch.py`:

```python
# mk_scratch.py <repo> <out.rs>: copy the repr(C) structs, the ioc helpers and
# the VIDIOC_* constants of src/v4l2.rs into a no_std scratch crate that
# exports their size/align/offsets as `#[no_mangle] static` u32 arrays.
import re, sys
repo, out = sys.argv[1], sys.argv[2]
L = open(repo + '/src/v4l2.rs').read().split('\n')
def line(prefix, start=0):
    return next(i for i in range(start, len(L)) if L[i].startswith(prefix))
def drop(txt, pat):                       # remove `fn`/`impl` items by brace matching
    while (m := re.search(pat, txt)):
        i = txt.index('{', m.start()); d = 0
        for j in range(i, len(txt)):
            d += (txt[j] == '{') - (txt[j] == '}')
            if d == 0: break
        txt = txt[:m.start()] + txt[j+1:]
    return txt
a = line('struct FmtDesc') - 1            # capture structs: FmtDesc .. Buffer
b = line('const _: () = {')
cap = '\n'.join(L[a:b]).replace('libc::c_long', 'core::ffi::c_long')
c = line('const fn ioc(')                 # ioc helpers + VIDIOC_* of the capture path
d = line('const VIDIOC_ENUM_FRAMESIZES') + 1
helpers = '\n'.join(L[c:d])
e = next(i for i, l in enumerate(L) if l.startswith('    pub struct Capability')) - 2
f = next(i for i, l in enumerate(L) if l.startswith('    const _: () = {') and i > e)
enc = '\n'.join(L[e:f])                   # encoder structs: Capability .. EncoderCmd
enc = drop(drop(enc, r'\n\s*fn c_string'), r'\n\s*impl (Capability|Plane) ').replace('pub(super) ', '')
g = next(i for i, l in enumerate(L) if 'const VIDIOC_QUERYCAP' in l)
h = next(i for i, l in enumerate(L) if 'const VIDIOC_TRY_ENCODER_CMD' in l) + 1
encioc = '\n'.join(L[g:h]).replace('pub(super) ', '')
head = '''#![no_std]
#![allow(dead_code, unused)]
use core::mem::{size_of, align_of, offset_of};
const VIDEO_MAX_PLANES: usize = 8;
const fn ior(nr: u32, size: usize) -> u32 { ioc(IOC_READ, nr, size) }
'''
tail = '''
macro_rules! st { ($n:ident, $t:ty, $($f:ident),*) => {
  #[no_mangle] pub static $n: [u32; [$(stringify!($f)),*].len() + 2] = [size_of::<$t>() as u32, align_of::<$t>() as u32, $(offset_of!($t, $f) as u32),*]; } }
st!(FMTDESC, FmtDesc, index, typ, flags, description, pixelformat, mbus_code, reserved);
st!(FRMSIZEDISCRETE, FrmSizeDiscrete, width, height);
st!(FRMSIZESTEPWISE, FrmSizeStepwise, min_width, max_width, step_width, min_height, max_height, step_height);
st!(FRMSIZEENUM, FrmSizeEnum, index, pixel_format, typ, size, reserved);
st!(PIXFORMAT, PixFormat, width, height, pixelformat, field, bytesperline, sizeimage, colorspace, private, flags, ycbcr_enc, quantization, xfer_func);
st!(FORMAT, Format, typ, fmt);
st!(REQBUFS, RequestBuffers, count, typ, memory, capabilities, flags, reserved);
st!(TIMECODE, Timecode, typ, flags, frames, seconds, minutes, hours, userbits);
st!(BUFFER, Buffer, index, typ, bytesused, flags, field, timestamp, timecode, sequence, memory, m, length, reserved2, request_fd);
st!(CAPABILITY, Capability, driver, card, bus_info, version, capabilities, device_caps, reserved);
st!(PLANEPIXFORMAT, PlanePixFormat, sizeimage, bytesperline, reserved);
st!(PIXFORMATMPLANE, PixFormatMplane, width, height, pixelformat, field, colorspace, plane_fmt, num_planes, flags, ycbcr_enc, quantization, xfer_func, reserved);
st!(MPLANEFORMAT, MplaneFormat, typ, fmt);
st!(PLANE, Plane, bytesused, length, m, data_offset, reserved);
st!(FRACT, Fract, numerator, denominator);
st!(STREAMPARMFIELDS, StreamParmFields, capability, mode, timeperframe, extendedmode, buffers, reserved);
st!(STREAMPARM, StreamParm, typ, parm);
st!(CONTROL, Control, id, value);
st!(ENCODERCMD, EncoderCmd, cmd, flags, raw);
#[no_mangle] pub static UNIONS: [u32; 10] = [size_of::<BufferM>() as u32, align_of::<BufferM>() as u32, size_of::<FrmSizeUnion>() as u32, align_of::<FrmSizeUnion>() as u32, size_of::<FormatUnion>() as u32, align_of::<FormatUnion>() as u32, size_of::<PlaneM>() as u32, align_of::<PlaneM>() as u32, size_of::<StreamParmUnion>() as u32, align_of::<StreamParmUnion>() as u32];
#[no_mangle] pub static IOCTLS: [u32; 18] = [VIDIOC_ENUM_FMT, VIDIOC_S_FMT, VIDIOC_REQBUFS, VIDIOC_QUERYBUF, VIDIOC_QBUF, VIDIOC_DQBUF, VIDIOC_STREAMON, VIDIOC_STREAMOFF, VIDIOC_ENUM_FRAMESIZES, VIDIOC_QUERYCAP, VIDIOC_G_FMT, VIDIOC_S_FMT_MPLANE, VIDIOC_G_PARM, VIDIOC_S_PARM, VIDIOC_G_CTRL, VIDIOC_S_CTRL, VIDIOC_ENCODER_CMD, VIDIOC_TRY_ENCODER_CMD];
'''
open(out, 'w').write(head + cap + '\n' + helpers + '\n' + enc + '\n' + encioc + '\n' + tail)
```

```
python3 -I $W/mk_scratch.py <repo> $W/scratch/v4l2_abi.rs
for t in arm-unknown-linux-musleabihf riscv64gc-unknown-linux-musl; do
  rustc --crate-type=lib --edition 2021 --target $t --emit=llvm-ir -C opt-level=0 \
        -o $W/scratch/$t.ll $W/scratch/v4l2_abi.rs
done
```

**4. Read both back and compare.** Save as `$W/abi_dump.py`:

```python
# abi_dump.py <workdir>: read the C probe arrays from the ELF objects and the Rust arrays from the LLVM IR, print both.
import sys,struct,subprocess,re,json
def c_vals(path):
    syms=subprocess.run(['readelf','-sW',path],capture_output=True,text=True).stdout
    out={}
    for l in syms.splitlines():
        p=l.split()
        if len(p)>=8 and p[3]=='OBJECT':
            out[p[7]]=(int(p[1],16),int(p[2]),p[6])
    data=open(path,'rb').read()
    # section headers
    e32=data[4]==1
    if e32:
        shoff,=struct.unpack_from('<I',data,0x20); shentsize,shnum=struct.unpack_from('<HH',data,0x2e)
        secs=[struct.unpack_from('<IIIIIIIIII',data,shoff+i*shentsize) for i in range(shnum)]
        off=lambda s:(s[4],s[3])  # offset, addr
        get=lambda s:(s[4])
    else:
        shoff,=struct.unpack_from('<Q',data,0x28); shentsize,shnum=struct.unpack_from('<HH',data,0x3a)
        secs=[struct.unpack_from('<IIQQQQIIQQ',data,shoff+i*shentsize) for i in range(shnum)]
        get=lambda s:s[4]
    res={}
    for n,(v,sz,sh) in out.items():
        s=secs[int(sh)]
        o=get(s)+v
        res[n]=list(struct.unpack_from('<%dI'%(sz//4),data,o))
    return res
def rust_vals(path):
    res={}
    for l in open(path):
        m=re.match(r'@(\w+) = .*?c"(.*?)", ',l)
        if m and m.group(1).isupper():
            s=m.group(2); b=bytearray(); i=0
            while i<len(s):
                if s[i]=='\\' and s[i+1]=='\\': b.append(92); i+=2
                elif s[i]=='\\': b.append(int(s[i+1:i+3],16)); i+=3
                else: b.append(ord(s[i])); i+=1
            res[m.group(1)]=list(struct.unpack('<%dI'%(len(b)//4),bytes(b)))
    return res
if __name__ == '__main__':
    W = sys.argv[1]            # work dir holding probe/*.o and scratch/*.ll
    for c_t, r_t in (('arm-linux-musleabihf', 'arm-unknown-linux-musleabihf'),
                     ('riscv64-linux-musl', 'riscv64gc-unknown-linux-musl')):
        c = c_vals(f'{W}/probe/{c_t}.o'); r = rust_vals(f'{W}/scratch/{r_t}.ll')
        print('==', r_t)
        for k in sorted(c):
            print(f'{k:17} C={c[k]}\n{"":17} R={r.get(k)}')
```

```
python3 -I $W/abi_dump.py $W
```

It prints, per struct, `C=[size, align, offset of each field...]` and
`R=[...]` in the field order of the tables in 4.2, and the request numbers as
decimal u32 (`IOCTLS`, in the row order of 4.3). Any line where `C` and `R`
differ is a mismatch; at `626defa` those are `BUFFER` and `IOCTLS` on arm,
plus the alignment of `PLANEPIXFORMAT` and `PIXFORMATMPLANE` (benign).

**5. In-tree assertions on both targets** (they are `const _` blocks, so a
check is enough):

```
cargo check --target arm-unknown-linux-musleabihf
cargo check --target riscv64gc-unknown-linux-musl
```

**6. Miri** (section 4, Miri): the three `cargo +nightly miri test` commands
given there, on the scratch crate whose full source (`FakeStream` and
`frame_span`) is inlined there under "Harness source"; the fourth command,
`cargo +nightly miri test -- --ignored`, shows the intentional UAF report.

**7. libcamera / wpa**: the host tests named in that section
(`cargo test die_with_parent_of`, and the `wpa` tests) run on x86_64 Linux
only.

What none of these commands do: touch a board. Run the board checks of
sections 2 and 4.5 on tailvision-01 / tailvision-02.
