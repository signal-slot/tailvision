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

Result: 5 `unsafe` blocks reviewed in non-test code (3 in `src/libcamera.rs`,
2 in `src/netmgr/wpa.rs`). The scope table in section 1 says 3 for `wpa.rs`;
`grep -n unsafe src/netmgr/wpa.rs` finds only 2 (lines 104 and 109), so the
third is not there at this commit. Nothing in these blocks is undefined
behaviour: no pointer is dereferenced, and the only arguments are integers.
The faults are about **which process receives the signal**. Nothing here ran
on a board.

- `src/libcamera.rs` had one fault (L1). It is fixed in the tree (commit
  `1d5bcdb`), with a test.
- `src/netmgr/wpa.rs` has two faults (H1, H2). The file belongs to open plan
  #536 (with `src/supervisor.rs`), so they were **not edited**: they are
  handoffs to #536 with a failing-test sketch each.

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

##### H2: SIGKILL goes to a pid that was last checked up to 2 s earlier. Handoff to #536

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

(The sketch is not compiled; `on_sleep` does not exist yet. It is a
description of the interleaving. If #536 prefers, test the identity helper
directly: `assert!(!is_program(&f, pid, "wpa_supplicant"))` for a stranger.)

*Not a fault, checked.* `pid_of` rejects `pid <= 0`, so a pid file holding `0`
or `-1` cannot reach `kill(0, ..)` (own process group) or `kill(-1, ..)` (all
processes); `stop_pidfile_removes_a_stale_file_without_signalling` covers a
dead number. A pid file with trailing text or a number above `i32::MAX`
fails to parse and is treated as stale. `kill`'s return value is ignored in
`signal`; the next `alive`/`pid_of` poll observes the outcome, which is fine.

#### What stays open

- `cvi-still` and PDEATHSIG on the LicheeRV: **unverified**, needs a board
  check on tailvision-01 or tailvision-02 (see site 2).
- Whether the board kernel is 5.3 or newer (pidfd for H1/H2): **not
  checked**, no device was used.
- H1 and H2 are not fixed; they wait for the owner of `wpa.rs` (#536).

### Reproducing

TODO: the commands that reproduce every result in this file.
