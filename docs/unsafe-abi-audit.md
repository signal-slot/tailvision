# Unsafe kernel-interface audit

Commit: `b1dd22d` (main)

Status: sections 1 to 3 are written (intro, board statement, `src/v4l2.rs`
soundness). The sections marked TODO in section 4 are filled in by later items
of plan #550.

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

Three kinds of check are planned: ABI (struct size, alignment, field offsets
and `VIDIOC_*` numbers against `linux/videodev2.h`), soundness (a review of
each block), and Miri on the pure-Rust parts that need no kernel. This file
currently holds the soundness review of `src/v4l2.rs`.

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

Also for the board: on arm32 the code uses the 68-byte `v4l2_buffer` (see F1);
check that `VIDIOC_QBUF` = `0xc044560f` is accepted by the running kernel.

## 3. `src/v4l2.rs`: soundness review

Result: 23 sites reviewed. All of them are sound for a well-behaved driver. No
site has undefined behaviour reachable from safe code with a conforming
driver. Seven faults (F1 to F7) are robustness or hardening faults that matter
once the stream becomes long-lived. Line numbers are those of `b1dd22d`.

**Every fault is in `src/v4l2.rs`, which open plan #495 (video recording)
owns. None was edited here.** Each is a handoff to #495 with a failing-test
sketch (section 3.3).

### 3.1 Per-site table

| # | Line | Site | Verdict |
|---|---|---|---|
| 1 | 205 | `unsafe fn xioctl<T>` | Sound given its contract. The type `T` is not tied to `req`; see F7. |
| 2 | 208 | `libc::ioctl(fd, req as _, arg)` | Sound. `req as _` fits `c_ulong`/`c_int` of both musl targets. EINTR is retried. |
| 3 | 242 | `zeroed()` `FmtDesc` | Sound: integers and a byte array only. |
| 4 | 246 | `xioctl` `ENUM_FMT` | Sound. Loop not bounded; see F6. |
| 5 | 268 | `zeroed()` `FrmSizeEnum` | Sound: the union members are plain `u32`s. |
| 6 | 272 | `xioctl` `ENUM_FRAMESIZES` | Sound. Loop not bounded; see F6. |
| 7 | 278 | read `fs.size.discrete` / `.stepwise` | Sound: both members are all-integer, any bit pattern is valid. The `typ` selector is trusted for meaning only, not for safety. |
| 8 | 293 | `zeroed()` `Format` | Sound. |
| 9 | 302 | `xioctl` `S_FMT` | Sound. Size 204 (32-bit) and 208 (LP64) from the `usize` union member; see F7 for offsets. |
| 10 | 304 | read `f.fmt.pix` | Sound: `PixFormat` is all `u32`. |
| 11 | 317 | `xioctl` `REQBUFS` | Sound. `req.count == 0` is rejected. |
| 12 | 330 | `xioctl` `QUERYBUF` | Sound. Size depends on F1. |
| 13 | 333 | `libc::mmap` | Sound. `len` and `m.offset` come from QUERYBUF. `MAP_FAILED` is checked. Length 0 gives EINVAL, an error, not UB. |
| 14 | 349 | `xioctl` `QBUF` (start) | Sound. A `?` here leaves the stream to `Drop`, which cleans up (point (a)). |
| 15 | 354 | `xioctl` `STREAMON` | Sound. `i32` is the `int` the kernel reads. |
| 16 | 362 | `zeroed()` `Buffer` | Sound: integers, a `[c_long; 2]` and a union of integers. |
| 17 | 390 | `libc::poll` | Sound: one valid `pollfd`. EINTR is retried but restarts the timeout (F5). `revents` is not read (F2). |
| 18 | 408 | `xioctl` `DQBUF` | Sound. |
| 19 | 412 | `slice::from_raw_parts(p, used)` | Sound for a conforming driver: `used <= len`, the mapping outlives the slice, `u8` has alignment 1. The index into `maps` is unchecked (F4). |
| 20 | 415 | `xioctl` `QBUF` (requeue) | Sound. Skipped if `f` panics (F3). |
| 21 | 425 | `xioctl` `STREAMOFF` | Sound. Result ignored on purpose in `Drop`. |
| 22 | 429 | `libc::munmap` | Sound: each pair came from one `mmap`. Never freed twice. |
| 23 | 441 | `xioctl` `REQBUFS` count 0 | Sound. Runs after `munmap`, which the kernel needs (a mapped buffer makes it fail with `EBUSY`). |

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
  (L410), so a driver that reports too many bytes cannot cause an
  out-of-bounds read. `len` is the QUERYBUF length used for the same mmap.
  `bytesused` is read from the kernel's reply to DQBUF, not from the old
  value. What is not bounded is the index (F4).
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
are meant to fail on `b1dd22d`. F2 to F6 need a small split of `next_frame` so
the logic can be tested without a kernel; the split is part of the fix.

**F1: the arm32 `Buffer` is the time32 `v4l2_buffer`, and the comment gives
the wrong reason (L161-163).**
`timestamp: [c_long; 2]` is 8 bytes on arm32, giving `size_of::<Buffer>()` ==
68 and `VIDIOC_QBUF` = `0xc044560f`. The comment says that is "whatever libc's
time_t is". It is not: musl 1.2 on arm32 has a 64-bit `time_t`, so the uapi
header compiled by userspace gives an 80-byte struct and `0xc050560f`. The
code uses the layout of the kernel's old (time32) interface. A 32-bit kernel
accepts it, and a 64-bit kernel only with `CONFIG_COMPAT_32BIT_TIME`. The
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
This sketch is a regression pin and passes today: F1 is a wrong comment
and a latent hazard, not a runtime failure. It only fails if the layout
changes. The comparison with the real musl `struct v4l2_buffer` (80 bytes,
`0xc050560f`) belongs to the ABI comparison in section 4.
Board check: see section 2, last paragraph.

**F2: `poll` result is not checked for `POLLERR`, `POLLHUP`, `POLLNVAL`
(L390-393).**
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

**F3: no requeue guard in `next_frame` (L408-416).**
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

**F4: unchecked `self.maps[buf.index as usize]` (L409).**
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
Plain-Rust and Miri-clean once the function exists.

**F5: `poll` restarts the full timeout after EINTR (L388-404).**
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

**F6: the enumeration loops are not bounded (L240, L266).**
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

**F7: size-only assertions; `xioctl` does not tie `T` to `req` (L173-180,
L205).**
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
pin*, not a bug trigger. It earns its place because no such pin exists. If
#495 reorders a field it fails at once. Run it on both targets.

## 4. Later sections

### ABI comparison (both targets)

TODO: size, alignment, field offsets and `VIDIOC_*` numbers against the
kernel uapi headers for `arm-unknown-linux-musleabihf` and
`riscv64gc-unknown-linux-musl`, from a C probe compiled with
`clang --target=<triple>`.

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
is unaffected. The text of section 3 was left as written; write-doc should
reconcile F4 and the line numbers.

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
| `src/netmgr/wpa.rs:104` `kill(pid, 0)` in `Real::alive` | existence probe | No memory involved. `pid_of` rejects `pid <= 0`; the `stop_procs` pids come from `/proc` and are > 0, so `kill(0/-1/-n, ..)` (process group or everyone) is not reachable. `== 0` is false for ESRCH and also for EPERM (reported as "not alive"; we run as root, so EPERM is not expected). | Weak (H1) |
| `src/netmgr/wpa.rs:109` `kill(pid, sig)` in `Real::signal` | SIGTERM, then SIGKILL | Same pid range argument. Return value (ESRCH, EPERM) is discarded; harmless for SIGTERM, but see H1/H2. | Yes (H1, H2) |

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

### Reproducing

TODO: the commands that reproduce every result in this file.
