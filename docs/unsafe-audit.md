# Unsafe audit

Date: 2026-12-15
Commit: `b1dd22d` (main, "case: cite the 38 mm Zero cable (PCN 48) and tag every LicheeRV constant; run under manifold3d 3.x and 4.x")
rustc: 1.100.1 (20ddd0171 2026-11-25) (stable, gate and layout builds)
rustc nightly: 1.102.0-nightly (995a63205 2026-12-14), miri 0.1.0 (995a63205e 2026-12-14) (Miri and ASan)

**NOTHING ran on a board.** Every result here comes from reading the code,
from compiler-computed layouts on the host, from Miri (an interpreter), or
from an AddressSanitizer build of the host (x86_64) test suite. No camera,
no V4L2 driver, no hostapd and no wpa_supplicant was used. No device of
the farm was used. Neither target kernel's configuration was looked at
(see finding V1).

Plan #521, item `unsafe-audit`. This file changes nothing under `src/`.
It reports faults and hands each one to the plan that owns the file. Each
handoff comes with a test sketch. The sketches live only in this document.

## 1. Inventory

Command:

```
grep -rn '\bunsafe\b' src
```

At `b1dd22d` it finds **29 matches**: 23 in `src/v4l2.rs`, 3 in
`src/libcamera.rs` and 3 in `src/netmgr/wpa.rs`. No other file under
`src/` uses `unsafe`. By kind:

| Kind | Count | Where |
| --- | --- | --- |
| `unsafe fn` | 1 | `src/v4l2.rs:205` (`xioctl`) |
| `unsafe` block | 28 | 22 in v4l2.rs, 3 in libcamera.rs, 3 in netmgr/wpa.rs |
| `unsafe impl` | 0 | none: no `Send`/`Sync` impls. `Stream` holds raw pointers, so it is automatically `!Send` and `!Sync` |
| `unsafe` trait / `extern` block | 0 | none |

The `unsafe` block at `src/libcamera.rs:150` wraps the `pre_exec`
closure. The libc calls in the closure body (`prctl`, `getppid`, `raise`)
are covered by that one block and do not produce grep matches of their own.

### 1.1 src/v4l2.rs

| # | file:line | What it does | Invariant it relies on | Holds? |
| --- | --- | --- | --- | --- |
| 1 | src/v4l2.rs:205 | `unsafe fn xioctl<T>(fd, req, arg: *mut T)` | The caller passes an `arg` that points to a live, writable `T`, and `size_of::<T>()` equals the size encoded in `req` (bits 16..29). Callers must uphold this. The function has no `# Safety` doc section (it is private, so `clippy::missing_safety_doc` does not fire). | yes at every call site (rows 4, 6, 9, 11, 12, 14, 15, 18, 20, 22, 23) |
| 2 | src/v4l2.rs:208 | `libc::ioctl(fd, req as _, arg)` inside `xioctl` | musl declares `ioctl(int, int, ...)`. `req as _` reinterprets the u32 as a c_int, and the kernel reads `cmd` as `unsigned int` again, so the bits survive. This holds on 64-bit too, where musl sign-extends the int into the syscall register: `SYSCALL_DEFINE3(ioctl, unsigned int fd, unsigned int cmd, ...)` truncates it again. Retries on EINTR. | yes |
| 3 | src/v4l2.rs:242 | `zeroed::<FmtDesc>()` | Every field is an integer or an integer array, so all-zero is a valid value | yes |
| 4 | src/v4l2.rs:246 | `VIDIOC_ENUM_FMT` with `&mut FmtDesc` | `size_of::<FmtDesc>() == 64` == the size in 0xc0405602 (§2) | yes, both targets |
| 5 | src/v4l2.rs:268 | `zeroed::<FrmSizeEnum>()` | integers plus a union of integer structs: all-zero is valid | yes |
| 6 | src/v4l2.rs:272 | `VIDIOC_ENUM_FRAMESIZES` with `&mut FrmSizeEnum` | size 44 == the size in 0xc02c564a | yes, both targets |
| 7 | src/v4l2.rs:278 | reads union `fs.size.discrete` / `.stepwise` | Every bit pattern is a valid u32, so reading either member is defined. Only the *meaning* depends on `typ`. `typ == DISCRETE` selects discrete, and anything else is read as stepwise (CONTINUOUS uses the stepwise layout in the UAPI too) | yes |
| 8 | src/v4l2.rs:293 | `zeroed::<Format>()` | integers plus a union of `PixFormat`, `[u8; 200]` and `usize`: all-zero is valid | yes |
| 9 | src/v4l2.rs:302 | `VIDIOC_S_FMT` with `&mut Format` | size 204 (arm) / 208 (riscv64) == the size in 0xc0cc5605 / 0xc0d05605. `fmt` sits at offset 4 / 8 because the union holds a `usize`, as the kernel's `v4l2_window` holds pointers | yes, both targets |
| 10 | src/v4l2.rs:304 | reads union `f.fmt.pix` | All bit patterns of `PixFormat` (12 × u32) are valid. For `BUF_TYPE_VIDEO_CAPTURE` the driver fills `pix` | yes |
| 11 | src/v4l2.rs:317 | `VIDIOC_REQBUFS` with `&mut RequestBuffers` | size 20 == the size in 0xc0145608 | yes |
| 12 | src/v4l2.rs:330 | `VIDIOC_QUERYBUF` with `&mut Buffer` | size 68 (arm) / 88 (riscv64) == the size in 0xc0445609 / 0xc0585609. On arm this is the **time32** ABI (finding V1) | layout yes. Kernel acceptance on arm is unproven (V1) |
| 13 | src/v4l2.rs:333 | `mmap(NULL, buf.length, RW, MAP_SHARED, fd, buf.m.offset)` | The length is `buf.length` from QUERYBUF, and exactly that length is stored with the pointer in `maps` (line 346). The offset is the `u32` cookie in `m.offset`, which sits at offset 0 of the union on both targets (little-endian). It is widened to `off_t`, which is 8 bytes on both targets (§2.3). `MAP_FAILED` is checked. `PROT_WRITE` is not needed, because the code only reads (V5) | yes |
| 14 | src/v4l2.rs:349 | `VIDIOC_QBUF` of a fresh `new_buffer(index)` | same as row 12 | as row 12 |
| 15 | src/v4l2.rs:354 | `VIDIOC_STREAMON` with `&mut i32` | `_IOW('V', 18, int)`, size 4 == `size_of::<i32>()` | yes |
| 16 | src/v4l2.rs:362 | `zeroed::<Buffer>()` in `new_buffer` | integers, `[c_long; 2]`, `Timecode` (integers) and the union `BufferM` of integers: all-zero is valid | yes |
| 17 | src/v4l2.rs:390 | `poll(&mut pfd, 1, ms)` | `pfd` is one valid `pollfd` on the stack, and nfds = 1 | yes |
| 18 | src/v4l2.rs:408 | `VIDIOC_DQBUF` with `&mut Buffer` | as row 12 | as row 12 |
| 19 | src/v4l2.rs:412 | `slice::from_raw_parts(p, used)` | `(p, len)` comes from `self.maps[buf.index as usize]` (line 409). Vec indexing is bounds-checked, so an index the kernel returns out of range **panics** and causes no UB (V2). `used = min(bytesused, len)`, so the slice never runs past the mapping. The mapping lives until `Drop` (row 21), and `Drop` cannot run while `&mut self` is borrowed. The slice cannot escape `f`: `f: impl FnOnce(&[u8]) -> R` is higher-ranked, so `R` cannot name the slice's lifetime. A scratch check, `next_frame(\|d\| d)`, fails to compile with "lifetime may not live long enough". While `f` runs, the buffer is dequeued, so the driver does not write it. Alignment is 1 (u8) | yes |
| 20 | src/v4l2.rs:415 | `VIDIOC_QBUF` with the dequeued `buf` | as row 12. `buf` is the kernel-filled DQBUF result, so `index` is the driver's | as row 12 |
| 21 | src/v4l2.rs:425 | `VIDIOC_STREAMOFF` in `Drop` | `_IOW('V', 19, int)`, size 4. The result is ignored | yes |
| 22 | src/v4l2.rs:429 | `munmap(p, len)` for each entry of `maps` | Each `(p, len)` was pushed right after a successful `mmap` of exactly `len` (line 346). Each is unmapped once: `Drop` runs once, and `maps` is never cloned. Partial setup is safe: when QUERYBUF, mmap or QBUF fails half-way in `start_stream`, the early `?` drops `stream`, and only the mappings made so far are unmapped. Unmapping comes before `REQBUFS(0)`, which the kernel needs (REQBUFS 0 fails with EBUSY while buffers are mapped). | yes |
| 23 | src/v4l2.rs:441 | `VIDIOC_REQBUFS(count = 0)` in `Drop` | as row 11 | yes |

Lifetimes: `Stream<'a>` borrows `&'a Device`, so the fd outlives every
mapping and every ioctl `Drop` makes. `Device` owns the `File`, and the fd
is closed only after every `Stream` is gone.

### 1.2 src/libcamera.rs

| # | file:line | What it does | Invariant it relies on | Holds? |
| --- | --- | --- | --- | --- |
| 24 | src/libcamera.rs:147 | `libc::getpid()` in the parent, before fork | No memory safety at stake (getpid cannot fail). It records the tgid of the tailvision process for the race check in row 25 | yes |
| 25 | src/libcamera.rs:150 | `Command::pre_exec(closure)`: in the forked child, `prctl(PR_SET_PDEATHSIG, SIGTERM)`, then `if getppid() != parent { raise(SIGTERM) }` | (a) Async-signal-safety: between fork and exec only async-signal-safe calls are allowed. `prctl`, `getppid` and `raise` are, and `io::Error::last_os_error()` only reads errno and allocates nothing. The closure captures one `pid_t` (Copy). **Holds.** (b) The PDEATHSIG race: if tailvision dies between fork and prctl, nobody sends the signal, so the code re-checks `getppid()`. The check itself is right: `getppid` returns the parent's tgid and `parent` is a tgid. But the fallback `raise(SIGTERM)` **does not kill the child once tailvision has installed its tokio SIGTERM handler** (`src/main.rs:1030`): std's `do_exec` resets only SIGPIPE and keeps the parent's signal mask, and caught handlers survive fork until exec. The handler runs, returns, and the child goes on to exec, unsupervised. Finding L1. (c) PDEATHSIG follows the *thread* that forked. The doc comment states this, and `run_locked` blocks that thread until the child exits | (a) yes, (b) **no** (L1), (c) yes |
| 26 | src/libcamera.rs:176 | `kill(child.id(), SIGTERM)` in `stop_child` | The pid belongs to our own child, and `Child` has not been reaped yet (`try_wait` has not returned `Some`), so the pid cannot be reused. After `try_wait` returns `Some`, the function returns before any further signal. `child.kill()` afterwards is std's, which knows a reaped child. `pid_t::try_from(u32)` skips the signal for a pid that does not fit (impossible on Linux) | yes |

### 1.3 src/netmgr/wpa.rs

| # | file:line | What it does | Invariant it relies on | Holds? |
| --- | --- | --- | --- | --- |
| 27 | src/netmgr/wpa.rs:68 | `kill(pid, 0)` probe in `pid_of` | `pid > 0` is checked first (`&&` short-circuits), so `0` (own process group), `-1` (every process) and negative values (process groups) never reach kill. `parse::<i32>` rejects overflow and junk. The existing test (`src/netmgr/wpa.rs:1000-1004`) covers `0`, `-1`, empty, junk and a dead pid. Memory safety: none at stake. **Semantic invariant:** "a live pid named in our pid file is our daemon". Nothing checks this (W1) | memory yes. Identity **no** (W1) |
| 28 | src/netmgr/wpa.rs:75 | `kill(pid, SIGTERM)` in `stop_pidfile` | as row 27, plus: the pid still belongs to the daemon when the signal is sent. There is a check-then-act window (TOCTOU) after `pid_of` | **no** (W1) |
| 29 | src/netmgr/wpa.rs:82 | `kill(pid, SIGKILL)` after a grace of up to 2 s | `pid` is the value read at the *first* `pid_of`. The `pid_of(pidfile)` check before it re-reads the file, which can name a different pid, and then signals the old one | **no** (W1) |

## 2. Struct layout on both targets

### 2.1 Method

1. **Rust side, both targets, compiler-computed.** A scratch crate in
   `$TMPDIR/layout` (not in the repo, not in /tmp) uses `include!` to pull in
   a verbatim copy of `src/v4l2.rs` lines 46..=202 at `b1dd22d` (the
   constants, every `#[repr(C)]` struct and union, and the `ioc`/`iowr`
   helpers and `VIDIOC_*` constants). It puts `size_of`, `align_of` and
   `offset_of!` for every field into a `#[no_mangle] #[used] static LAYOUT: [u32; 72]`.
   It also holds the kernel-side `v4l2_buffer`, transcribed from the
   UAPI, in two variants: `__kernel_v4l2_timeval` (two `long long`, the
   native time64 layout) and `old_timeval32` (two `s32`,
   `v4l2_buffer_time32` from `include/media/v4l2-ioctl.h`). Built with:

   ```
   cargo rustc --release --target arm-unknown-linux-musleabihf -- --emit=obj
   cargo rustc --release --target riscv64gc-unknown-linux-musl -- --emit=obj
   cargo rustc --release --target x86_64-unknown-linux-gnu    -- --emit=obj
   readelf -sW <obj>   # find LAYOUT's section
   readelf -x <section> <obj>   # dump, decoded as little-endian u32
   ```

   The crate also carries `const` assertions, so the cross build itself
   fails if they break. On 64-bit it checks `Buffer` == kernel `v4l2_buffer`
   in size, `m` offset and `request_fd` offset, and `Format` == 208 with
   `fmt` at 8. On 32-bit it checks `Buffer` == `v4l2_buffer_time32` on the
   same fields, `Buffer` != the native time64 `v4l2_buffer`, and `Format`
   == 204 with `fmt` at 4. All three targets built.
   libc is pinned to 0.2.190, the version in tailvision's Cargo.lock.
2. **Kernel side, LP64, C compiler.** `gcc 13.3.0` (x86_64) compiled a
   program that includes the host's `<linux/videodev2.h>` (linux-libc-dev
   6.8.0-147.147) and printed `sizeof`, `_Alignof`, `offsetof` and the
   `VIDIOC_*` values. riscv64 Linux is LP64 with the same alignment rules
   as x86_64 for these types (no `long double`, no 16-byte types), and both
   use the asm-generic `_IOC` encoding (dir bits 30..31, size bits 16..29).
   So these figures stand for the riscv64 kernel ABI.
3. **Kernel side, 32-bit arm.** No arm cross C toolchain or arm sysroot is
   on this machine (`gcc -m32` has no libc headers either). So the arm
   kernel layout comes from the transcribed kernel structs in the scratch
   crate (method 1, built for the arm target, so the AAPCS alignment of
   `long long` = 8 applies). For every struct but `v4l2_buffer`, the
   UAPI has only fixed-width fields plus pointers or `unsigned long` in
   unions. So these sizes follow from `sizeof(long) == sizeof(void*) == 4`,
   and they match the request numbers the repo's own test already pins for
   32-bit (`0xc0cc5605`, `0xc0445611`).

### 2.2 Results

Sizes and alignments (bytes). "kernel" is the UAPI layout the ioctl
number has to match.

| Struct | arm32 Rust size/align | arm32 kernel | riscv64 Rust size/align | riscv64 kernel (gcc, LP64) |
| --- | --- | --- | --- | --- |
| `FmtDesc` / `v4l2_fmtdesc` | 64 / 4 | 64 | 64 / 4 | 64 / 4 |
| `FrmSizeEnum` / `v4l2_frmsizeenum` | 44 / 4 | 44 | 44 / 4 | 44 / 4 |
| `FrmSizeUnion` | 24 / 4 | 24 | 24 / 4 | 24 |
| `PixFormat` / `v4l2_pix_format` | 48 / 4 | 48 | 48 / 4 | 48 / 4 |
| `FormatUnion` | 200 / 4 | 200 | 200 / 8 | 200 / 8 |
| `Format` / `v4l2_format` | 204 / 4 | 204 | 208 / 8 | 208 / 8 |
| `RequestBuffers` / `v4l2_requestbuffers` | 20 / 4 | 20 | 20 / 4 | 20 / 4 |
| `Timecode` / `v4l2_timecode` | 16 / 4 | 16 | 16 / 4 | 16 / 4 |
| `BufferM` (union `m`) | 4 / 4 | 4 | 8 / 8 | 8 |
| `Buffer` / `v4l2_buffer` | **68 / 4** | time32: 68 / 4. **native time64: 80 / 8** | 88 / 8 | 88 / 8 |

Field offsets (identical on both targets unless two values are shown,
arm32 / riscv64):

| Field | Rust | kernel |
| --- | --- | --- |
| `FmtDesc.flags` | 8 | 8 |
| `FmtDesc.description` | 12 | 12 |
| `FmtDesc.pixelformat` | 44 | 44 |
| `FmtDesc.mbus_code` | 48 | 48 |
| `FmtDesc.reserved` | 52 | 52 |
| `FrmSizeEnum.pixel_format` | 4 | 4 |
| `FrmSizeEnum.typ` | 8 | 8 |
| `FrmSizeEnum.size` (union; `discrete`/`stepwise` at +0, repr(C)) | 12 | 12 |
| `FrmSizeEnum.reserved` | 36 | 36 |
| `PixFormat.flags` | 32 | 32 |
| `PixFormat.xfer_func` | 44 | 44 |
| `Format.fmt` (union; `pix`, `raw_data`, `_align` at +0) | 4 / 8 | 4 / 8 |
| `RequestBuffers.capabilities` | 12 | 12 |
| `RequestBuffers.flags` | 16 | 16 |
| `RequestBuffers.reserved` | 17 | 17 |
| `Timecode.frames` | 8 | 8 |
| `Timecode.userbits` | 12 | 12 |
| `Buffer.field` | 16 | 16 |
| `Buffer.timestamp` | 20 / 24 | time32 20, native time64 **24** / 24 |
| `Buffer.timecode` | 28 / 40 | time32 28, time64 **40** / 40 |
| `Buffer.sequence` | 44 / 56 | 44 / 56 |
| `Buffer.memory` | 48 / 60 | 48 / 60 |
| `Buffer.m` (union; `offset`, `userptr`, `fd` at +0) | 52 / 64 | time32 52, time64 **64** / 64 |
| `Buffer.length` | 56 / 72 | 56 / 72 |
| `Buffer.reserved2` | 60 / 76 | 60 / 76 |
| `Buffer.request_fd` | 64 / 80 | time32 64, time64 **76** / 80 |

Request numbers (as computed by `iowr`/`iow` in the copied code, decoded
from the object files; the riscv64 kernel column is from gcc and
`<linux/videodev2.h>`):

| Request | arm32 (Rust) | riscv64 (Rust) | riscv64 kernel (gcc) |
| --- | --- | --- | --- |
| `VIDIOC_ENUM_FMT` | 0xc0405602 | 0xc0405602 | 0xc0405602 |
| `VIDIOC_S_FMT` | 0xc0cc5605 | 0xc0d05605 | 0xc0d05605 |
| `VIDIOC_REQBUFS` | 0xc0145608 | 0xc0145608 | 0xc0145608 |
| `VIDIOC_QUERYBUF` | 0xc0445609 | 0xc0585609 | 0xc0585609 |
| `VIDIOC_QBUF` | 0xc044560f | 0xc058560f | 0xc058560f |
| `VIDIOC_DQBUF` | 0xc0445611 | 0xc0585611 | 0xc0585611 |
| `VIDIOC_STREAMON` | 0x40045612 | 0x40045612 | 0x40045612 |
| `VIDIOC_STREAMOFF` | 0x40045613 | 0x40045613 | 0x40045613 |
| `VIDIOC_ENUM_FRAMESIZES` | 0xc02c564a | 0xc02c564a | 0xc02c564a |
| `iowr(15, sizeof native time64 v4l2_buffer)` | **0xc050560f** (80 bytes) | 0xc058560f | — |

Verdict: **riscv64 matches the kernel exactly**, field by field and in
every request number. **arm32 matches the kernel's `v4l2_buffer_time32`
compat ABI, not the native time64 `v4l2_buffer`.** A C program built
against musl ≥ 1.2 (64-bit `time_t`) gets an 80-byte `v4l2_buffer` whose
`timestamp` sits at 24, so its `VIDIOC_QBUF`/`DQBUF`/`QUERYBUF` are
0xc050560f/0xc0505611/0xc0505609. tailvision sends 0xc044560f, 0xc0445611
and 0xc0445609. The kernel decodes those through
`VIDIOC_*_TIME32` → native translation in `v4l2-ioctl.c`, which is compiled
only with `CONFIG_COMPAT_32BIT_TIME=y`. That is finding V1. The choice is
consistent: the struct comment (`src/v4l2.rs:161`) says "two `long`s ...
whatever libc's time_t is", and the timestamp is never read.

### 2.3 libc types on the two targets (libc 0.2.190)

| Type | arm-unknown-linux-musleabihf | riscv64gc-unknown-linux-musl |
| --- | --- | --- |
| `c_long` | 4 | 8 |
| `libc::time_t` | **4** | 8 |
| `libc::timeval` | 8 | 16 |
| `off_t` | 8 | 8 |
| `pid_t` | 4 | 4 |
| `usize` | 4 | 8 |

The libc crate 0.2.190 still models 32-bit musl `time_t` as 32 bits.
tailvision's `[c_long; 2]` therefore equals `libc::timeval` on arm today.
It would not equal a time64 `timeval` if the libc crate switched.
`off_t` is 8 on both, so the `u32 as off_t` mmap offset (row 13) is
zero-extended.

## 3. Dynamic checks

Toolchain install (into the machine's dependency cache):

```
export RUSTUP_HOME=$CONNECTED_DEPS_DIR/rustup CARGO_HOME=$CONNECTED_DEPS_DIR/cargo
rustup toolchain install nightly --profile minimal
rustup component add --toolchain nightly miri rust-src
cargo +nightly miri setup          # sysroot in ~/.cache/miri
```

All build directories were under `$TMPDIR` (`$TMPDIR/miri-target`,
`$TMPDIR/asan-target`, `$TMPDIR/layout`).

### 3.1 Miri

Every test was run on its own, because a Miri "unsupported operation"
aborts the whole test binary:

```
CARGO_TARGET_DIR=$TMPDIR/miri-target MIRIFLAGS="<flags>" \
  cargo +nightly miri test --bin tailvision <full::test::name> -- --exact
```

The test set is the union of `v4l2::`, `libcamera::` and `netmgr::wpa::`
(45 tests). Two passes ran: default isolation (`MIRIFLAGS=""`) and
`MIRIFLAGS=-Zmiri-disable-isolation`. **No test reported Undefined
Behavior.** Totals: isolated 21 pass / 24 unsupported, isolation disabled
23 pass / 22 unsupported, 0 fail in either pass.

| Test | isolated | `-Zmiri-disable-isolation` |
| --- | --- | --- |
| v4l2::tests::fourcc_codes_and_display | pass | pass |
| v4l2::tests::fourcc_roundtrip | pass | pass |
| v4l2::tests::ioctl_numbers_match_the_kernel_headers | pass | pass |
| v4l2::tests::struct_sizes_and_ioctl_numbers_follow_the_formula | pass | pass |
| v4l2::tests::new_buffer_is_zeroed_capture_mmap (exercises unsafe row 16, `zeroed::<Buffer>`) | pass | pass |
| v4l2::tests::open_missing_device_is_a_clear_error | unsupported: `open` not available when isolation is enabled | pass |
| v4l2::tests::ioctl_on_a_non_v4l2_fd_fails_without_panicking (rows 1–4) | unsupported: `open` | unsupported: `ioctl: unsupported operation 0xc0405602 on file` at src/v4l2.rs:208. Miri does not model V4L2 ioctls |
| libcamera::tests::parses_metadata_and_builds_args | pass | pass |
| libcamera::tests::reads_sof_size | pass | pass |
| libcamera::tests::stale_metadata_files_of_other_runs_are_swept | unsupported: `statx` | pass |
| libcamera::tests::a_killed_run_frees_the_camera_for_the_next_one | unsupported: `statx` | unsupported: `socketpair: type 0x5` (SOCK_SEQPACKET, which std's `Command::spawn` uses for the pidfd) |
| libcamera::tests::camera_runs_are_serialized | unsupported: `statx` | unsupported: socketpair SOCK_SEQPACKET |
| libcamera::tests::capture_success_reads_and_removes_the_metadata | unsupported: `statx` | unsupported: socketpair SOCK_SEQPACKET |
| libcamera::tests::capture_without_jpeg_leaves_no_metadata_file | unsupported: `statx` | unsupported: socketpair SOCK_SEQPACKET |
| libcamera::tests::describe_never_waits_for_a_capture | unsupported: `statx` | unsupported: socketpair SOCK_SEQPACKET |
| libcamera::tests::describe_reports_a_missing_program | unsupported: `open` | unsupported: socketpair SOCK_SEQPACKET |
| libcamera::tests::describe_twice_within_the_ttl_runs_the_program_once | unsupported: `statx` | unsupported: socketpair SOCK_SEQPACKET |
| libcamera::tests::failing_capture_leaves_no_metadata_file | unsupported: `statx` | unsupported: socketpair SOCK_SEQPACKET |
| libcamera::tests::fake_empty_output_exits_zero_with_nothing | unsupported: `statx` | unsupported: socketpair SOCK_SEQPACKET |
| libcamera::tests::fake_failure_keeps_stderr_and_status | unsupported: `statx` | unsupported: socketpair SOCK_SEQPACKET |
| libcamera::tests::fake_success_returns_jpeg_and_metadata | unsupported: `statx` | unsupported: socketpair SOCK_SEQPACKET |
| libcamera::tests::hang_ignoring_sigterm_with_empty_trap_is_killed | unsupported: `statx` | unsupported: socketpair SOCK_SEQPACKET |
| libcamera::tests::hang_that_exits_on_sigterm_is_stopped_without_sigkill | unsupported: `statx` | unsupported: socketpair SOCK_SEQPACKET |
| libcamera::tests::hang_that_ignores_sigterm_gets_sigkill_after_the_grace | unsupported: `statx` | unsupported: socketpair SOCK_SEQPACKET |
| libcamera::tests::hung_capture_leaves_no_metadata_file | unsupported: `statx` | unsupported: socketpair SOCK_SEQPACKET |
| libcamera::tests::hung_chatty_run_returns_promptly_and_leaves_nothing | unsupported: `statx` | unsupported: socketpair SOCK_SEQPACKET |
| libcamera::tests::lots_of_stderr_and_stdout_do_not_deadlock | unsupported: `statx` | unsupported: socketpair SOCK_SEQPACKET |
| libcamera::tests::missing_program_is_an_error_not_a_hang | unsupported: `open` | unsupported: socketpair SOCK_SEQPACKET |
| libcamera::tests::still_program_gets_sigterm_when_its_parent_dies | unsupported: `statx` | unsupported: socketpair SOCK_SEQPACKET |
| netmgr::wpa::tests::cli_escapes | pass | pass |
| netmgr::wpa::tests::config_gets_a_control_socket | pass | pass |
| netmgr::wpa::tests::config_round_trip | pass | pass |
| netmgr::wpa::tests::default_routes | pass | pass |
| netmgr::wpa::tests::hostapd_conf_details | pass | pass |
| netmgr::wpa::tests::hotspot_configs | pass | pass |
| netmgr::wpa::tests::hotspot_dnsmasq_details | pass | pass |
| netmgr::wpa::tests::link_local | pass | pass |
| netmgr::wpa::tests::link_local_is_kept_across_a_restart | pass | pass |
| netmgr::wpa::tests::missing_control_socket_is_an_error | pass | pass |
| netmgr::wpa::tests::pid_file_paths_are_per_role | pass | pass |
| netmgr::wpa::tests::scan_results | pass | pass |
| netmgr::wpa::tests::scan_results_edge_cases | pass | pass |
| netmgr::wpa::tests::wpa_state_mapping | pass | pass |
| netmgr::wpa::tests::running_hotspot_is_found_from_its_pid_file (row 27) | unsupported: `mkdir` | unsupported: can't call foreign function `kill` (src/netmgr/wpa.rs:68) |
| netmgr::wpa::tests::stop_pidfile_removes_a_stale_file_without_signalling (rows 27–29) | unsupported: `mkdir` | unsupported: can't call foreign function `kill` (src/netmgr/wpa.rs:68) |

What Miri therefore did **not** check: every unsafe block that touches the
kernel. That covers rows 2, 4, 6, 9, 11–15, 17–23 (ioctl, mmap, poll,
munmap), rows 24–26 (getpid, fork/pre_exec, kill) and rows 27–29 (kill).
It did check rows 3, 5, 8 and 16 (`zeroed`) through `new_buffer`. It did
not check rows 7 and 10 (union reads), because no test reaches them
without a successful ioctl. Those blocks are covered by the reading in §1
and the layouts in §2, not by Miri.

### 3.2 AddressSanitizer (x86_64)

Ran. Command (filtered to the three modules):

```
CARGO_TARGET_DIR=$TMPDIR/asan-target RUSTFLAGS=-Zsanitizer=address \
  RUSTDOCFLAGS=-Zsanitizer=address \
  cargo +nightly test -Zbuild-std --target x86_64-unknown-linux-gnu \
  --bin tailvision -- v4l2:: libcamera:: netmgr::wpa::
```

Result: **45 passed, 0 failed, exit 0, no ASan or LeakSanitizer report.**
The binary is instrumented: `nm` shows 24 `__asan_report*` symbols. Unlike
Miri, this run makes the real `open`/`ioctl` on `/dev/null`, the real fork
with the `pre_exec` closure (row 25), `kill` (rows 26–29) and the PDEATHSIG
test (`still_program_gets_sigterm_when_its_parent_dies`). No test opens a
real V4L2 device, so `mmap`, `from_raw_parts` and `munmap` (rows 13, 19,
22) never ran under ASan either: the host has no `/dev/video*` that the
tests use.

Extra, the whole suite under ASan (same flags, no filter):
**231 passed, 0 failed, 5 ignored**, then exit 1, because LeakSanitizer
reported 571 bytes in 10 allocations. Symbolized with `nm -C -n`, every
leak is in `led::Led::find_in`, reached from `led::tests::*`. Those tests
call `std::mem::forget(led)` on purpose to simulate `kill -9`
(`src/led.rs:592`, `620`, `643`). This is expected, not a fault, and it
has nothing to do with `unsafe`. For an ASan run of the full suite to exit
0, use `ASAN_OPTIONS=detect_leaks=0` (owner if anyone wants that: #513,
src/led.rs).

### 3.3 Extra host experiments

- `$TMPDIR/hrtb`: `fn next_frame<R>(f: impl FnOnce(&[u8]) -> R)` with
  `next_frame(|d| d)` is rejected by rustc ("lifetime may not live long
  enough"). So the mmap slice cannot leave `next_frame` (row 19).
- `$TMPDIR/pdeath` (tokio =1.53.2, libc =0.2.190, x86_64): `Command::pre_exec(|| { raise(SIGTERM); Ok(()) })`
  spawning `sh -c 'echo exec-ran'`:
  - before any tokio signal handler is installed: child ends by signal 15
    and prints nothing (the fallback works);
  - after `tokio::signal::unix::signal(SignalKind::terminate())`: child
    **exits 0 and prints `exec-ran`** (the fallback is a no-op). This
    reproduces finding L1.

## 4. Findings

Owners: `src/v4l2.rs` is being changed by open plans **#495 / #472 / #503**.
`src/libcamera.rs` and `src/netmgr/wpa.rs` have **no open plan: new plan
needed**. Nothing was fixed here. The sketches are not in the repository.

### V1. arm32 buffer ioctls rely on the kernel's time32 compat path

- Severity: medium (unproven invariant). If the board kernel lacks it,
  the arm camera path is dead: every QUERYBUF/QBUF/DQBUF fails with ENOTTY.
- Where: `src/v4l2.rs:161-163` (`timestamp: [libc::c_long; 2]`), and
  `src/v4l2.rs:197-199` (`VIDIOC_QUERYBUF/QBUF/DQBUF` from
  `size_of::<Buffer>()` = 68).
- Owner: #495 / #472 / #503 (src/v4l2.rs). The kernel-config check
  belongs to the Pi board check, which waits for root on the Pi unit
  (docs/pi-board-check.md §6).
- What: on arm-unknown-linux-musleabihf, `Buffer` is 68 bytes with
  `timestamp` at 20, which is `v4l2_buffer_time32`. The native
  `v4l2_buffer` of a 32-bit kernel (`__kernel_v4l2_timeval`, two
  `long long`) is 80 bytes, align 8, with `timestamp` at 24 and `m` at 64.
  Its request numbers are 0xc0505609/0xc050560f/0xc0505611. The 68-byte
  numbers 0xc0445609/0xc044560f/0xc0445611 are accepted only through
  `VIDIOC_*_TIME32` in `drivers/media/v4l2-core/v4l2-ioctl.c`, which is
  built only with `CONFIG_COMPAT_32BIT_TIME=y`. That is the default today,
  but a y2038-only kernel config can turn it off. (This kernel-source
  detail, which has applied since Linux 5.6, is cited from knowledge of
  the kernel tree. The kernel source was not fetched for this audit.) On an arm64 kernel running
  the 32-bit binary (a Zero 2 W with a 64-bit kernel), the compat
  translation in `v4l2-compat-ioctl32.c` needs the same option. riscv64 is
  not affected (88 bytes, identical to the kernel).
- Not checked here: neither the Pi kernel nor the LicheeRV kernel config
  was read.
- Test sketch: a target-only test that pins the decision, so a later
  change to the libc crate (time64 `c_long`/`timeval`) or the kernel ABI
  shows up. A board-side check confirms the kernel half.

  ```rust
  // src/v4l2.rs tests: compiled in the arm cross build (const) and run
  // under qemu-arm or on the Pi.
  #[cfg(all(target_arch = "arm", target_pointer_width = "32"))]
  const _: () = {
      use std::mem::offset_of;
      // time32 ABI: needs CONFIG_COMPAT_32BIT_TIME=y on the board kernel.
      assert!(size_of::<Buffer>() == 68);
      assert!(offset_of!(Buffer, timestamp) == 20);
      assert!(offset_of!(Buffer, m) == 52);
      assert!(offset_of!(Buffer, request_fd) == 64);
  };

  // Board check (fails on a kernel without the compat path):
  //   zcat /proc/config.gz | grep -x CONFIG_COMPAT_32BIT_TIME=y
  // or, on the board, a test that would fail with ENOTTY today if it is off:
  #[test]
  #[ignore = "needs /dev/video0 on the Pi"]
  fn querybuf_is_accepted_by_this_kernel() {
      let dev = Device::open("/dev/video0").unwrap();
      dev.set_format(640, 480, FourCC(*b"MJPG")).unwrap();
      let s = dev.start_stream(2); // QUERYBUF + QBUF with the 68-byte struct
      assert!(s.is_ok(), "{:?}", s.err()); // Err(ENOTTY) without COMPAT_32BIT_TIME
  }
  ```

### L1. The PDEATHSIG race fallback does not kill the child in the server

- Severity: medium-low. The window is narrow (tailvision must die between
  `fork` and `prctl`). When it is hit, the still program (cvi-still /
  libcamera-still) runs on unsupervised and keeps the camera. That is the
  exact case `die_with_parent` exists to prevent.
- Where: `src/libcamera.rs:163-165`, with the handler installed at
  `src/main.rs:1030`.
- Owner: src/libcamera.rs, **no open plan: new plan needed**.
- What: `raise(SIGTERM)` in the forked child runs the *parent's*
  SIGTERM disposition. std's `do_exec` resets only SIGPIPE (checked in the
  nightly std source, `library/std/src/sys/process/unix/unix.rs`). After
  `shutdown_signal()` has run once at server start, the disposition is
  tokio's handler (signal-hook-registry style), which is async-signal-safe,
  records the event and returns. The child then execs as if nothing
  happened. Reproduced on the host (§3.3). Signals that cannot be caught
  (`SIGKILL`), `_exit(…)`, or returning an `Err` from the closure (so spawn
  fails) do not have this problem. Async-signal-safety of the closure
  itself holds.
- Test sketch (needs a seam that lets the test pick `parent`; the test
  fails today):

  ```rust
  // src/libcamera.rs tests. Seam: fn die_with_parent_of(cmd, parent: pid_t)
  // that die_with_parent calls with getpid().
  #[tokio::test(flavor = "multi_thread")]
  async fn child_whose_parent_is_gone_does_not_exec_even_with_a_sigterm_handler() {
      // What main.rs does at server start.
      let _term = tokio::signal::unix::signal(
          tokio::signal::unix::SignalKind::terminate()).unwrap();
      let mut cmd = std::process::Command::new("sh");
      cmd.args(["-c", "echo exec-ran"]);
      // A parent pid that is never ours: takes the getppid() != parent branch.
      let out = die_with_parent_of(&mut cmd, 1).output();
      let ran = out.as_ref().is_ok_and(|o| o.stdout.starts_with(b"exec-ran"));
      assert!(!ran, "the child must not exec once its parent is gone: {out:?}");
  }
  ```

### W1. A stale pid file can make tailvision signal an unrelated process

- Severity: medium. tailvision runs as root, so `kill(pid, 0)` succeeds
  for *any* live process. If hostapd, dnsmasq, wpa_supplicant or udhcpc
  dies without removing its pid file (crash, OOM kill, SIGKILL), and the
  pid is later reused, then `stop_pidfile` sends SIGTERM and, 2 s later,
  SIGKILL to whatever process now owns that pid. `hotspot_running()` /
  `pid_of(HOTSPOT_DNSMASQ_PID)` also report a hotspot that is not there
  (`src/netmgr/wpa.rs:681`, `691`). `/run` is tmpfs, so a reboot clears it,
  but a long uptime with daemon restarts does not.
- Where: `src/netmgr/wpa.rs:65-69` (`pid_of`), `src/netmgr/wpa.rs:72-86`
  (`stop_pidfile`). Line 82 also signals the pid read first, after
  line 80 re-read the file (TOCTOU).
- Owner: src/netmgr/wpa.rs, **no open plan: new plan needed**.
- Not a fault: `pid <= 0` and `-1` never reach `kill` (the `pid > 0` guard),
  and `pid_t` is 4 bytes on both targets. Covered by the existing test at
  `src/netmgr/wpa.rs:1000-1004`.
- Test sketch (fails today: the unrelated `sleep` is killed). A fix
  would check `/proc/<pid>/comm` (or `exe`) against the expected daemon,
  or use a pidfd from our own spawn:

  ```rust
  // src/netmgr/wpa.rs tests
  #[tokio::test]
  async fn stop_pidfile_leaves_an_unrelated_process_alone() {
      let dir = std::env::temp_dir().join(format!("tv-w1-{}", std::process::id()));
      std::fs::create_dir_all(&dir).unwrap();
      let pf = dir.join("hostapd.pid");
      // A live process that is not hostapd, as after pid reuse.
      let mut other = std::process::Command::new("sleep").arg("30").spawn().unwrap();
      std::fs::write(&pf, format!("{}\n", other.id())).unwrap();

      assert!(pid_of(pf.to_str().unwrap()).is_none(), "sleep is not hostapd");
      stop_pidfile(pf.to_str().unwrap()).await;
      assert!(other.try_wait().unwrap().is_none(), "unrelated process was signalled");

      other.kill().unwrap();
      other.wait().unwrap();
      std::fs::remove_dir_all(&dir).unwrap();
  }
  ```

  (The sketch assumes `pid_of` learns which daemon it expects, for
  example from the pid file name or a new argument. Today both asserts
  fail.)

### V2. A DQBUF index out of range panics in the capture path

- Severity: low. **No memory unsafety**: `self.maps[buf.index as usize]`
  is a bounds-checked Vec index, so a buggy or hostile driver gets a
  panic, not an out-of-bounds read. But the panic loses the dequeued
  buffer (it is never re-queued), and in the server it kills the capture
  task instead of returning an `io::Error`. `buf.flags & V4L2_BUF_FLAG_ERROR`
  is not checked either: a frame the driver marked corrupt is handed to `f`
  (that is still within the mapping, `used <= len`).
- Where: `src/v4l2.rs:409`.
- Owner: #495 / #472 / #503 (src/v4l2.rs).
- Test sketch (needs a pure seam for the index/length step; the test
  fails today because the logic panics instead of returning Err):

  ```rust
  // Seam: fn frame_slot(maps: &[(*mut u8, usize)], index: u32, bytesused: u32)
  //           -> io::Result<(*mut u8, usize)>
  // which next_frame uses in place of maps[buf.index as usize] + min().
  #[test]
  fn dqbuf_index_out_of_range_is_an_error_not_a_panic() {
      let mut a = [0u8; 16];
      let maps = [(a.as_mut_ptr(), a.len())];
      let r = std::panic::catch_unwind(|| frame_slot(&maps, 7, 4));
      let r = r.expect("must not panic on a driver-supplied index");
      assert!(r.is_err());
      assert_eq!(frame_slot(&maps, 0, 99).unwrap().1, 16, "clamped to the mapping");
  }
  ```

### V3. The 32-bit layout is only checked by size, and only in the cross build

- Severity: low (coverage gap, not a fault today: §2 shows every offset is
  right on both targets).
- Where: `src/v4l2.rs:173-180` (const size asserts), `src/v4l2.rs:450-504`
  (tests). The module doc at `src/v4l2.rs:5-7` names "32-bit ARM (EABI) and
  x86_64" but not riscv64, which is now a release target.
- Owner: #495 / #472 / #503 (src/v4l2.rs).
- What: `cargo test` runs only on x86_64, so the `else` (32-bit)
  branches of `ioctl_numbers_match_the_kernel_headers` and
  `struct_sizes_and_ioctl_numbers_follow_the_formula` never run in the
  gate. On arm, only the `const _` size asserts are evaluated (by the
  release cross build). No field offset is asserted on any target, so
  reordering two same-sized fields, or a padding change in a union (for
  example `BufferM` gaining a `u64`), would pass every check while the
  kernel writes `m.offset` somewhere else and `mmap` gets a wrong offset.
- Test sketch (a const block, so both release cross builds check it; it
  fails if, for example, `memory` and `sequence` were swapped):

  ```rust
  const _: () = {
      use std::mem::offset_of;
      let p64 = size_of::<usize>() == 8;
      assert!(offset_of!(Buffer, timestamp) == if p64 { 24 } else { 20 });
      assert!(offset_of!(Buffer, sequence) == if p64 { 56 } else { 44 });
      assert!(offset_of!(Buffer, memory)   == if p64 { 60 } else { 48 });
      assert!(offset_of!(Buffer, m)        == if p64 { 64 } else { 52 });
      assert!(offset_of!(Buffer, length)   == if p64 { 72 } else { 56 });
      assert!(offset_of!(Format, fmt)      == if p64 { 8 } else { 4 });
      assert!(offset_of!(FrmSizeEnum, size) == 12);
      assert!(offset_of!(FmtDesc, pixelformat) == 44);
      assert!(offset_of!(RequestBuffers, flags) == 16);
  };
  ```

### V4 / V5. Notes (no fault)

- V4 (`src/v4l2.rs:205`): `xioctl` is an `unsafe fn` without a `# Safety`
  section. The contract is in the SAFETY comment at line 207 only.
  Owner #495 / #472 / #503. Clippy does not require the section, because
  the function is private. No test sketch: this is documentation.
- V5 (`src/v4l2.rs:337`): the buffers are mapped `PROT_READ | PROT_WRITE`,
  but tailvision only reads them. `PROT_READ` would turn an accidental write
  through a future `&mut` cast into a SIGSEGV instead of corrupting a
  frame the driver owns. Owner #495 / #472 / #503. No test sketch: there is
  no fault to fail on.

## 5. Gate

The change is this file only (`git diff --name-only` shows only
`docs/unsafe-audit.md`). Run on the writing machine with stable 1.100.1:

```
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release --target arm-unknown-linux-musleabihf
cargo build --release --target riscv64gc-unknown-linux-musl
```

All five passed: fmt clean, clippy clean, `cargo test` 231 passed / 0 failed /
5 ignored in the main suite (and every other test binary ok), both release
cross builds finished.

## 6. Did not run

- Anything on a board: no Pi Zero, no LicheeRV Nano, no camera, no
  hostapd/wpa_supplicant. Board checks wait for tailvision-02 to come back,
  and the Pi swap waits for root on the Pi unit (docs/pi-board-check.md §6).
- The kernel side of V1: `CONFIG_COMPAT_32BIT_TIME` was not read from either
  board kernel or from the image's kernel config.
- A C-compiled arm32 `<linux/videodev2.h>` layout: there is no arm cross
  sysroot here. The arm kernel layout comes from structs transcribed
  from the UAPI and compiled by rustc for the arm target (§2.1 item 3).
- Miri for any test that opens files with isolation on, spawns processes,
  calls `kill`, or issues V4L2 ioctls (§3.1). Miri has no model for V4L2
  ioctls, `mmap` of a device, `fork`/`pre_exec`, or `kill`.
- ASan over `mmap`/`from_raw_parts`/`munmap` (rows 13, 19, 22): no V4L2
  device on the host, and no test fakes one.
- ASan on the cross targets: only x86_64-unknown-linux-gnu was built
  with `-Zsanitizer=address`. The sanitizer is not supported on the musl
  targets.
- qemu user-mode runs of the 32-bit test branches: qemu is not in this
  machine's dependency cache. docs/host-audit.md §2 used it on another
  machine.
