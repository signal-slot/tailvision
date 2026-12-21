# Unsafe audit

Date: 2026-12-15
Commit: section 1 (inventory) is pinned to `5114cd2` (main tip, "tests/record_backend_parity: both backends' record replies carry the same core fields"). The layout, Miri, ASan and findings sections (2, 3, 4) were measured at `b1dd22d` ("case: cite the 38 mm Zero cable (PCN 48) ..."); their `src/` line numbers are those of `b1dd22d`, their row numbers are the *Old row* column of section 1. Re-check section 1 with `grep -rn '\bunsafe\b' src` (102 matches at `5114cd2`).
rustc: 1.100.1 (20ddd0171 2026-11-25) (stable, gate and layout builds)
rustc nightly: 1.102.0-nightly (995a63205 2026-12-14), miri 0.1.0 (995a63205e 2026-12-14) (Miri and ASan)
Tip runs (unsafe-audit-tip-runs): the layout tables of §2 (new §2.4), the Miri run of §3.1 and the ASan run of §3.2 were redone at `f32f8bb` (main tip, "Apply the spot-mut-netmgr corrections to docs/mutation.md (turn 1)", 102 `unsafe` matches under `src/`) with rustc nightly 1.103.0-nightly (47a8f579a 2026-12-20), miri 0.1.0 (47a8f579a6 2026-12-20). The `b1dd22d` results are kept only as history notes.

**NOTHING ran on a board.** Every result here comes from reading the code,
from compiler-computed layouts on the host, from Miri (an interpreter), or
from an AddressSanitizer build of the host (x86_64) test suite. No camera,
no V4L2 driver, no hostapd and no wpa_supplicant was used. No device of
the farm was used. Neither target kernel's configuration was looked at
(see finding V1).

Plan #521, items `unsafe-audit` and `unsafe-audit-refresh`. This file changes nothing under `src/`.
It reports faults and hands each one to the plan that owns the file. Each
handoff comes with a test sketch. The sketches live only in this document.

## 1. Inventory

Command (re-run it to re-check this section):

```
grep -rn '\bunsafe\b' src
```

**Re-pinned.** The line numbers in this section were taken at `5114cd2` (the tip of `main` when this section was refreshed; the first audit used `b1dd22d`). At `5114cd2` the grep finds **102 matches**: 71 in `src/v4l2.rs`, 8 in `src/libcamera.rs`, 2 in `src/netmgr/wpa.rs`, 4 in `src/record_preflight.rs`, 3 in `src/record_cleanup.rs`, 4 in `src/rpicam_vid.rs`, 2 in `src/recordings.rs`, 2 in `src/gadget.rs`, 1 in `src/gadget/sequence_tests.rs`, 1 in `src/bin/fake_cvi_still.rs`, 2 in `src/record/mod.rs`, 2 in `src/web.rs`. The two `src/web.rs` matches (159, 1435) are not code: line 159 is a doc comment naming the CSP keyword `'unsafe-inline'`, line 1435 is a string literal in a test assertion. They are listed in section 1.2b so that every grep line is accounted for; the other 100 are `unsafe` code. No other file under `src/` contains the word. Each entry names the enclosing function, so it can be found again after the lines shift.

By kind: **1** `unsafe fn` (`src/v4l2.rs:228`, `xioctl`), **1** `unsafe impl` (`src/v4l2.rs:1796`, `Send for Encoder`), and **98** `unsafe` blocks (the 2 non-code `src/web.rs` matches excluded). Test code accounts for 24 of the code matches (the rest is production code). There is no `unsafe trait` and no `extern` block.

**What changed since `b1dd22d`** (29 matches then, 102 now):

- `src/v4l2.rs` went from 23 to 71. The old rows moved (column *Old row* maps them to the numbering that sections 3 and 4 still use), one `QBUF` error path (501) was added to `Stream::next_frame`, and the V4L2 M2M encoder (`m2m` module, from line 1266) added the rest, together with `unsafe impl Send for Encoder` and a test module.
- **New files with `unsafe`:** `src/record_preflight.rs` (4), `src/record_cleanup.rs` (3), `src/rpicam_vid.rs` (4), `src/recordings.rs` (2), `src/gadget.rs` (2), `src/gadget/sequence_tests.rs` (1).
- `src/libcamera.rs` went from 3 to 8: the same three production blocks (the `pre_exec` block now sits in `die_with_parent_of`, line 155), the watchdog `kill(SIGTERM)` / `kill(SIGKILL)` pair in `stream_camera` (507, 513) and three test lines.
- `src/netmgr/wpa.rs` is still 2 matches, not 3: the pid probe and signal now go through `Real::alive` / `Real::signal` (the `Sys` trait seam). The `kill(pid, SIGKILL)` of b1dd22d is the same `signal` call, made from `stop_pidfile` line 197.
- **Removed:** nothing is gone that is not described above. Old row 29 (`kill(pid, SIGKILL)`) and old row 25's separate libc calls have no entry of their own, because they are covered by `Real::signal` (line 109) and the `pre_exec` block (line 155).
- **Fixed by others since b1dd22d:** L1 (libcamera PDEATHSIG fallback, now restores `SIG_DFL`) and V2 (`frame_span` returns `Err` for a bad DQBUF index). See section 4.

Row numbers in sections 3 and 4 are the `b1dd22d` row numbers: look them up in the *Old row* column. A `-` means the block did not exist then.

### 1.1 src/v4l2.rs

| file:line (enclosing function) | Old row | What it does | Invariant it relies on | Holds? |
| --- | --- | --- | --- | --- |
| src/v4l2.rs:228 (xioctl) | 1 | `unsafe fn xioctl<T>(fd, req, arg: *mut T)` | The caller passes an `arg` that points to a live, writable `T`, and `size_of::<T>()` equals the size encoded in `req` (bits 16..29). Private, so no `# Safety` section is required (V4). | yes at every call site below |
| src/v4l2.rs:231 (xioctl) | 2 | `libc::ioctl(fd, req as _, arg)` | musl declares `ioctl(int, int, ...)`. `req as _` reinterprets the u32 as c_int, and the kernel reads `cmd` as `unsigned int` again, so the bits survive (also on 64-bit, where the kernel truncates again). EINTR is retried. | yes |
| src/v4l2.rs:267 (frame_size) | 7 | reads union `fs.size.discrete` / `.stepwise` | Every bit pattern is a valid u32, so either read is defined. Only the meaning depends on `typ`. | yes |
| src/v4l2.rs:283 (capture_format) | 8 | `zeroed::<Format>()` | all-zero is a valid value (integers, integer arrays, unions of integer structs) | yes |
| src/v4l2.rs:330 (Device::enum_formats) | 3 | `zeroed::<FmtDesc>()` | all-zero is a valid value (integers, integer arrays, unions of integer structs) | yes |
| src/v4l2.rs:334 (Device::enum_formats) | 4 | `VIDIOC_ENUM_FMT` with `&mut FmtDesc` | size 64 == 0xc0405602 | yes |
| src/v4l2.rs:350 (Device::enum_framesizes) | 5 | `zeroed::<FrmSizeEnum>()` | all-zero is a valid value (integers, integer arrays, unions of integer structs) | yes |
| src/v4l2.rs:354 (Device::enum_framesizes) | 6 | `VIDIOC_ENUM_FRAMESIZES` with `&mut FrmSizeEnum` | size 44 == 0xc02c564a | yes |
| src/v4l2.rs:372 (Device::set_format) | 9 | `VIDIOC_S_FMT` with `&mut Format` | size 204 (arm) / 208 (riscv64) == 0xc0cc5605 / 0xc0d05605 | yes |
| src/v4l2.rs:374 (Device::set_format) | 10 | reads union `f.fmt.pix` | All bit patterns of `PixFormat` (12 x u32) are valid; the driver fills `pix` for `BUF_TYPE_VIDEO_CAPTURE`. | yes |
| src/v4l2.rs:380 (Device::start_stream) | 11 | `VIDIOC_REQBUFS` with `&mut RequestBuffers` | size 20 == 0xc0145608 | yes |
| src/v4l2.rs:393 (Device::start_stream) | 12 | `VIDIOC_QUERYBUF` with `&mut Buffer` | size 68 (arm, time32 ABI) / 88 (riscv64) == 0xc0445609 / 0xc0585609 | layout yes; kernel acceptance on arm unproven (V1) |
| src/v4l2.rs:396 (Device::start_stream) | 13 | `mmap(NULL, buf.length, RW, MAP_SHARED, fd, buf.m.offset)` | Length is `buf.length` from QUERYBUF and exactly that length is stored with the pointer in `maps`. The offset is the u32 cookie at union offset 0 (little-endian), widened to `off_t` (8 bytes on both targets, section 2.3). `MAP_FAILED` is checked. `PROT_WRITE` is not needed (V5). | yes |
| src/v4l2.rs:412 (Device::start_stream) | 14 | `VIDIOC_QBUF` of a fresh `new_buffer(index)` | as QUERYBUF | as QUERYBUF |
| src/v4l2.rs:417 (Device::start_stream) | 15 | `VIDIOC_STREAMON` with `&mut i32` | `_IOW('V', 18, int)`, size 4 | yes |
| src/v4l2.rs:425 (new_buffer) | 16 | `zeroed::<Buffer>()` | all-zero is a valid value (integers, integer arrays, unions of integer structs) | yes |
| src/v4l2.rs:477 (Stream::next_frame) | 17 | `poll(&mut pfd, 1, ms)` | one valid `pollfd` on the stack, nfds = 1; EINTR retried | yes |
| src/v4l2.rs:495 (Stream::next_frame) | 18 | `VIDIOC_DQBUF` with `&mut Buffer` | as QUERYBUF | as QUERYBUF |
| src/v4l2.rs:501 (Stream::next_frame) | - | `VIDIOC_QBUF` on the `frame_span` error path (new since b1dd22d) | `buf` is the kernel-filled DQBUF result, so re-queueing it hands the dequeued buffer back and the queue does not shrink. The result is ignored. | yes |
| src/v4l2.rs:507 (Stream::next_frame) | 19 | `slice::from_raw_parts(p, used)` | `frame_span` (line 435) returns `(p, used)` from `maps.get(index)`: an out-of-range driver index is an `Err(InvalidData)` and no longer a panic (V2 is fixed), and `used = min(bytesused, len)`, so the slice stays inside the mapping. The mapping lives until `Drop`, which cannot run while `&mut self` is borrowed. `f` is higher-ranked, so the slice cannot escape. The buffer is dequeued while `f` runs. Alignment 1. | yes |
| src/v4l2.rs:510 (Stream::next_frame) | 20 | `VIDIOC_QBUF` with the dequeued `buf` | as QUERYBUF | as QUERYBUF |
| src/v4l2.rs:520 (Stream::drop) | 21 | `VIDIOC_STREAMOFF` in `Drop` | size 4; result ignored | yes |
| src/v4l2.rs:524 (Stream::drop) | 22 | `munmap(p, len)` for each `maps` entry | Each `(p, len)` was pushed right after a successful `mmap` of exactly `len`; `Drop` runs once and `maps` is never cloned. Partial setup is safe: an early `?` in `start_stream` drops the stream and unmaps only what was mapped. Unmapping comes before `REQBUFS(0)`. | yes |
| src/v4l2.rs:529 (Stream::drop) | 23 | `VIDIOC_REQBUFS(count = 0)` in `Drop` | as REQBUFS | yes |
| src/v4l2.rs:670 (tests::bytes_of) | - | test: view `&T` as bytes | only used on values built with `zeroed()`, so padding is initialised; length is `size_of::<T>()`; align 1 | yes (test) |
| src/v4l2.rs:675 (tests::fmtdesc) | - | `zeroed::<FmtDesc>()` | all-zero is a valid value (integers, integer arrays, unions of integer structs) (test helper) | yes |
| src/v4l2.rs:683 (tests::frmsize) | - | `zeroed::<FrmSizeEnum>()` | all-zero is a valid value (integers, integer arrays, unions of integer structs) (test helper) | yes |
| src/v4l2.rs:929 (tests::unknown_pixel_formats_survive_every_conversion_unchanged) | - | test: reads union `f.fmt.pix` | every bit pattern of `PixFormat` is valid; the test just wrote the member it reads | yes (test) |
| src/v4l2.rs:1010 (tests::capture_format_sets_only_type_size_and_pixel_format) | - | test: reads union `f.fmt.pix` | every bit pattern of `PixFormat` is valid; the test just wrote the member it reads | yes (test) |
| src/v4l2.rs:1035 (tests::capture_format_passes_zero_odd_and_huge_sizes_to_the_driver) | - | test: reads union `f.fmt.pix` | every bit pattern of `PixFormat` is valid; the test just wrote the member it reads | yes (test) |
| src/v4l2.rs:1050 (tests::capture_format_passes_zero_odd_and_huge_sizes_to_the_driver) | - | test: reads union `f.fmt.pix` | every bit pattern of `PixFormat` is valid; the test just wrote the member it reads | yes (test) |
| src/v4l2.rs:1088 (tests::new_buffer_sets_three_fields_and_leaves_every_other_byte_zero) | - | test: reads `b.m.offset` of a zeroed `Buffer` | every member of the union is a plain integer, so any read is defined | yes (test) |
| src/v4l2.rs:1109 (tests::buffer_union_offset_shares_its_low_bytes_with_userptr) | - | test: reads `b.m.userptr` | every member of the union is a plain integer, so any read is defined | yes (test) |
| src/v4l2.rs:1114 (tests::buffer_union_offset_shares_its_low_bytes_with_userptr) | - | test: reads `b.m.offset` | every member of the union is a plain integer, so any read is defined | yes (test) |
| src/v4l2.rs:1139 (tests::xioctl_reports_the_os_error_of_a_closed_descriptor) | - | test: `xioctl(-1, REQBUFS, &mut req)` | fd -1 fails with EBADF before the kernel touches `req`, which is a live `RequestBuffers` | yes (test) |
| src/v4l2.rs:1144 (tests::xioctl_reports_the_os_error_of_a_closed_descriptor) | - | test: `xioctl(-1, STREAMOFF, &mut typ)` | as above, `typ` is a live i32 | yes (test) |
| src/v4l2.rs:1172 (tests::next_frame_fails_before_calling_the_closure_and_drop_unmaps) | - | test: anonymous `mmap` standing in for a driver buffer | fresh private anonymous mapping of `len` 4096, `MAP_FAILED` asserted; handed to a `Stream`, whose `Drop` unmaps it once | yes (test) |
| src/v4l2.rs:1197 (tests::next_frame_fails_before_calling_the_closure_and_drop_unmaps) | - | test: `msync` probe of the unmapped range | only probes the range; expects ENOMEM after `Drop`, so it dereferences nothing | yes (test) |
| src/v4l2.rs:1437 (m2m::Plane::zeroed) | - | `zeroed::<Plane>()` (integers, union of integers) | all-zero is a valid value (integers, integer arrays, unions of integer structs) | yes |
| src/v4l2.rs:1521 (m2m::query_cap) | - | `zeroed::<Capability>()` | all-zero is a valid value (integers, integer arrays, unions of integer structs); `Capability` is 104 bytes on both targets | yes |
| src/v4l2.rs:1523 (m2m::query_cap) | - | `VIDIOC_QUERYCAP` with `&mut Capability` | size 104 == 0x80685600 (`_IOR`) | yes |
| src/v4l2.rs:1530 (m2m::get_ctrl) | - | `VIDIOC_G_CTRL` with `&mut Control` | `Control` is 8 bytes == 0xc008561b | yes |
| src/v4l2.rs:1538 (m2m::set_ctrl) | - | `VIDIOC_S_CTRL` with `&mut Control` | 8 bytes == 0xc008561c | yes |
| src/v4l2.rs:1552 (m2m::set_frame_rate) | - | `zeroed::<StreamParm>()` | all-zero is a valid value (integers, integer arrays, unions of integer structs) | yes |
| src/v4l2.rs:1559 (m2m::set_frame_rate) | - | `VIDIOC_S_PARM` with `&mut StreamParm` | 204 bytes on both targets (its union holds only `[u8; 200]` and integers) == 0xc0cc5616 | yes |
| src/v4l2.rs:1561 (m2m::set_frame_rate) | - | reads union `p.parm.fields.timeperframe` | all members are integers, so the read is defined; the driver returns the value it set | yes |
| src/v4l2.rs:1575 (m2m::encoder_cmd) | - | `VIDIOC_ENCODER_CMD` with `&mut EncoderCmd` | 40 bytes == 0xc028564d; the struct is built by value, so every byte is initialised | yes |
| src/v4l2.rs:1580 (m2m::set_mplane_format) | - | `zeroed::<MplaneFormat>()` | all-zero is a valid value (integers, integer arrays, unions of integer structs) | yes |
| src/v4l2.rs:1584 (m2m::set_mplane_format) | - | `VIDIOC_S_FMT_MPLANE` with `&mut MplaneFormat` | 204 (arm) / 208 (riscv64), equal to `Format`, const-asserted == 0xc0cc5605 / 0xc0d05605. The union holds a `usize`, so `fmt` is at offset 4 / 8 | yes |
| src/v4l2.rs:1586 (m2m::set_mplane_format) | - | reads union `f.fmt.pix_mp` | `PixFormatMplane` is 192 bytes, integers only (the kernel declares it packed, every field is naturally aligned, const-asserted), so any bit pattern is valid; the driver fills it for an MPLANE type | yes |
| src/v4l2.rs:1647 (m2m::mplane_buffer) | - | `zeroed::<Buffer>()` | all-zero is a valid value (integers, integer arrays, unions of integer structs) | yes |
| src/v4l2.rs:1666 (m2m::wait) | - | `poll(&mut pfd, 1, ms)` | one valid `pollfd`; EINTR retried | yes |
| src/v4l2.rs:1796 (m2m (impl Send for Encoder)) | - | `unsafe impl Send for Encoder` | `Encoder` holds `Mapping { ptr: *mut u8, len }` values, which make it `!Send` by default. The mappings belong to this value alone, are only touched through `&mut self`, and unmapped once in `Drop`; the fd and the driver buffers have no thread affinity. `Sync` is not implemented. Nothing is shared between threads, so it holds. (b1dd22d had no `unsafe impl`.) | yes |
| src/v4l2.rs:1973 (Encoder::request) | - | `VIDIOC_REQBUFS` with `&mut RequestBuffers` | size 20 | yes |
| src/v4l2.rs:1982 (Encoder::map) | - | `VIDIOC_QUERYBUF` with `&mut Buffer` whose `m.planes` points at a stack `Plane` | `Buffer` as above (68/88 bytes; arm is time32, V1); `buf.length = 1` is the plane count, and `plane` outlives the call. The pointer is stored in the `m.userptr` slot, which is pointer-sized on both targets | yes |
| src/v4l2.rs:1985 (Encoder::map) | - | `mmap(NULL, plane.length, RW, MAP_SHARED, fd, plane.m.mem_offset)` | `len = plane.length` from QUERYBUF and exactly that length is stored in `Mapping`. The offset is the u32 `mem_offset` at `Plane` offset 8 (const-asserted), widened to the 8-byte `off_t`. `MAP_FAILED` is checked. A length of 0 makes `mmap` fail with EINVAL, so no empty mapping can be stored | yes |
| src/v4l2.rs:2058 (Encoder::queue_capture) | - | `VIDIOC_QBUF` of a CAPTURE buffer | `index` is one of our own (`cap_maps[index]` bounds-checked indexing, `plane.length` from our mapping); `plane` outlives the call | yes |
| src/v4l2.rs:2066 (Encoder::stream_on) | - | `VIDIOC_STREAMON` with `&mut i32` | size 4 | yes |
| src/v4l2.rs:2116 (Encoder::reclaim_output) | - | `VIDIOC_DQBUF` of an OUTPUT buffer | the index comes back through `reclaim_index`, which accepts only `index < out_count` and not already free, so a bad driver index cannot corrupt `out_free` | yes |
| src/v4l2.rs:2169 (Encoder::queue_output) | - | `VIDIOC_QBUF` of an OUTPUT buffer | `index` came from `out_free`; on failure it goes back there; `plane` is a by-value local that outlives the call | yes |
| src/v4l2.rs:2195 (Encoder::queue_frame_with) | - | `slice::from_raw_parts_mut(ptr, len)` | `(ptr, len)` is `out_maps[index]`, a bounds-checked index of an index taken from `out_free`. The buffer is not queued, so nobody else (driver or code) uses it; the `&mut` slice ends before the QBUF. Mapping valid until `Drop`. `used > len` is rejected afterwards (`bytesused` can never exceed the mapping) | yes |
| src/v4l2.rs:2277 (Encoder::next_packet) | - | `VIDIOC_DQBUF` of a CAPTURE buffer | as the OUTPUT DQBUF; `plane` outlives the call | yes |
| src/v4l2.rs:2307 (Encoder::next_packet) | - | `VIDIOC_QBUF` on the `packet_span` error path | `buf` and `plane` still describe the buffer just dequeued; result ignored | yes |
| src/v4l2.rs:2320 (Encoder::next_packet) | - | `slice::from_raw_parts(p.add(start), end - start)` | `packet_span` (line 2386) takes `p` from `cap_maps.get(index)` (an error for a bad index), `end = min(bytesused, len)` and `start = min(data_offset, end)`, so `p.add(start)..p.add(end)` lies in the mapping and `end - start` cannot underflow. Valid until `munmap` in `Drop`; `f` is higher-ranked over `Packet<'_>` | yes |
| src/v4l2.rs:2419 (Encoder::drop) | - | `VIDIOC_STREAMOFF` for each streaming queue | size 4, result ignored; only queues that were started | yes |
| src/v4l2.rs:2424 (Encoder::drop) | - | `munmap(m.ptr, m.len)` for each `out_maps` and `cap_maps` entry | each `Mapping` was created from an `mmap` of exactly `len` and is unmapped once. `Drop` unmaps before `REQBUFS(0)` | yes |
| src/v4l2.rs:2559 (m2m::tests::capability_prefers_device_caps) | - | test: `zeroed::<Capability>()` | all-zero is a valid value (integers, integer arrays, unions of integer structs) | yes (test) |
| src/v4l2.rs:2595 (m2m::tests::mplane_buffer_points_at_its_plane) | - | test: reads `b.m.userptr` | every member of the union is a plain integer, so any read is defined | yes (test) |
| src/v4l2.rs:2694 (m2m::tests::fake_encoder) | - | test: `zeroed::<Capability>()` in a struct literal | all-zero is a valid value (integers, integer arrays, unions of integer structs) | yes (test) |
| src/v4l2.rs:2726 (m2m::tests::capability_names_use_the_whole_fixed_field) | - | test: `zeroed::<Capability>()` | all-zero is a valid value (integers, integer arrays, unions of integer structs) | yes (test) |
| src/v4l2.rs:2741 (m2m::tests::capability_without_the_device_caps_flag_ignores_that_field) | - | test: `zeroed::<Capability>()` | all-zero is a valid value (integers, integer arrays, unions of integer structs) | yes (test) |

### 1.2 src/libcamera.rs

| file:line (enclosing function) | Old row | What it does | Invariant it relies on | Holds? |
| --- | --- | --- | --- | --- |
| src/libcamera.rs:147 (die_with_parent) | 24 | `libc::getpid()` in the parent, before fork | no memory safety at stake; records the tgid for the race check in the next row | yes |
| src/libcamera.rs:155 (die_with_parent_of) | 25 | `Command::pre_exec(closure)`: `prctl(PR_SET_PDEATHSIG, SIGTERM)`; if `getppid() != parent`: `signal(SIGTERM, SIG_DFL)` then `raise(SIGTERM)` | (a) Only async-signal-safe calls run between fork and exec (`prctl`, `getppid`, `signal`, `raise`); the closure captures one `pid_t` and `last_os_error` only reads errno. (b) The L1 fault (the fallback `raise` was swallowed by the inherited tokio handler) is **fixed at this tip**: the closure now restores `SIG_DFL` first, and the test at line 1389 covers it. (c) PDEATHSIG follows the forking *thread*; the doc comment says so | yes (L1 closed) |
| src/libcamera.rs:185 (stop_child) | 26 | `kill(child.id(), SIGTERM)` | our own child, not reaped yet (`try_wait` has not returned `Some`), so the pid cannot be reused; `pid_t::try_from` skips the signal for an unrepresentable pid | yes |
| src/libcamera.rs:507 (stream_camera) | - | `libc::kill(pid, SIGTERM)` in the watchdog thread | `pid` is `child.id()` converted with `pid_t::try_from`; the child is reaped only on the calling thread after the watchdog is joined, so the pid cannot be reused under it (the SAFETY comment says so) | yes |
| src/libcamera.rs:513 (stream_camera) | - | `libc::kill(pid, SIGKILL)` after the grace period | as the SIGTERM row above | yes |
| src/libcamera.rs:1394 (tests::orphan_check_kills_the_child_even_when_sigterm_is_handled) | - | test: `libc::signal(SIGTERM, swallow_term)` | installs a no-op `extern "C"` handler (async-signal-safe) as tokio would; restored at line 1406. The `TURN` mutex serialises tests that touch the disposition | yes (test) |
| src/libcamera.rs:1403 (tests::orphan_check_kills_the_child_even_when_sigterm_is_handled) | - | test: `libc::getpid() + 1` | no memory safety at stake; a pid that is not our own parent | yes (test) |
| src/libcamera.rs:1406 (tests::orphan_check_kills_the_child_even_when_sigterm_is_handled) | - | test: `libc::signal(SIGTERM, old)` | restores the disposition returned by the first call (`old` is a valid `sighandler_t`) | yes (test) |

### 1.2b Files added to the inventory since b1dd22d (other than the V4L2 and libcamera tables above)

| file:line (enclosing function) | Old row | What it does | Invariant it relies on | Holds? |
| --- | --- | --- | --- | --- |
| src/bin/fake_cvi_still.rs:329 (main) | - | `libc::signal(SIGTERM / SIGINT, on_signal)` in one block | `on_signal` is an `extern "C" fn(c_int)` that only stores to an `AtomicBool` (`STOP`), so it is async-signal-safe; the cast `as *const () as sighandler_t` is the documented way to pass it. Test-support binary, not shipped | yes |
| src/record/mod.rs:738 (free_bytes) | - | `zeroed::<libc::statvfs>()` | all-zero is a valid `statvfs` (integers only) | yes |
| src/record/mod.rs:739 (free_bytes) | - | `libc::statvfs(c.as_ptr(), &mut st)` | `c` is a NUL-terminated `CString` that lives across the call (`path with NUL` is an error, not UB); `st` is a live writable `statvfs`; the return value is checked | yes |
| src/web.rs:159 (csp_for, doc comment) | - | **not code**: the word is in the doc comment `'unsafe-inline'` | CSP keyword in prose, no `unsafe` block | n/a |
| src/web.rs:1435 (tests::setup_page_csp_hashes_each_inline_script) | - | **not code**: the string literal `"unsafe"` in `assert!(!csp.contains("unsafe"))` | asserts the CSP has no `'unsafe-inline'`; no `unsafe` block | n/a |

### 1.3 src/netmgr/wpa.rs

| file:line (enclosing function) | Old row | What it does | Invariant it relies on | Holds? |
| --- | --- | --- | --- | --- |
| src/netmgr/wpa.rs:104 (Real::alive (impl Sys)) | 27 | `kill(pid, 0)` probe | pid is a `pid_t` from a caller that checked `pid > 0` (`pid_of`, line 185). Memory safety: none at stake. Identity: nothing checks that a live pid is our daemon (W1) | memory yes; identity **no** (W1) |
| src/netmgr/wpa.rs:109 (Real::signal (impl Sys)) | 28 | `kill(pid, sig)` (SIGTERM, then SIGKILL, from `stop_pidfile` lines 191 and 197) | as above, plus the check-then-act window (TOCTOU): the SIGKILL signals the pid read at the first `pid_of`, after two re-reads of the file | **no** (W1) |

### 1.4 src/record_preflight.rs

| file:line (enclosing function) | Old row | What it does | Invariant it relies on | Holds? |
| --- | --- | --- | --- | --- |
| src/record_preflight.rs:109 (fs_info) | - | `zeroed::<libc::statvfs>()` (new since b1dd22d) | all-zero is valid for the libc struct (integers only); sizes differ per target (musl arm32: 32-bit `c_ulong` fields, riscv64: 64-bit), libc declares both | yes |
| src/record_preflight.rs:110 (fs_info) | - | `libc::statvfs(path, &mut sv)` | `c` is a valid NUL-terminated `CString` (interior NULs are rejected before), `sv` is a live out buffer of libc's own type, so there is no hand-computed size. Failure is returned as `Err` | yes |
| src/record_preflight.rs:117 (fs_info) | - | `zeroed::<libc::statfs>()` | as line 109 | yes |
| src/record_preflight.rs:118 (fs_info) | - | `libc::statfs(path, &mut sf)` | as line 110. The `as u64` casts widen `f_bavail`, `f_frsize` and `f_type` on every target (they are narrower on arm32 and the arithmetic is `saturating_mul` in u64) | yes |

### 1.5 src/record_cleanup.rs

| file:line (enclosing function) | Old row | What it does | Invariant it relies on | Holds? |
| --- | --- | --- | --- | --- |
| src/record_cleanup.rs:150 (alive) | - | `kill(pid as i32, 0)` (new since b1dd22d) | no memory at stake. `/proc/<pid>/stat` is tried first. `pid as i32` wraps for pid > i32::MAX, and pid 0 would probe our own process group (R1) | memory yes; pid range **no** (R1) |
| src/record_cleanup.rs:166 (kill) | - | `kill(pid as i32, SIGTERM)` | as line 150; the pid was found in `/proc` and `alive()` was checked just before (check-then-act, the same TOCTOU class as W1 but with a `/proc` start-time-free pid) | memory yes; pid range **no** (R1) |
| src/record_cleanup.rs:201 (kill) | - | `kill(pid as i32, SIGKILL)` | as line 166; `alive()` is re-checked just before | memory yes; pid range **no** (R1) |

### 1.6 src/rpicam_vid.rs

| file:line (enclosing function) | Old row | What it does | Invariant it relies on | Holds? |
| --- | --- | --- | --- | --- |
| src/rpicam_vid.rs:598 (pipe) | - | `libc::pipe2(fds.as_mut_ptr(), O_CLOEXEC)` (new since b1dd22d) | `fds` is `[c_int; 2]`, which pipe2 fills on success; checked `!= 0` | yes |
| src/rpicam_vid.rs:602 (pipe) | - | `OwnedFd::from_raw_fd(fds[0])` and `fds[1]` | both are fresh descriptors nobody else owns, and each is wrapped exactly once. The error path returns before they are wrapped, but pipe2 only fills them on success, so nothing leaks | yes |
| src/rpicam_vid.rs:631 (keep) | - | `Command::pre_exec(closure)`: `fcntl(F_DUPFD_CLOEXEC, 10)` twice, `dup2(v, 3)`, `dup2(p, 4)` | Only async-signal-safe calls (`fcntl`, `dup2`); the closure captures two `RawFd` (Copy). The copies are at fd >= 10, so `dup2` onto 3 and 4 cannot overwrite a source that is still needed, and the copies stay close-on-exec. `vfd`/`pfd` stay valid because `video_w`/`pts_w` are owned by `keep` until after `spawn`. Errors return `last_os_error` | yes |
| src/rpicam_vid.rs:711 (interrupt) | - | `kill(child.id(), SIGINT)` | our own child, not reaped yet (`try_wait` comes after); `pid_t::try_from` guards the conversion | yes |

### 1.7 src/recordings.rs

| file:line (enclosing function) | Old row | What it does | Invariant it relies on | Holds? |
| --- | --- | --- | --- | --- |
| src/recordings.rs:129 (Store::free_bytes) | - | `zeroed::<libc::statvfs>()` (new since b1dd22d) | all-zero is valid (integers); the SAFETY comment sits on the next line | yes |
| src/recordings.rs:131 (Store::free_bytes) | - | `libc::statvfs(path, &mut st)` | valid NUL-terminated path (interior NUL rejected), live out buffer of libc's type; failure returned as `Err` | yes |

### 1.8 src/gadget.rs and src/gadget/sequence_tests.rs

| file:line (enclosing function) | Old row | What it does | Invariant it relies on | Holds? |
| --- | --- | --- | --- | --- |
| src/gadget.rs:738 (Gadget::send_within) | - | `poll(&mut pfd, 1, ms)` (new since b1dd22d) | `pfd` is one valid `pollfd` for an fd the open `File` keeps alive; `ms` is clamped to 1..=c_int::MAX; EINTR is retried | yes |
| src/gadget.rs:962 (tests::stalled_fifo) | - | test: `mkfifo(path, 0o600)` | valid NUL-terminated path; the return value is asserted | yes (test) |
| src/gadget/sequence_tests.rs:26 (fifo) | - | test: `mkfifo(path, 0o600)` | valid NUL-terminated path; the return value is asserted | yes (test) |

Lifetimes: `Stream<'a>` borrows `&'a Device`, so the fd outlives every mapping and ioctl `Drop` makes. `Encoder` owns its `File`, and its mappings are unmapped in `Drop` before the file closes (field drop order: `Drop::drop` runs first).

## 2. Struct layout on both targets

### 2.1 Method

1. **Rust side, both targets, compiler-computed.** A scratch crate in
   `$TMPDIR/layout` (not in the repo, not in /tmp) uses `include!` to pull in
   a verbatim copy of `src/v4l2.rs` lines 47..=225 (the
   constants, every `#[repr(C)]` struct and union, and the `ioc`/`iowr`
   helpers and `VIDIOC_*` constants). It puts `size_of`, `align_of` and
   `offset_of!` for every field into a `#[no_mangle] #[used] static LAYOUT: [u32; 72]`. (At the tip, §2.4,
   the crate also copies the M2M ranges 1271–1289 and 1336–1517 and emits one
   `u32` static per size, alignment, field offset and request number.)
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
consistent: the struct comment (`src/v4l2.rs:162`) says "two `long`s ...
whatever libc's time_t is", and the timestamp is never read.

### 2.2a Structs added since `b1dd22d` (M2M encoder, `src/v4l2.rs` `pub mod m2m`, line 1266 on)

Re-measured at the tip with the scratch crate in §2.4 (both targets, plus a C compile of the kernel UAPI): every figure in the table below was reproduced, and §2.4 holds the full per-field data. The module also carries `const _`
assertions (`src/v4l2.rs:1486` (`const _` block in `m2m`), checked by both release cross builds in the gate), and the sizes
below are those asserts. They equal the kernel UAPI sizes: §2.4 compiled the UAPI header with gcc for LP64 (riscv64 ABI) and, with `-m32` and stub libc headers, for ILP32 (the arm32 ABI for these structs, which contain no 64-bit member).

| Struct | arm32 size | riscv64 size | Ioctl number (arm32 / riscv64) | Notes |
| --- | --- | --- | --- | --- |
| `Capability` / `v4l2_capability` | 104 | 104 | `VIDIOC_QUERYCAP` 0x80685600 | integers and byte arrays only |
| `PixFormatMplane` / `v4l2_pix_format_mplane` | 192 | 192 | - | `num_planes` at offset 180; kernel declares it packed, all fields aligned |
| `MplaneFormat` / `v4l2_format` | 204 | 208 | `S_FMT_MPLANE` 0xc0cc5605 / 0xc0d05605 | same size as `Format`; union holds `usize` |
| `Plane` / `v4l2_plane` | 60 | 64 | - (embedded) | `m` at 8, `data_offset` at 12 / 16 |
| `StreamParm` / `v4l2_streamparm` | 204 | 204 | `S_PARM` 0xc0cc5616 | union is `[u8; 200]` plus integer structs, so 4-aligned |
| `Control` / `v4l2_control` | 8 | 8 | `G_CTRL` 0xc008561b, `S_CTRL` 0xc008561c | |
| `EncoderCmd` / `v4l2_encoder_cmd` | 40 | 40 | `ENCODER_CMD` 0xc028564d | |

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

### 2.4 Layout data measured at the tip (`f32f8bb`)

Method as in §2.1, redone at the tip. The scratch crate (`$TMPDIR/layout`,
libc `=0.2.190`) holds verbatim copies of `src/v4l2.rs` lines 47..=225 (the
non-M2M structs, unions, `ioc` helpers and `VIDIOC_*` constants) and, inside
a `mod m2m`, lines 1271–1289 (capability, buffer-type and memory constants) and
1336–1517 (every M2M `#[repr(C)]` struct and union, the `const _` asserts and
the `VIDIOC_*` constants). The copy only makes the private items `pub` so that
`size_of`, `align_of` and `offset_of!` can name them. Each value is one
`#[unsafe(no_mangle)] pub static ...: u32`. The values were read from the
assembly of `cargo +nightly rustc --release --lib --target <t> -- --emit=asm`
for `arm-unknown-linux-musleabihf`, `riscv64gc-unknown-linux-musl` and (as a
cross-check) `x86_64-unknown-linux-gnu`. The copied `const _` asserts held on
all three targets. The riscv64 values equal the x86_64 values everywhere
(both LP64).

Kernel side: `gcc 13.3.0` x86_64 (LP64, the riscv64 kernel ABI) compiled a
program that prints `sizeof`, `_Alignof`, `offsetof` and the request numbers
from the host's `<linux/videodev2.h>`. For the arm32 ABI,
`gcc -m32 -fsyntax-only -ffreestanding` compiled `_Static_assert`s of the
same sizes, offsets and request numbers against the same header, with a
two-struct stub `sys/time.h` (`timeval`, `timespec` of two 4-byte `long`s).
i386 and arm32 are both ILP32 with 4-byte `long` and pointers, and none of
the structs below has a 64-bit member, so they agree; this does **not**
cover `v4l2_buffer`, whose arm32 time32 figure stays the transcribed one of
§2.1 item 3. All asserts passed.

Sizes / alignments, bytes (Rust; the kernel size is equal in every row, and
the kernel alignment is equal except where noted):

| Struct | arm32 size / align | riscv64 size / align | Note |
| --- | --- | --- | --- |
| `FmtDesc` | 64 / 4 | 64 / 4 | |
| `FrmSizeEnum` / `FrmSizeUnion` | 44 / 4, 24 / 4 | 44 / 4, 24 / 4 | |
| `PixFormat` | 48 / 4 | 48 / 4 | |
| `FormatUnion` / `Format` | 200 / 4, 204 / 4 | 200 / 8, 208 / 8 | kernel `v4l2_format`: 208 / 8 (LP64), 204 (ILP32) |
| `RequestBuffers` | 20 / 4 | 20 / 4 | |
| `Timecode` | 16 / 4 | 16 / 4 | |
| `BufferM` / `Buffer` | 4 / 4, **68 / 4** | 8 / 8, 88 / 8 | arm32 is the time32 layout, see V1 and §2.2 |
| `m2m::Capability` | 104 / 4 | 104 / 4 | kernel 104 / 4 |
| `m2m::PlanePixFormat` | 20 / 4 | 20 / 4 | kernel 20 / 1 (packed) |
| `m2m::PixFormatMplane` | 192 / 4 | 192 / 4 | kernel 192 / 1 (packed); every field is naturally aligned, so all offsets agree |
| `m2m::MplaneFormatUnion` / `MplaneFormat` | 200 / 4, 204 / 4 | 200 / 8, 208 / 8 | equal to `FormatUnion` / `Format`; `_align: usize` gives the 8 |
| `m2m::PlaneM` / `Plane` | 4 / 4, 60 / 4 | 8 / 8, 64 / 8 | kernel `v4l2_plane` 64 / 8 (LP64), 60 (ILP32) |
| `m2m::Fract` | 8 / 4 | 8 / 4 | |
| `m2m::StreamParmFields` / `StreamParmUnion` / `StreamParm` | 40 / 4, 200 / 4, 204 / 4 | 40 / 4, 200 / 4, 204 / 4 | kernel `v4l2_streamparm` 204 / 4 on both |
| `m2m::Control` | 8 / 4 | 8 / 4 | |
| `m2m::EncoderCmd` | 40 / 4 | 40 / 4 | |

Field offsets of the M2M structs (arm32 / riscv64 where they differ; the
kernel offsets agree in every row, checked with the LP64 program for `capability.*`,
`pix_format_mplane.plane_fmt/num_planes/flags/xfer_func/reserved`,
`plane.m/data_offset/reserved` (LP64), `streamparm.parm`, `format.fmt` and
`encoder_cmd.flags` (with `-m32` only `plane.m`, `plane.data_offset`, `pix_format_mplane.num_planes` and `format.fmt` were asserted; the other arm32 offsets follow from the sizes above):

| Struct | Offsets |
| --- | --- |
| `Capability` | `version` 80, `capabilities` 84, `device_caps` 88, `reserved` 92 |
| `PlanePixFormat` | `sizeimage` 0, `bytesperline` 4, `reserved` 8 |
| `PixFormatMplane` | `width` 0, `height` 4, `pixelformat` 8, `field` 12, `colorspace` 16, `plane_fmt` 20, `num_planes` 180, `flags` 181, `ycbcr_enc` 182, `quantization` 183, `xfer_func` 184, `reserved` 185 |
| `MplaneFormat` | `typ` 0, `fmt` 4 / 8 |
| `Plane` | `bytesused` 0, `length` 4, `m` 8, `data_offset` 12 / 16, `reserved` 16 / 20 |
| `StreamParmFields` | `capability` 0, `mode` 4, `timeperframe` 8, `extendedmode` 16, `buffers` 20, `reserved` 24 |
| `StreamParm` | `typ` 0, `parm` 4 |
| `Control` | `id` 0, `value` 4 |
| `EncoderCmd` | `cmd` 0, `flags` 4, `raw` 8 |

The non-M2M offsets at the tip are those of §2.2 (every value re-read and
equal): `Format.fmt` 4 / 8; `Buffer.field` 16, `timestamp` 20 / 24,
`timecode` 28 / 40, `sequence` 44 / 56, `memory` 48 / 60, `m` 52 / 64,
`length` 56 / 72, `reserved2` 60 / 76, `request_fd` 64 / 80; the rest
equal on both targets.

Request numbers at the tip (hex, from the compiled `VIDIOC_*` constants).
"kernel" is gcc on `<linux/videodev2.h>`: LP64 for the riscv64 column,
`-m32` for the arm32 column (the `_Static_assert`s covered every row except
`VIDIOC_STREAMOFF` (the same `_IOW` as `STREAMON`), `QBUF`, `DQBUF` and `QUERYBUF`, whose arm32 number stays the time32
one of §2.2).

| Request | arm32 (Rust) | riscv64 (Rust) | kernel arm32 / riscv64 |
| --- | --- | --- | --- |
| `VIDIOC_QUERYCAP` (`_IOR`) | 0x80685600 | 0x80685600 | equal / equal |
| `VIDIOC_G_FMT` (`m2m`, `MplaneFormat`) | 0xc0cc5604 | 0xc0d05604 | equal / equal |
| `VIDIOC_S_FMT` and `S_FMT_MPLANE` (same number) | 0xc0cc5605 | 0xc0d05605 | equal / equal |
| `VIDIOC_G_PARM` | 0xc0cc5615 | 0xc0cc5615 | equal / equal |
| `VIDIOC_S_PARM` | 0xc0cc5616 | 0xc0cc5616 | equal / equal |
| `VIDIOC_G_CTRL` | 0xc008561b | 0xc008561b | equal / equal |
| `VIDIOC_S_CTRL` | 0xc008561c | 0xc008561c | equal / equal |
| `VIDIOC_ENCODER_CMD` | 0xc028564d | 0xc028564d | equal / equal |
| `VIDIOC_TRY_ENCODER_CMD` | 0xc028564e | 0xc028564e | equal / equal |
| `VIDIOC_ENUM_FMT` | 0xc0405602 | 0xc0405602 | equal / equal |
| `VIDIOC_REQBUFS` | 0xc0145608 | 0xc0145608 | equal / equal |
| `VIDIOC_QUERYBUF` | 0xc0445609 | 0xc0585609 | time32, see §2.2 / equal |
| `VIDIOC_QBUF` | 0xc044560f | 0xc058560f | time32, see §2.2 / equal |
| `VIDIOC_DQBUF` | 0xc0445611 | 0xc0585611 | time32, see §2.2 / equal |
| `VIDIOC_STREAMON` / `STREAMOFF` | 0x40045612 / 0x40045613 | same | equal / equal |
| `VIDIOC_ENUM_FRAMESIZES` | 0xc02c564a | 0xc02c564a | equal / equal |

Result: no mismatch. At the tip the M2M structs match the kernel on both
targets, field by field and in every request number, and the pre-M2M
structs are unchanged from `b1dd22d`. The only arm32 deviation from the
native kernel struct is still the `v4l2_buffer` time32 choice (V1).
**No new fault from the layouts.** Not covered: the arm32 `v4l2_buffer`
(80-byte native vs 68-byte time32) was not re-derived from a C compile, and
no kernel config was read.

## 3. Dynamic checks

Measured at the tip `f32f8bb` on x86_64 Linux (host kernel 6.8.0-147), with
rustc nightly 1.103.0-nightly (47a8f579a 2026-12-20) and miri 0.1.0
(47a8f579a6 2026-12-20). Stable (gate and layouts) is rustc 1.100.1.

Toolchain install, into the machine's dependency cache (this machine's
`$CONNECTED_DEPS_DIR` was empty; the nightly lives in its own rustup home so
the default stable toolchain is untouched):

```
export RUSTUP_HOME=$CONNECTED_DEPS_DIR/rustup
rustup toolchain install nightly --profile minimal \
  -c miri -c rust-src -t arm-unknown-linux-musleabihf -t riscv64gc-unknown-linux-musl
cargo +nightly miri setup
```

All build directories were under `$TMPDIR` (`miri-target`, `asan-target`,
`layout`). `.cargo/config.toml` sets `[build] jobs = 2`; the runs set
`CARGO_BUILD_JOBS=4` to build faster.

History: at `b1dd22d` (nightly 1.102.0, 2026-12-14) Miri ran the 45 tests of
`v4l2::`, `libcamera::` and `netmgr::wpa::` (23 pass, 22 unsupported, no UB,
isolation disabled) and ASan ran the same three filters (45 pass) and the whole
suite (231 pass, 5 ignored, LeakSanitizer 571 bytes in 10 allocations from
`led::Led::find_in`). Those tables are superseded by the tip runs below.
Between the two runs the M2M encoder, `src/record_*.rs`, `src/rpicam_vid.rs`,
`src/recordings.rs` and `src/gadget.rs` unsafe code appeared, and the suite grew
from 231 to 827 tests.

### 3.1 Miri

Command (one test per invocation, because an unsupported operation aborts the
whole test binary and would hide the tests after it; the 270 tests are every
test of the modules that contain `unsafe`):

```
export RUSTUP_HOME=$CONNECTED_DEPS_DIR/rustup CARGO_TARGET_DIR=$TMPDIR/miri-target
export MIRIFLAGS=-Zmiri-disable-isolation
cargo +nightly miri test --bin tailvision -- --exact <full::test::name>
# 4 invocations in parallel, 600 s timeout each; ~15 min wall for the 270 tests
```

The test set is every test whose path starts with `v4l2::` (58, including
`v4l2::m2m::`), `libcamera::` (25), `netmgr::wpa::` (38), `record_cleanup::` (6),
`record_preflight::` (6), `rpicam_vid::` (13), `recordings::` (14), `gadget::`
(68) or `record::` (42, includes `record::rpicam::`). `src/bin/fake_cvi_still.rs`
is a separate test-support binary with its own tests; it was **not** run (a
split-at-every-offset-pair test there is too slow for an interpreter).
`-Zmiri-disable-isolation` was used for all of them (needed to reach the real
filesystem). The isolated mode was not re-run at the tip: at `b1dd22d` it
gave strictly fewer passes (`open`, `statx`, `mkdir` refused).

Result: **149 pass, 116 unsupported, 2 Undefined Behavior, 1 failed, 1 timed out,
1 ignored** (270 tests). The two UB reports and what the others mean:

| Module | tests | pass | unsupported (first error, source) | other |
| --- | --- | --- | --- | --- |
| `v4l2::` (non-M2M and M2M) | 58 | 47 | 9 (below) | **2 UB** |
| `libcamera::` | 25 | 5 | 19: `socketpair` type `SOCK_SEQPACKET`, reached from std's `Command::spawn` pidfd path; 1: foreign fn `signal` at `src/libcamera.rs:1395` | |
| `netmgr::wpa::` | 38 | 36 | 2: foreign fn `kill` at `src/netmgr/wpa.rs:104` | |
| `record_cleanup::` | 6 | 5 | 1: foreign fn `posix_spawnattr_init` (std `Command::spawn`) | |
| `record_preflight::` | 6 | 2 | 4: foreign fn `statvfs` at `src/record_preflight.rs:110` | |
| `rpicam_vid::` | 13 | 4 | 9: `socketpair` `SOCK_SEQPACKET` (std `Command::spawn`) | |
| `recordings::` | 14 | 1 | 13: foreign fn `statvfs` at `src/recordings.rs:131` | |
| `gadget::` | 68 | 34 | 32: `open` with unsupported flags `0x800` (`O_NONBLOCK`) in std's file open | 1 failed, 1 ignored |
| `record::` (incl. `record::rpicam::`) | 42 | 15 | 26: foreign fn `statvfs` at `src/record/mod.rs:739` | 1 timeout |

The `v4l2::` rows by name (all 58 tests were run; the 47 passes include 24 of
`v4l2::m2m::tests::`):

| Test | Result |
| --- | --- |
| `v4l2::tests::capture_format_sets_only_type_size_and_pixel_format` | **Undefined Behavior** (finding M1, `src/v4l2.rs:1021`) |
| `v4l2::tests::new_buffer_sets_three_fields_and_leaves_every_other_byte_zero` | **Undefined Behavior** (finding M1, `src/v4l2.rs:1086`) |
| `v4l2::tests::ioctl_on_a_non_v4l2_fd_fails_without_panicking` | unsupported: `ioctl` request 0xc0405602 on a plain file, `src/v4l2.rs:231` (`xioctl`) |
| `v4l2::tests::a_node_that_is_not_v4l2_gives_enotty_not_an_empty_list` | unsupported: `ioctl` on a plain file, `src/v4l2.rs:231` |
| `v4l2::tests::next_frame_fails_before_calling_the_closure_and_drop_unmaps` | unsupported: "I/O readiness watching not supported for file", the `poll` in `next_frame`, `src/v4l2.rs:477` |
| `v4l2::m2m::tests::ioctls_on_a_non_v4l2_fd_fail_without_panicking` | unsupported: `ioctl` on a plain file |
| `v4l2::m2m::tests::stop_on_a_non_encoder_fails_without_marking_the_encoder_stopping` | unsupported: `ioctl` on a plain file |
| `v4l2::m2m::tests::reclaim_output_reports_a_failing_dqbuf_with_context` | unsupported: `ioctl` on a plain file |
| `v4l2::m2m::tests::queue_output_returns_the_buffer_on_a_bad_timestamp_or_a_failed_qbuf` | unsupported: `ioctl` on a plain file |
| `v4l2::m2m::tests::encoder_open_on_a_non_v4l2_node_is_a_clear_error` | unsupported: `open` with `O_NONBLOCK` (flag 0x800), `Encoder::open` |
| `v4l2::m2m::tests::encoder_config_rejects_zero_height_and_oversized_controls_before_ioctls` | unsupported: `open` with `O_NONBLOCK` |
| the other 47 (`fourcc_*`, `ioctl_numbers_match_the_kernel_headers`, `struct_sizes_and_ioctl_numbers_follow_the_formula`, `new_buffer_is_zeroed_capture_mmap`, `open_missing_device_is_a_clear_error`, `xioctl_reports_the_os_error_of_a_closed_descriptor` (the bad-fd `xioctl`), the pure `frame_span` / `packet_span` / `reclaim_index` / timeval / c-string / capability / layout tests of `m2m`) | pass |

Other results:

- `gadget::hidg_node_tests::decode_dev_null` **fails** under Miri
  (`left: (0, 0), right: (1, 3)`, `src/gadget/hidg_node_tests.rs:60`). Miri's
  `metadata()` reports `st_rdev` 0 for `/dev/null`, so this is a Miri
  modelling difference, not a fault in `dev_major_minor`; the same test
  passes natively and under ASan. Owner: no open plan (`src/gadget*`). Test
  sketch: add `#[cfg_attr(miri, ignore)]` to `decode_dev_null`; before that,
  `cargo +nightly miri test --bin tailvision -- --exact gadget::hidg_node_tests::decode_dev_null` fails.
- `gadget::e2e_tests::gadget_end_to_end_on_dummy_udc` is `#[ignore]` (it needs
  the dummy UDC): not run.
- `record::tests::record_event_jpeg_has_four_scaled_panels` hit the 600 s
  timeout: image processing in an interpreter, no `unsafe` in its path. Not a
  fault.
- **No test produced a Miri report in `unsafe` production code.** Every
  unsupported test stopped at a foreign function or syscall that Miri does
  not model, before it reached the interesting block.

What Miri therefore did **not** check (blocks that touch the kernel or
the libc calls above): the real V4L2 `ioctl` of rows 1–4, 6, 9, 11–12, 14–15,
18, 20–21, 23 and of every M2M `Encoder` ioctl (`query_cap`, `get_ctrl`,
`set_ctrl`, `set_frame_rate`, `encoder_cmd`, `set_mplane_format`,
`Encoder::request`, `map`, `queue_capture`, `stream_on`, `reclaim_output`),
`mmap`, `munmap` and `from_raw_parts` of rows 13, 19, 22 and of
`Encoder::map` (the anonymous-`mmap` stand-in of
`next_frame_fails_before_calling_the_closure_and_drop_unmaps` stopped at
the `poll` before `from_raw_parts`), `Encoder::open` (the O_NONBLOCK `open`
of every `m2m` open test), `statvfs` in `record_preflight`, `recordings` and
`record/mod.rs`, the `signal` of `src/libcamera.rs:1395`, the process
spawn paths (`libcamera`, `rpicam_vid`, `record_cleanup`) and the `kill`
of `wpa.rs`. What it did check: the `zeroed::<T>()` calls of the tests
and `new_buffer` (rows 3, 5, 8, 16 and the M2M `zeroed` rows), the pure
`m2m` computation, and the bad-fd `xioctl` path. The tip run did reach the
`xioctl` unsafe block with fd -1 (`xioctl_reports_the_os_error_of_a_closed_descriptor`).
Those blocks stay covered by the reading in §1, the layouts in §2 and ASan (§3.2).

A cheap way to extend Miri's reach (not a fault, no change made): a `cfg(miri)`
shim for `statvfs` in `record_preflight.rs`, `recordings.rs` and `record/mod.rs`
(owner #503 for the record files) and a shim for the process spawn in
`libcamera.rs` / `rpicam_vid.rs` (no open plan) would let Miri reach their
unsafe blocks. Test sketch: after adding the shim, `recordings::tests::unique_and_sortable`
must change from "unsupported operation: statvfs" to pass under
`cargo +nightly miri test --bin tailvision -- --exact recordings::tests::unique_and_sortable`.

### 3.2 AddressSanitizer (x86_64)

Command (the whole host suite, no filter; ASan is only available on the x86_64
host target and needs `-Zbuild-std`):

```
export RUSTUP_HOME=$CONNECTED_DEPS_DIR/rustup CARGO_TARGET_DIR=$TMPDIR/asan-target
RUSTFLAGS=-Zsanitizer=address RUSTDOCFLAGS=-Zsanitizer=address CARGO_BUILD_JOBS=4 \
  cargo +nightly test -Zbuild-std --target x86_64-unknown-linux-gnu --bin tailvision
```

Result at `f32f8bb`: **823 passed, 0 failed, 4 ignored** (827 tests, 771 s run
time, ~15 min with the build), then exit 1 because **LeakSanitizer reported
1151 bytes in 23 allocations** (13 direct leaks plus indirect ones). There was
no `ERROR: AddressSanitizer` report (no heap or stack overflow, no
use-after-free, no double free). The leaks were symbolized with `nm -C -n` on
the test binary: all 13 direct leaks are in `led::Led::find_in`, reached from
`led::tests::*` that call `std::mem::forget(led)` on purpose to simulate
`kill -9` (as at `b1dd22d`). This is not a fault and has nothing to do with
`unsafe`. To make an ASan run exit 0, set `ASAN_OPTIONS=detect_leaks=0`
(owner if anyone wants it: #513, `src/led.rs`).

This run makes the real `open` / `ioctl` on non-V4L2 files, the real `fork`
with the `pre_exec` closure, `kill`, `statvfs`, `pipe2`/`socketpair` spawns and
the PDEATHSIG test, i.e. the 116 tests Miri could not run. The previous
audit's `rpicam` failure (`record_rpicam_analysis_route`, expected
`camera: 30.00 fps`) does not occur at this tip: the whole suite passes.

Not covered by ASan either: a real `mmap`, `from_raw_parts` over a driver
buffer and `munmap` of a V4L2 device (rows 13, 19, 22 and `Encoder::map`).
The host has no V4L2 device and no test fakes one (the anonymous-`mmap`
stand-in of `next_frame_fails_before_calling_the_closure_and_drop_unmaps` does run
under ASan and passes, but it is a private anonymous mapping, not a driver
mapping). That needs a board and stays open.

### 3.2a Findings of the tip runs

#### M1. Two `v4l2::tests` read struct padding as bytes, which is Undefined Behavior

Owner: **#495 / #472 / #503** (`src/v4l2.rs`; test code only).

`bytes_of` (`src/v4l2.rs:667`, SAFETY comment at 668–669, the `unsafe` at 670) views a
`zeroed::<T>()` value as `&[u8]` and claims "padding is initialised".
In Rust's abstract machine, bytes that are padding in `T` are not
initialised by a typed value (a `zeroed()` result is fully zero only until
the first typed copy). Miri reports it twice:
`v4l2::tests::capture_format_sets_only_type_size_and_pixel_format`
(`src/v4l2.rs:1021`, `Format` padding at bytes 4..8, between `typ` and the
8-aligned union on riscv64/x86_64) and
`v4l2::tests::new_buffer_sets_three_fields_and_leaves_every_other_byte_zero`
(`src/v4l2.rs:1086`, `Buffer` padding at 0x14..0x18, between `field` and
`timestamp`). Both pass natively and under ASan, because the bytes are zero
at runtime. No production code reads padding: the ioctl path passes the whole
struct by pointer and the kernel never reads padding bytes it was not
promised. The finding is therefore a test soundness issue and a stale
SAFETY comment, not a runtime fault; on arm32 `Format` has no padding there.

Test (these two already fail): `MIRIFLAGS=-Zmiri-disable-isolation cargo +nightly miri test --bin tailvision -- --exact v4l2::tests::capture_format_sets_only_type_size_and_pixel_format`.
Fix sketch for the owner: build the value with
`MaybeUninit::<T>::zeroed()` and `ptr::write_bytes(p as *mut u8, 0, size_of::<T>())`
before `assume_init`, or compare only the non-padding field ranges (the
first test already lists them), and correct the SAFETY comment; the same
test then passes under Miri.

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

Owners: `src/v4l2.rs` is being changed by open plans **#495 / #472 / #503**
(V2b). `src/netmgr/wpa.rs` (W1) and `src/record_cleanup.rs` (R1) have **no
open plan: new plan needed**. V1 is an unproven kernel invariant, not a code
fault. L1, V2 and V3 are fixed at the tip. The sketches are not in the
repository.

### V1. arm32 buffer ioctls rely on the kernel's time32 compat path

- **Status at `5114cd2`: unchanged and wider.** The M2M `Encoder` builds its `Buffer` with the same `timestamp: [c_long; 2]`, so it relies on the same compat path (`src/v4l2.rs:1982`, `2169`, `2277`). Not re-measured.

- Severity: medium (unproven invariant). If the board kernel lacks it,
  the arm camera path is dead: every QUERYBUF/QBUF/DQBUF fails with ENOTTY.
- Where: `src/v4l2.rs:161-163` (`timestamp: [libc::c_long; 2]`), and
  `src/v4l2.rs:197-199` (`VIDIOC_QUERYBUF/QBUF/DQBUF` from
  `size_of::<Buffer>()` = 68).
- Owner: **no plan owns the fix; it is an unproven kernel invariant.** The
  `src/v4l2.rs` side (#495 / #472 / #503) only has the layout pin below. The kernel-config check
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

- **Status at the tip: FIXED (closed).** `die_with_parent_of` (`src/libcamera.rs:152`) now calls `signal(SIGTERM, SIG_DFL)` before `raise(SIGTERM)`, and `tests::orphan_check_kills_the_child_even_when_sigterm_is_handled` (line 1389) covers it. Fixed by commit `1d5bcdb` ("libcamera: restore default SIGTERM in the PDEATHSIG orphan check"). The text below is the `b1dd22d` finding, kept for the record.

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
- Test sketch (historical: the seam and the test now exist, see the status
  line; the sketch failed at `b1dd22d`):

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
- Test sketch (compiles at the tip and fails today: the fake `sleep` is
  signalled and removed). `pid_of`/`stop_pidfile` now take a `Sys`, so the
  test uses the `Fake` of the `tests` module; no seam is needed. A fix would
  check the command line of the pid (`Sys::processes` already returns it)
  against the expected daemon, or use a pidfd from our own spawn:

  ```rust
  // src/netmgr/wpa.rs, inside `mod tests` (uses Fake, HOSTAPD_PID)
  #[tokio::test]
  async fn stop_pidfile_leaves_an_unrelated_process_alone() {
      let fake = Fake::new();
      // A live process that is not hostapd, as after pid reuse.
      let other = fake.spawn(&["sleep", "30"], Some(&fake.path(HOSTAPD_PID)), None);
      assert!(pid_of(&fake, HOSTAPD_PID).is_none(), "sleep is not hostapd");
      stop_pidfile(&fake, HOSTAPD_PID).await;
      assert!(fake.alive(other), "unrelated process was signalled");
  }
  ```

  (Both asserts fail today; checked by running it in a scratch copy of the
  tip. The fix may pass the expected daemon name to `pid_of`; then the
  test needs only the extra argument.)

### V2. A DQBUF index out of range panics in the capture path

- **Status at the tip: FIXED (closed).** Fixed by commit `94235eb` ("v4l2: reject a dequeued buffer index we never mapped instead of panicking"). `frame_span` (`src/v4l2.rs:435`) returns `Err(InvalidData)`, `next_frame` re-queues the buffer, and `frame_span_rejects_an_unmapped_buffer_index_and_clamps_bytesused` (line 1223) covers it. The new `Encoder` does the same with `packet_span`. The `BUF_FLAG_ERROR` flag is passed to the callback as `Packet::corrupt` for the encoder; the capture `Stream` still ignores it: that remainder is **V2b** (below). The text below is the `b1dd22d` finding.

- Severity: low. **No memory unsafety**: `self.maps[buf.index as usize]`
  is a bounds-checked Vec index, so a buggy or hostile driver gets a
  panic, not an out-of-bounds read. But the panic loses the dequeued
  buffer (it is never re-queued), and in the server it kills the capture
  task instead of returning an `io::Error`. `buf.flags & V4L2_BUF_FLAG_ERROR`
  is not checked either: a frame the driver marked corrupt is handed to `f`
  (that is still within the mapping, `used <= len`).
- Where: `src/v4l2.rs:409`.
- Owner: #495 / #472 / #503 (src/v4l2.rs).
- Test sketch (historical: `frame_span` is the seam and its test is in the tree; the sketch failed at `b1dd22d`):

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

### V2b. The capture `Stream` ignores `V4L2_BUF_FLAG_ERROR`

- Severity: low. **No memory unsafety**: the slice is still clamped to the mapping by `frame_span`. A frame the driver marked corrupt is handed to the callback as if good (`Stream::next_frame`, `src/v4l2.rs:507` region); the encoder already reports it as `Packet::corrupt`.
- Where: `src/v4l2.rs`, `Stream::next_frame` (the `frame_span` call after `VIDIOC_DQBUF`).
- Owner: #495 / #472 / #503 (src/v4l2.rs).
- Test sketch (compiled in a scratch copy with the seam stubbed in; it does not compile today because `frame_is_corrupt` does not exist, and `next_frame` must call it). A pure function is used on purpose: overriding `ioctl` with `#[unsafe(no_mangle)]` would apply to the whole bin test binary.

  ```rust
  // Seam, next to frame_span:
  fn frame_is_corrupt(flags: u32) -> bool { flags & 0x40 != 0 } // V4L2_BUF_FLAG_ERROR

  // src/v4l2.rs, inside `mod tests`
  #[test]
  fn a_dequeued_buffer_flagged_error_is_not_handed_to_the_caller() {
      const V4L2_BUF_FLAG_ERROR: u32 = 0x40;
      assert!(frame_is_corrupt(V4L2_BUF_FLAG_ERROR));
      assert!(frame_is_corrupt(V4L2_BUF_FLAG_ERROR | 0x8));
      assert!(!frame_is_corrupt(0));
  }
  ```

### V3. The 32-bit layout is only checked by size, and only in the cross build

- **Status at the tip: FIXED (closed).** Fixed by commit `0baa631` ("v4l2: 18 host tests over fakes and fixtures, seams for the pure logic"). The const block at `src/v4l2.rs:187-202` asserts the offsets of `Buffer::{timestamp, timecode, sequence, memory, m, length, request_fd}`, `Format::fmt`, `FrmSizeEnum::{typ, size, reserved}`, `FmtDesc::{description, pixelformat}` and `RequestBuffers::flags`, with the lp64/ilp32 split, so both release cross builds check them; the `tests` module adds more (line 735 on). Every field the sketch below asked for is now asserted. The sketch is kept as the `b1dd22d` record.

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

### R1. `record_cleanup` casts a `u32` pid to `i32` and can signal our own process group

- Severity: low (the pids come from `/proc`, so the bad values cannot appear today). **No memory unsafety.** `kill(pid as i32, ...)` with `pid = 0` signals the caller's whole process group, and a pid above `i32::MAX` wraps to a negative number, which `kill` takes as a process group. `alive(0)` is also true (`/proc/0` does not exist, so it falls through to `kill(0, 0) == 0`). So a hand-built `Orphan { pid: 0 }` makes `kill()` send SIGTERM, and 5 s later SIGKILL, to tailvision itself and its children.
- Where: `src/record_cleanup.rs:150` (`alive`), `166` and `201` (`kill`). The same shape does not occur in `src/netmgr/wpa.rs`, which guards with `pid > 0` (line 185).
- Owner: `src/record_cleanup.rs`, **no open plan: new plan needed**.
- Test sketch (compiles at the tip, no seam needed, and fails today: `alive(0)` is true and `alive(u32::MAX)` probes `kill(-1, 0)`). It only probes with signal 0 and never sends a real signal, so it is safe to run. Do not test `kill()` with `pid: 0`: that would signal the test process group.

  ```rust
  // src/record_cleanup.rs, inside `mod tests`
  #[test]
  fn pids_that_are_not_a_single_process_are_never_probed() {
      assert!(!alive(0), "pid 0 would probe our own process group");
      assert!(!alive(u32::MAX), "u32::MAX wraps to -1: every process");
      assert!(!alive(i32::MAX as u32 + 1));
  }
  ```

  (Checked by running it in a scratch copy of the tip. A fix such as a
  `signal_target(pid) -> Option<pid_t>` that is `None` outside
  `1..=i32::MAX`, used by `alive` and both `kill` calls, passes it.)

### V4 / V5. Notes (no fault)

Line numbers in V4 and V5 below are those of `b1dd22d`; at `5114cd2` `xioctl` is at `src/v4l2.rs:228` and the mappings are at `src/v4l2.rs:396` and `1985`.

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

The refresh (`unsafe-audit-refresh`) changes this file only; the figures below are from the original `unsafe-audit` run, and the refresh's own gate results are listed at the end of this section. The original change is this file only (`git diff --name-only` shows only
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

Refresh gate at `9df774f` (doc-only change, run with the same five
commands): fmt clean, clippy clean, `cargo test` all binaries ok (694 passed /
4 ignored in the main lib suite, 713 passed / 6 ignored in the bin suite, 0
failed anywhere), both release cross builds finished.

Refresh gate at `5114cd2` (doc-only change): `cargo fmt --check` clean, `cargo clippy --all-targets -- -D warnings` clean, `cargo test` every binary ok with 0 failed, `cargo build --release` for `arm-unknown-linux-musleabihf` and `riscv64gc-unknown-linux-musl` both finished.

## 6. Did not run

- Miri and the ASan build were re-run at the tip `f32f8bb` (§3). What they
  did not reach: the V4L2 ioctls on a real device, `mmap` / `from_raw_parts` /
  `munmap` of a driver buffer, `Encoder::open` and `Encoder::map` (Miri does
  not model them and the host has no V4L2 device), and, under Miri only, the
  `statvfs`, `signal`, `kill` and process-spawn blocks (§3.1). The tests of
  `src/bin/fake_cvi_still.rs` were not run under Miri.

- Anything on a board: no Pi Zero, no LicheeRV Nano, no camera, no
  hostapd/wpa_supplicant. Board checks wait for tailvision-02 to come back,
  and the Pi swap waits for root on the Pi unit (docs/pi-board-check.md §6).
- The kernel side of V1: `CONFIG_COMPAT_32BIT_TIME` was not read from either
  board kernel or from the image's kernel config.
- A C-compiled arm32 `v4l2_buffer`: there is no arm cross sysroot here.
  Its arm32 layout comes from structs transcribed from the UAPI and
  compiled by rustc for the arm target (§2.1 item 3). The other structs
  were compiled with `gcc -m32` against the header at the tip (§2.4).
- Miri with isolation enabled at the tip (only `-Zmiri-disable-isolation` was run), and
  Miri for any test that spawns processes, calls `kill`, `statvfs` or `signal`, or
  issues V4L2 ioctls (§3.1). Miri has no model for V4L2 ioctls, `mmap` of
  a device, `fork`/`pre_exec`, or `kill`.
- ASan over `mmap`/`from_raw_parts`/`munmap` (rows 13, 19, 22): no V4L2
  device on the host, and no test fakes one.
- ASan on the cross targets: only x86_64-unknown-linux-gnu was built
  with `-Zsanitizer=address`. The sanitizer is not supported on the musl
  targets.
- qemu user-mode runs of the 32-bit test branches: qemu is not in this
  machine's dependency cache. docs/host-audit.md §2 used it on another
  machine.
