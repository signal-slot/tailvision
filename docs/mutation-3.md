<!-- SPDX-License-Identifier: MIT -->

# Mutation testing 3: `src/gadget.rs`, `src/libcamera.rs`, `src/web.rs`, `src/tailscale.rs` and `src/capture.rs`

Plan #600. These five files had mutation gaps that no open plan owned: their
earlier owner plans (#520, #501, #537, #495) are closed. Style follows
[mutation-2.md](mutation-2.md).

**Nothing in this file ran on a board.** Every number is a host result
(x86_64 Linux, no device). The boards were reserved by other plans: `tailvision-01`
and `tailvision-02`, the M5Stack and `rt1170-01-tailvision` by #596, #597 and #472.
The dummy_udc qemu harness of [hid-gadget-emulation.md](hid-gadget-emulation.md) was not used either.

The numbers are copied from the "Re-measured ... (plan #600)" sections that
each item wrote in `docs/mutants/`; this report did not run cargo-mutants again.
Where those sections say how a number was measured, that is repeated here.

## 1. Method

- cargo-mutants **27.1.0** (`$CONNECTED_DEPS_DIR/cm/bin/cargo-mutants`).
- Host: x86_64 Linux, 8 cores, 7 to 8 GB RAM, rustc 1.100.1. No board.
- No `CARGO_TARGET_DIR` was shared between `-j` jobs (cargo-mutants' own scratch copy per job).
- Tests were scoped to the file's module with `-- --bin tailvision <mod>::`, so
  `tests/lichee_init.rs` (which gives false catches under `-j>1`) never ran.
- "Before" is b1dd22d (the first measurement, in the original `docs/mutants/` sections) and,
  where the file has grown since, also the tip as it was before the new tests (80c7f79 and
  similar). "After" is the tip with the plan's tests.

| file | command (from the repository root) |
|---|---|
| `src/gadget.rs` | `CARGO_PROFILE_DEV_DEBUG=0 cargo-mutants mutants --file src/gadget.rs -j4 --timeout 120 -C --bin=tailvision -- --bin tailvision gadget::` (the before run was finished with `--iterate`, the after run was `--shard 0/2` and `--shard 1/2`) |
| `src/libcamera.rs` | `CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 cargo mutants --file src/libcamera.rs -j2 --timeout 120 --build-timeout 1200 -- --bin tailvision libcamera::` (80c7f79 and 67ab865); the 2a2d5fa and final runs used `-j2`/`-j3 -C --bin=tailvision --timeout 120 --build-timeout 1200 -- libcamera::` |
| `src/web.rs` | `cargo mutants --file src/web.rs -j3 --timeout 300 -- --bin tailvision web::` |
| `src/tailscale.rs` | `cargo mutants --file src/tailscale.rs -j3 --timeout 120 -- --bin tailvision tailscale::` (the `Login` mutants, `--re 'tailscale.rs:3[0-9][0-9]:'`, were run separately; the after run at `-j1`) |
| `src/capture.rs` | `cargo mutants --file src/capture.rs -j2 --timeout 120 -- --bin tailvision capture::` |

Run-time notes that matter for reading the numbers:

- gadget: `-C --bin=tailvision` (build the binary only, not the 93 integration-test
  targets) and `CARGO_PROFILE_DEV_DEBUG=0` cut the time per mutant about 2.5 times. Runs over 2 hours need `--shard` or `--iterate`.
- libcamera: `-j4` was IO-bound on this machine, so `-j2` (later `-j3`) was used with no debuginfo and no incremental cache. These change build artefacts only, not the outcome of any test. The final run took about 23 min at `-j3`; it was done twice on the final tree with the same totals and survivors.
- Use `--timeout 120` when two or more jobs build at once: the 20 s auto timeout gives false timeouts then (re-measure of `src/tailscale.rs`, `-j2`).
- tailscale: `-j3` can run the 7 GB machine out of memory while linking; cargo-mutants then
  reports the mutant "unviable" with `SIGKILL` in its log. One such mutant (`read_line_capped` `+ -> -`) was re-run at `-j1` and is counted as caught.

## 2. Results

Columns: generated, caught, missed, timeout, unviable. A timeout is a mutant whose
test run hangs, so it is detected. Score = caught / (caught + missed), with timeouts counted
as caught where the item did so; the rule is stated for each file.

| file | run | generated | caught | missed | timeout | unviable | score |
|---|---|---:|---:|---:|---:|---:|---:|
| `src/gadget.rs` | b1dd22d | 200 | 64 | 131 | 0 | 5 | 33 % |
| | 80c7f79, before | 262 | 211 | 37 | 3 | 11 | 85 % |
| | after (d3458da) | 266 | 229 | 23 | 3 | 11 | 91 % |
| | **after, whole file at the tip (measure-gadget-s0 + s1, `--shard 0/2` and `1/2`, `-j2`)** | **274** | **245** | **14** | **3** | **12** | **94 %** (245 / 259) |
| `src/libcamera.rs` | b1dd22d | 133 | 69 | 49 | 1 | 14 | 58 % (70 / 119) |
| | 80c7f79, before | 161 | 69 | 68 | 2 | 22 | 51 % (71 / 139) |
| | 67ab865, after mut-libcamera | 161 | 101 | 36 | 2 | 22 | 74 % (103 / 139) |
| | 2a2d5fa (with #604's 31a72c8 tests) | 161 | 125 | 11 | 3 | 22 | 92 % (128 / 139) |
| | after (7294875, final), plan #600 runs | 161 | 126 | 10 | 3 | 22 | 93 % (129 / 139) |
| | **same tree, re-measured (libcamera-count-reconcile, `-j3`)** | **161** | **123** | **9** | **5** | **24** | **93 %** (128 / 137) |
| `src/web.rs` | b1dd22d | 78 | 38 | 16 | 0 | 24 | 70 % |
| | 839907c, before | 199 | 142 | 25 | 2 | 30 | 85 % (144 / 169) |
| | **after** | **199** | **165** | **2** | **2** | **30** | **99 %** (167 / 169) |
| `src/tailscale.rs` | b1dd22d | 41 | 17 | 23 | 0 | 1 | 43 % |
| | 41bfa94, before | 70 | 43 | 22 | 2 | 3 | 66 % (45 / 67) |
| | after, at 41bfa94 (before `Login::cancel` existed) | 71 | 67 | 1 | 0 | 3 | 99 % |
| | **after, whole file at the integration tip (re-measure 2026-12, verify-c3-tailscale: `cargo-mutants mutants --file src/tailscale.rs -j2 --timeout 120 -- --bin tailvision tailscale::`)** | **74** | **70-71** | **0-1** | **0** | **3** | **99-100 %** (run A: 71 caught, 0 missed; run B: 70 caught, 1 missed; the only difference is `is_peer` `<` to `<=`, equivalent, section 3.4) |
| | 23b116d, `--re 'Login::cancel'` only, before | 2 | 0 | 2 | 0 | 0 | 0 % |
| | **23b116d, `--re 'Login::cancel'` only, after** | **2** | **2** | **0** | **0** | **0** | **100 %** |
| `src/capture.rs` | b1dd22d | n/r | n/r | 15 | 0 | n/r | n/r |
| | 80c7f79, before | 69 | 51 | 13 | 0 | 5 | 80 % |
| | **after** | **69** | **52** | **12** | **0** | **5** | **81 %** |

Notes on the table:

- **gadget.** The score is `caught / (caught + missed)`. Timeouts (3) are not in the score. At d3458da the 23 survivors were 21 device-only and 2 equivalent. The tip row is the sum of two shard runs (shard 0/2: 137 generated, 116 caught, 14 missed, 0 timeout, 7 unviable; shard 1/2: 137, 129, 0, 3, 5), with later seams (`load_udc_with`, `console_login`, `first_udc`, `rdev_matches`) that catch 9 of those 23, so 14 survive: 2 equivalent and 12 device-only (6 of them log-only). No real host gap is left. The extra mutants come from splitting `mac_pair` into `mac_pair_from` and from those seams. Measured on the host only; nothing ran on a board.
- **libcamera.** The tip has 28 more mutants than b1dd22d (code added since: `stream_limit`, `term_grace`, `stream_camera`, `STREAM_STDERR_KEEP`, plus 8 more unviable ones). Score here counts timeouts as caught. All 33 gaps of b1dd22d are caught. The final numbers are from the section "Final run after mut-libcamera-stream" of `docs/mutants/libcamera.md`; the 67ab865 numbers were re-run there and match. The 10 survivors are all equivalent (3 `sweep_meta` log gates, 3 unmeasurable clock boundaries, 4 log-only `run_locked` branches); none is device-only and none is open (section 3.2). Of the 26 mutants caught after 67ab865, 25 are caught by tests of commit 31a72c8 (plan #604, tests only) and 1 by mut-libcamera-stream's test (7294875).
- **web.** A re-measurement at the tip with cargo-mutants 27.1.0 found 30 unviable mutants, not the 32 first recorded; generated is the sum of the four classes (199, was 201). Score is unchanged, as unviable mutants are not in it. (`docs/mutants/web.md` still says 201 and 32; it is outside this item.) The b1dd22d run was the whole `cargo test`; the tip runs are scoped to `web::`. The two timeouts are `inline_scripts` `+ -> -` and `+ -> *`, which loop forever.
- **tailscale.** The b1dd22d row is the `src/tailscale.rs` line of `board-tailscale.md`: 41 / 17 / 23 / 1 unviable (the "flake correction" there moves the totals of both files together; see that file). The before run at 41bfa94 includes two timeouts in `read_line_capped` (`+ -> *`, `+ -> -`) and the 22 missed are matched by function in section 3.4. The after run has one more mutant than before (`cli -> Command with Default::default()`, unviable). `Login::cancel` came later (422c918, after 41bfa94), so neither 41bfa94 run has its two mutants; the plan's acceptance run at a later tip found both missed. They were re-tested alone at 23b116d (the two 23b116d rows) and are caught now (section 3.4). The 74-mutant tip row is one whole-file run at the integration tip (re-measure 2026-12, verify-c3-tailscale): run A (verify-c3-tailscale): 74 generated, 71 caught, 0 missed, 0 timeout, 3 unviable; run B (tailscale-is-peer-check): 74 generated, 70 caught, 1 missed (the `is_peer` `<` to `<=` boundary), 0 timeout, 3 unviable. Both runs are recorded; the mutant is equivalent, so neither is a real gap (section 3.4). It supersedes the earlier derived row (71-mutant run plus the three later mutants measured alone: the two 23b116d rows; the 17-mutant `--re 'start_with'` run in `docs/mutants/board-tailscale.md`, 0e436e1: 1 missed before, 0 after), which had expected `is_peer` `<` to `<=` to survive as equivalent. The whole-file re-measure reported it caught, but three single-mutant re-runs (tailscale-is-peer-check) all missed it, so the catch was a flake and the mutant is equivalent again (section 3.4). Totals: 70-71 caught / 0-1 missed. The counts are from that re-measure's report; this item did not re-run it.
- **capture.** The b1dd22d report covers `capture.rs` and `v4l2.rs` together (118 mutants: 71 caught, 38 missed, 9 unviable). It lists 15 survivors in `capture.rs` (2 gaps, 1 equivalent, 12 not host-testable). Per-file generated and caught counts were not recorded at that time. Both capture.rs rows beyond that are from the plan's item. `v4l2.rs` was not touched.

Not part of plan #600: later items re-measured `gadget.rs` and `capture.rs` on newer tips, with more seams.
`docs/mutants/gadget.md` ("Re-measured 2026-12-25") records 16 missed and 3 timeouts
after its own seams (`first_udc`, `rdev_matches`, `console_login`). `docs/mutants/capture-v4l2.md`
("Re-measured at 9b2e5fc", plan #604) extracts five pure helpers from `take_shot` and
`open_camera` and records 81 / 72 / 3 missed / 0 / 6 for `capture.rs`. Those are later and do not change the plan #600 numbers above, but they supersede the verdicts for the same survivors; both are marked in section 3.

## 3. Verdict for every survivor

Verdicts: **caught** (a new test kills it; the test fails first), **equivalent** (no input
can change observable behaviour, with the reason) and **device-only** (needs a board, a UDC or a V4L2 device; with the reason).
Survivors are matched by function because the lines moved. Line numbers are from the
measuring commit named in each heading.

### 3.1 `src/gadget.rs` (14 survivors at the tip, 23 at d3458da; 37 before)

The 14 that were missed at 80c7f79 and caught at d3458da (G1 to G6 and the code added since b1dd22d):

| function | mutation | verdict | caught by |
|---|---|---|---|
| `unbind` | replace with `Ok(())` | caught (G1) | `unbind_writes_a_newline_to_udc` |
| `mac_pair` | `^=` to `&=`, `^=` to `\|=` | caught (G2) | `mac_pair_is_fnv1a_of_the_trimmed_id` |
| `rmdir` | NotFound guard to `false` | caught (G4) | `rmdir_of_a_missing_directory_is_ok` |
| `rmdir` | `p.is_dir()` guard to `true` | caught (G5) | `rmdir_of_a_file_is_an_error_and_keeps_it` (a symlink; a plain file does not catch it) |
| `is_complete` | replace with `false` | caught (G6) | `complete_unbound_gadget_is_kept_not_rebuilt` |
| `configure` | second `&&` to `\|\|` | caught (G6) | same |
| `hidg_node` | replace with `Ok(Default::default())`; delete `!` in the name filter | caught | `hidg_node_without_a_dev_file_is_an_error`, `hidg_node_only_considers_hidg_nodes` |
| `Gadget::key_report` | `\|\|` to `&&` | caught | `held_state_follows_the_written_reports` |
| `send_within` | `<` to `>` | caught | `hid_write_waits_for_a_host_that_reads_late` |
| `write_report` | Interrupted guard to `false`; WouldBlock guard to `true`; `!=` to `==` | caught | `interrupted_write_is_retried_at_once`, `other_write_errors_fail_at_once`, `failed_pollout_wait_is_an_error`, `interrupted_pollout_wait_is_retried` |

G3, G7, G8 and G9 of b1dd22d were already caught at 80c7f79 by tests written after b1dd22d
(`hidg_node_tests.rs`, `sequence_tests.rs`, `hid_tests.rs`).

The 23 that remained at d3458da, with the tip outcome in each row (the tip has 14 survivors: 2 + 3 + 4 + 1 + 1 + 2 + 1 = 14, marked "tip: survives"):

| function | mutation (count) | verdict | reason |
|---|---|---|---|
| `dev_major_minor` | `\|` to `^`, major and minor (2) | **equivalent**, tip: survives | the OR-ed operands occupy disjoint bits (`(rdev >> 8) & 0xfff` and `(rdev >> 32) & !0xfff`; `rdev & 0xff` and `(rdev >> 12) & 0xffff_ff00`), so `\|` and `^` give the same value |
| `load_udc` | replace with `None`, `Some("")`, `Some("xyzzy")` (3) | device-only (D2), tip: survives | the wrapper passes `board::current()`, `/sys/class/udc`, `/sys/.../OTG_ROLE` and `modprobe dwc2`; needs a UDC |
| `load_udc_with` (new seam) | `==` to `!=` (board check); `!=` to `==` (OTG role) (2) | caught at the tip | the seam takes the board, the role file, the UDC lookup and `modprobe` as parameters, so a host test drives both |
| `load_udc_with` | delete `!`, guard to `true`, guard to `false`, delete `Err` arm (4) | device-only, log-only (D1), tip: survives | only decides whether a `modprobe` failure is logged (`tracing::warn!`); the return value is the same |
| `udc_name` | replace with `None`, `Some("")`, `Some("xyzzy")` (3) | device-only (D2) | reads the fixed `/sys/class/udc` (tip: the `first_udc(dir)` seam catches the last two; `None` survives, device-only) |
| `hidg_node` | `==` to `!=` (major), `&&` to `\|\|`, `==` to `!=` (minor) (3) | device-only (D3), tip: caught | the comparison is reached only for a `/dev/hidg*` character device; the `rdev_matches` seam takes it out of `hidg_node` and tests it on numbers |
| `start_console_login` | replace with `()` (1) | device-only (D4), tip: survives | waits for `/dev/ttyGS0`, runs `systemctl`; effects are logs and a process |
| `console_login` (was `start_console_login`) | delete `!` (twice) (2) | caught at the tip | the seam takes the tty, tries, delay, `systemctl` and the PATH check |
| `console_login` (was `start_console_login`) | guard to `true`, guard to `false` (2) | device-only, log-only (D1), tip: survives | both arms only choose a log line |
| `Gadget::setup` | replace with `Ok(None)` (1) | device-only (D5), tip: survives | on a host without a UDC, `setup` already returns `Ok(None)` (after `modprobe dwc2`, which a test must not run) |

The tip's three timeouts (all in shard 1/2) are detected, not survivors: `Gadget::swipe` `/` to `*` (the mutant sleeps `duration * steps`), and `write_report` Interrupted guard to `true` and `==` to `!=` (an EAGAIN is retried forever).

The seams now exist in `src/gadget.rs`, so the older "needs a production seam" claim no longer holds. `first_udc(dir)` (used by `udc_name`) lets host tests reach the `udc_name` `Some("")` and `Some("xyzzy")` mutants. `rdev_matches(is_char, rdev, major, minor)` lets them reach the three `hidg_node` comparison mutants. `load_udc_with` (which takes the `OTG_ROLE` path as a parameter) and `console_login` let them reach the board check, the OTG role check and the `!` deletions. Still needing a device or the dummy_udc qemu run: `udc_name` `None` and `load_udc` (D2), `start_console_login` (D4), `Gadget::setup` `Ok(None)` (D5), and the log-only `load_udc_with` and `console_login` branches (D1). Measured on the host only; nothing ran on a board.

### 3.2 `src/libcamera.rs` (10 survivors after; 68 at 80c7f79)

Source: `docs/mutants/libcamera.md`, sections "Re-measured at 80c7f79", "Re-measured at
2a2d5fa" and "Final run after mut-libcamera-stream". Line numbers are those of the final
tree (7294875); production code in `src/libcamera.rs` is the same at 67ab865, 2a2d5fa and
7294875, so they match across the three runs.

**The 33 gaps of b1dd22d: all caught** (commit 67ab865):

| function | b1dd22d # | verdict | caught by (`libcamera::tests::`) |
|---|---|---|---|
| `still`, `set_still` | 1 to 3 | caught | `still_program_and_hang_limit_globals` (runs a child test binary with `TAILVISION_LIBCAMERA_GLOBALS_CHILD=1`, because `STILL` is a process-wide `OnceLock`) |
| `on_path` | 4 to 9 | caught | `on_path_takes_executable_files_only` (absolute paths, so `PATH` is never changed) |
| `set_hang_limit`, `hang_limit`, `hang_deadline` | 10 to 12 | caught | `still_program_and_hang_limit_globals` |
| `CameraLock::is_empty`, capture lock and settle (`lock`/`settle` guard) | 13 to 17 | caught | `locked_capture_sends_the_lock_and_the_short_settle`, `an_empty_lock_captures_as_if_there_were_none` |
| crop check (`>`, `&&`) | 18 to 20 | caught | `zero_sized_crops_are_rejected` |
| JPEG guard | 21 to 23 | caught | `jpeg_guard_takes_any_soi_of_four_bytes_or_more_and_nothing_else` |
| `jpeg_size` | 24 to 26, 28 to 33 | caught | `jpeg_size_walks_synthetic_markers` |
| `jpeg_size` `i += 1` to `i *= 1` | 27 | caught by timeout | the cursor never moves, so the walk hangs; no fixture can catch it by assertion |

**The 36 survivors at 67ab865: 26 caught, 10 equivalent.** The earlier version of this
section named only 30 of the 36 and counted 23 open gaps. The 2a2d5fa re-run named the other
6 (`STREAM_STDERR_KEEP` 424:38 `*` to `/`; `stream_camera` 479:18 `==` to `!=`, 483:27 `>` to
`<`, 483:31 `*` to `/`, 498:20 delete `!`, 528:39 `&&` to `||`). They were missed in the
`libcamera::` scope although `record::tests`/`rpicam_vid::tests` catch them. The true split
of the 36 was 7 equivalent, 4 log-only, 19 listed gaps and these 6 (the earlier "9 equivalent,
23 gaps" did not add up). The 26 caught mutants:

| mutant | function | verdict | caught by (`libcamera::tests::`) |
|---|---|---|---|
| 371:5 to `None` | `probe` | caught (31a72c8) | `probe_describe_calibrate_through_the_still_program` (child: `probe_in_a_child_process`) |
| 379:8 delete `!` | `probe` | caught (31a72c8) | same (a successful `--list-cameras` gives `None`) |
| 379:30 `\|\|` to `&&` | `probe` | caught (31a72c8) | same (the failing and the "No cameras available" modes give `Some`) |
| 407:5 to `String::new()`, `"xyzzy"` (2) | `describe` | caught (31a72c8) | same (`describe()` must return the fake's `--list-cameras` text) |
| 654:9 delete `lock:` | `calibrate` | caught (31a72c8) | same (`--shutter` sent) |
| 655:9 delete `settle:` | `calibrate` | caught (31a72c8) | same (`--timeout 1` in place of `1500`) |
| 429:5 to `None`, `Some(Default::default())` (2) | `stream_limit` | caught (31a72c8) | same (`stream_limit(30 s) == Some(55 s)`) |
| 429:30, 429:47 `+` to `-` (2) | `stream_limit` | caught (31a72c8) | same |
| 434:5 to `Default::default()` | `term_grace` | caught (31a72c8) | `camera_programs_get_three_seconds_after_sigterm` |
| 424:38 `*` to `+`, `/` (2) | `STREAM_STDERR_KEEP` | caught (31a72c8) | `stream_keeps_stderr_below_the_cap_whole`, `stream_keeps_the_end_of_a_long_stderr` |
| 479:18 `==` to `!=` | `stream_camera` (stderr reader) | caught by timeout (31a72c8) | the reader stops after the first read and stderr blocks the program; the two stream stderr tests also fail |
| 483:27 `>` to `<`, `==` (2) | `stream_camera` (stderr trim) | caught (31a72c8) | `stream_keeps_the_end_of_a_long_stderr` (`<` also `…_below_the_cap_whole`) |
| 483:27 `>` to `>=` | `stream_camera` (stderr trim) | caught (7294875, mut-libcamera-stream) | `stream_keeps_a_stderr_of_exactly_twice_the_cap_whole`: a stderr of exactly 64 KiB cannot be trimmed before the last read, whatever the pipe's read sizes, so it must come back whole (65 536 bytes); the mutant trims it to 32 768. Earlier called equivalent; that verdict is withdrawn |
| 483:31 `*` to `+`, `/` (2) | `stream_camera` (stderr trim) | caught (31a72c8) | `stream_keeps_stderr_below_the_cap_whole` (`/` also `…_end_of_a_long_stderr`) |
| 484:41 `-` to `+`, `/` (2) | `stream_camera` (stderr trim) | caught (31a72c8) | `stream_keeps_the_end_of_a_long_stderr` |
| 498:20 delete `!` | `stream_camera` (watchdog) | caught (31a72c8) | `stream_keeps_stderr_below_the_cap_whole`, `stream_lets_the_program_exit_by_itself_after_the_stream_ends` |
| 528:31 `<` to `>`, `==` (2) | `stream_camera` (post-stream wait) | caught (31a72c8) | `stream_lets_the_program_exit_by_itself_after_the_stream_ends` |
| 528:39 `&&` to `\|\|` | `stream_camera` (post-stream wait) | caught (31a72c8) | same |

Failing first: the 67ab865 run, which lacks these tests, lists each of the 25 31a72c8
mutants as missed, and the 2a2d5fa run's per-mutant logs show the test `FAILED`. The
7294875 test was checked by hand with line 483 changed to `>=` (`left: 32768, right: 65536`)
and passed 20 times in a row on the real code. 31a72c8 is a plan #604 commit (tests only);
plan #600's items measured it and wrote the verdicts.

**The 10 survivors after (final run): all equivalent.**

| mutant | function | verdict | reason |
|---|---|---|---|
| 93:16 `>` to `==` | `sweep_meta` | equivalent | only gates a `tracing::info!`; the return value `removed` is unchanged |
| 93:16 `>` to `<` | `sweep_meta` | equivalent | same |
| 93:16 `>` to `>=` | `sweep_meta` | equivalent | same |
| 187:31 `<` to `<=` | `stop_child` | equivalent | moves the SIGTERM-to-SIGKILL boundary by at most one 50 ms poll; no real clock can measure `elapsed() == grace` exactly |
| 256:28 `&&` to `\|\|` | `run_locked` | equivalent (log only) | changes only when the "looks hung; left running" `tracing::warn!` fires, and the `warned` flag that only that warning reads; return value, child and timing are the same |
| 256:31 delete `!` | `run_locked` | equivalent (log only) | same |
| 256:39 `&&` to `\|\|` | `run_locked` | equivalent (log only) | same |
| 256:50 `>=` to `<` | `run_locked` | equivalent (log only) | same |
| 528:31 `<` to `<=` | `stream_camera` (post-stream wait) | equivalent | as 187:31, `elapsed() == grace` exactly cannot be measured; `grace = 0` does not help, because `elapsed()` is almost never exactly zero on a nanosecond clock |
| 576:25 `<` to `<=` | `describe_cached` | equivalent | `elapsed() == ttl` exactly cannot be measured with a real clock |

**Caught: every real gap. Device-only: none. Open: none. Unnamed: none.** The 11
device-only mutants of b1dd22d became log-only (4, the `run_locked` rows above) or
host-testable and caught (7, the `probe`/`describe`/`calibrate` rows), because the
child-process test works around the process-wide `STILL`. The three timeouts are
183:5 `stop_child` to `()`, 479:18 `==` to `!=` in `stream_camera` and 785:19 `+=` to `*=`
in `jpeg_size`; each makes a test hang, which counts as caught. The 22 unviable mutants are
the same in every run since 80c7f79 **when the build is not killed** (next paragraph).

**Re-measured by libcamera-count-reconcile** (cargo-mutants 27.1.0, `--file src/libcamera.rs -j3 -- --bin tailvision libcamera::`, tree 64838f7, 2 h, 7 GB host): 161 mutants, **123 caught, 5 timeouts, 9 missed, 24 unviable**. The earlier 126/3/10/22 and the verify run's 124/3/10/24 are the same tree measured under less load. The split is **unstable at the margin**; the counts that moved are:

- **Unviable 24 instead of 22:** `48:5` `still -> "xyzzy"` and `576:25` `<` to `==` (`describe_cached`). Both compile; the log of each shows no rustc error, only `signal: 9` while building the integration-test target `fuzz_regressions` (the host killed the compile with three jobs running), which cargo-mutants reports as "Unviable". In the stable runs both are caught. These are the two that account for 126/22 vs 124/24.
- **Timeouts 5 instead of 3:** `498:20` delete `!` and `528:39` `&&` to `||` (both `stream_camera`) hit the 42 s auto timeout under load. They are caught in the stable runs; a timeout counts as caught.
- **Missed 9 instead of 10:** `256:50` `>=` to `<` (`run_locked`) was "caught" by `locked_capture_sends_the_lock_and_the_short_settle` failing with `Text file busy (os error 26)` while exec-ing the fake script, a flake of the test and not a detection. Its verdict stays equivalent (log only).

The missed set of this run is the 10 above minus `256:50`; every one has a verdict in the table, and none changed. Stable figures (no kill, no flake): 126 caught, 3 timeouts, 10 missed, 22 unviable.

### 3.3 `src/web.rs` (2 survivors after; 25 before)

The 16 survivors of b1dd22d, matched by function:

| # | mutant | after | killed by (`web::tests::`) |
|---|---|---|---|
| 1 | `on_hotspot_link_local` to `false` | caught | `link_local_peer_is_the_hotspot_only_on_the_wifi_interface` |
| 2 to 4 | delete `!`, `\|\|` to `&&`, `==` to `!=` in the link-local / scope check | caught | same |
| 5, 6 | `==` to `!=` (ifindex), `&&` to `\|\|` (hotspot up) | caught | same (`--wifi-iface lo`) |
| 7 | `classify` `\|\|` to `&&` | caught | `classify_covers_hotspot_tailnet_and_other` |
| 8 | `classify` `&&` to `\|\|` | caught | same (a tailnet-range address unknown to `tailscale whois` is `Other`) |
| 9, 10 | `index` to `Html::from("")`, `"xyzzy"` | caught | `index_serves_the_setup_page` |
| 11 | `tailscale_key` delete `!` | caught | `tailscale_key_is_kept_while_offline_and_tried_at_once_while_online` |
| 12, 13 | `save_key` to `Ok(())`, dropped `mcp_key` | caught | `key_generate_stores_a_new_key_and_says_where_to_find_it`, `save_key_keeps_the_rest_of_the_config_and_reports_a_failed_save` |
| 14 to 16 | `kernel_hostname` to `None`, `Some("")`, `Some("xyzzy")` | caught | `kernel_hostname_is_the_proc_file`, `fallback_sends_a_hotspot_peer_to_its_local_name_and_others_home` |

The 12 survivors new since b1dd22d (`gate`, `is_own_ip`, `host_allowed`, `routed`, `redact_uri`, `ProbeCache::get`) and the two that remain:

| mutant | verdict | reason / test |
|---|---|---|
| `gate` `\|\|` to `&&` | caught | `recording_paths_need_the_key_from_outside` |
| `is_own_ip` `\|\|` to `&&` | caught | `unspecified_and_multicast_ipv6_are_not_own_addresses` |
| `host_allowed` `==` to `!=` (probed addresses) and the tailnet-name line (5) | caught | `host_check_knows_the_probed_addresses_and_tailnet_names` |
| `routed` `\|\|` to `&&` | caught | `routed_names_the_router_paths` |
| `redact_uri` match guard to `false` | caught | `redact_uri_adds_nothing_for_an_empty_pair` |
| `redact_uri` match guard `pair.is_empty()` to `true` | **equivalent** | `name` is `None` only for an empty pair: `serde_urlencoded` decodes lossily and never fails for `Vec<(String, String)>`, and a non-empty piece between two `&` always yields a pair. The arm after the guard ("undecodable") is unreachable, so forcing the guard true changes nothing |
| `ProbeCache::get` `<` to `<=` | **equivalent in practice** | differs only when the elapsed time is exactly 3 s to the nanosecond; `Instant` cannot be set from a test and there is no clock seam |

The 2 timeouts (`inline_scripts` `+ -> -` and `+ -> *` in `open + "<script".len()`) make the scan loop forever and are detected. 30 are unviable, as before. No undocumented survivor: both missed are equivalent, none is device-only.

Possible follow-ups, not done: remove the unreachable "undecodable" arm of `redact_uri`; add a clock seam for `ProbeCache`. The `/api/*` handler bodies for wifi, forget, rescan, go-online, cancel and tailscale login/logout have only unviable mutants, so this tool does not measure them.

### 3.4 `src/tailscale.rs` (at most 1 survivor after, equivalent; 22 before at 41bfa94; the 3 later survivors, 2 `Login::cancel` and the `start_with` guard, are caught)

Two whole-file runs at the tip, both 74 generated / 0 timeouts / 3 unviable: run A (verify-c3-tailscale) 71 caught, 0 missed; run B (tailscale-is-peer-check) 70 caught, 1 missed. The only mutant that differs between the runs is `is_peer` `<` to `<=`. Verdict: equivalent; caught in one run and missed in the other, so it is no real gap either way.

| function | mutant (line at 41bfa94) | verdict | caught by |
|---|---|---|---|
| `status` | to `Default::default()` (27:5) | caught | `status_parses_running_json` |
| `MAX_LINE` | `64 * 1024` to `64 + 1024` (90:28; not in the b1dd22d list) | caught | `a_long_up_line_up_to_the_cap_keeps_its_url` |
| `is_peer` | to `true` / to `false` (156:5) | caught | `is_peer_reads_whois_exit_and_node`, `is_peer_caches_for_a_minute` |
| `is_peer` | cache age `<` to `==`, `<` to `>` (162:24) | caught | `is_peer_caches_for_a_minute` (counts stub calls) |
| `is_peer` | cache age `<` to `<=` (162:24 at 41bfa94, 168:24 at the tip) | equivalent | differs only when `elapsed()` is exactly 60 s, and there is no injectable clock, so no test can hit it. Re-run alone three times at the tip (tailscale-is-peer-check, `--re 'replace < with <= in is_peer'`, `-j1 --timeout 120`): missed in all 3 runs. Run A (the whole-file re-measure) reported it caught; that catch was flaky/not reproducible, not a test. Equivalent either way |
| `is_peer` | guard `o.status.success()` to `true` / `false` (171:18) | caught | `is_peer_reads_whois_exit_and_node` |
| `up_with_key` | to `Ok(())`; delete `!` (249:5, 254:8) | caught | `up_with_key_maps_exit_status` (also checks the argv and that the key is `[redacted]` in output) |
| `set_hostname` | to `Ok(())`; delete `!` | caught | `set_hostname_maps_exit_status` |
| `logout` | to `Ok(())`; delete `!` | caught | `logout_maps_exit_status` |
| `Login::start` | to `Ok(None)`, `Ok(Some(""))`, `Ok(Some("xyzzy"))` | caught | `login_start_returns_the_auth_url` |
| `Login::start_with` | guard `st.success()` to `true` / `false` (377:27) | caught | `login_start_exit_sets_last_error`, `login_start_clean_exit_has_no_error` |
| `Login::start_with` | `\|\|` to `&&`; delete `!` (385:37, 385:40) | caught | `login_start_returns_the_auth_url` |
| `Login::cancel` | to `()` (351:9 at 23b116d; not in the 41bfa94 runs) | caught | `login_cancel_waits_for_up_to_exit` (after `cancel` returns the login must already be idle; a `start` right after spawns a second `up`) |
| `Login::cancel` | delete `!` in the wait loop (355:16 at 23b116d) | caught | `login_cancel_waits_for_up_to_exit` (the mutant returns at once while `up` is still running) |
| `Login::start_with` | guard `cancelled` to `false` (435:22 at 0b8afbc and 0e436e1; arm added by `Login::cancel`, 422c918, after the 41bfa94 runs) | caught | `login_start_cancelled_up_leaves_no_error` (tailscale-start-guard: filtered `--re 'start_with'` run 17 mutants, before 1 missed, after 0 missed, 15 caught, 2 unviable; see `docs/mutants/board-tailscale.md`) |

The two timeouts of the before run, `read_line_capped` `108:27` `+ -> *` and `+ -> -` (the reader never consumes the newline), are detected, and the after run catches them. The b1dd22d `status_from_output` field deletions were already caught at 41bfa94 by `status_of_a_cli_that_cannot_be_run` and `status_of_a_failing_cli_ignores_its_stdout`. The 3 unviable are the let-chain `&& -> ||` in `is_peer`, `cli_error -> Default::default()` and `cli -> Command with Default::default()`. No survivor is device-only.

### 3.5 `src/capture.rs` (3 missed at the tip: 1 device-only, 2 equivalent; 12 at 80c7f79)

The b1dd22d gaps: G1 (`choose_size` `*` to `+`, area key) is caught by `choose_size_ranks_by_area_not_by_perimeter`. It failed first: the mutant was missed before and is caught after. G2 (`encode_yuyv` `stride < w * 2`): `encode_yuyv` was refactored (`row_bytes = w.checked_mul(2)`, check `stride < row_bytes`), so the `w * 2` vs `w + 2` mutant no longer exists; `yuyv_rejects_stride_shorter_than_a_row_but_longer_than_w_plus_2` is a regression test and **cannot fail first** against the current code. The old form was not rebuilt, so that claim is by reading the code only. Verdict: closed by the refactor.

Current tip: 3 missed (`formats_of`, the `choose_size` guard, the EACCES/EPERM arm). History: the 12 survivors at 80c7f79 after the 2 tests:

| mutant (function) | verdict | reason |
|---|---|---|
| `formats_of` to `Ok(vec![])` | device-only | needs `enum_formats` to succeed on a real device (an fd that is not a V4L2 node fails with ENOTTY) |
| `choose_size` match guard `sizes.contains(&w)` to `false` | **equivalent** | the fallback branch picks the largest size that fits, which is the exact size when it is offered |
| `take_shot` `==`/`!=` at the MJPG preference, YUYV fallback, driver-format check and MJPG-vs-YUYV branch (4) | device-only at 80c7f79 | decisions after `Device::open`. Later **caught** by plan #604's `pick_format`, `check_driver_format` and `frame_to_jpeg` helpers and tests |
| `take_shot` delete arms `(Some(w), Some(h))`, `(None, None)` (2) | device-only at 80c7f79 | same; the `_` arm covers them without a device. Later caught by the `want_size` test |
| `open_camera` delete arms ENODEV/ENXIO, EBUSY, `ErrorKind::PermissionDenied` (3) | device-only at 80c7f79 | errno mapping of `Device::open`. Later caught by `open_errors_map_to_plain_sentences` |
| `open_camera` delete arm EACCES/EPERM (1) | **equivalent** (current verdict) | EACCES and EPERM map to `ErrorKind::PermissionDenied`, which gives the same sentence; it overlaps the `PermissionDenied` arm. Earlier view at 80c7f79: device-only |

Plan #600's own count is therefore 11 device-only and 1 equivalent. After plan #604 the same file has 3 survivors: `formats_of` (device-only), the `choose_size` guard (equivalent) and the EACCES/EPERM arm (equivalent). `v4l2.rs` was left alone, as the plan said.

Suggestion kept for the planner and not taken in this plan: extracting the `take_shot` decisions and the `open_camera` errno mapping into pure helpers. Plan #604 did that afterwards, so it is now done.

## 4. Production code changes

The plan allows production changes only where a test exposes a real fault. Read from the plan's commits (`git log --since=2026-12-24 -- src/gadget.rs src/libcamera.rs src/web.rs src/setup.html src/tailscale.rs src/capture.rs`, then the hunks outside `mod tests`). **No test exposed a fault in production code, and none was fixed by this plan.** Every non-test change is a testability seam: the code does the same thing, but a test can reach a decision it could not reach before. The `key_generate` copy fix was not made by this plan (below).

| commit | file | change | kind and reason |
|---|---|---|---|
| 7bf13e1 | `src/gadget.rs` | `mac_pair` split: the FNV-1a digest moves into `mac_pair_from(id: &str)`; `mac_pair` reads `/etc/machine-id` (or `/device_key`) and calls it | seam, same behaviour. The G2 test `mac_pair_is_fnv1a_of_the_trimmed_id` needs to feed an id; `fresh_tree_for_each_option_combination` still compares the written `dev_addr`/`host_addr` against `mac_pair()` |
| 37481af | `src/gadget.rs` | `udc_name` calls the new `first_udc(dir: &Path)` | seam, same behaviour (`/sys/class/udc` is passed in). Lets a temp dir stand in for sysfs |
| 37481af | `src/gadget.rs` | new `rdev_matches(is_char, rdev, major, minor)`; `hidg_node` calls it instead of the inline `is_char_device()` and `dev_major_minor` comparison | seam, same behaviour (the condition is the same, flattened from two nested `if`s) |
| 37481af | `src/gadget.rs` | `start_console_login` calls the new `console_login(tty, tries, delay, systemctl, on_path)` with the old constants (`/dev/ttyGS0`, 20, 500 ms, `systemctl`, `libcamera::on_path`) | seam. One visible difference: the two log lines print `tty.display()`, which is `/dev/ttyGS0` in production, so the text is unchanged there |
| 37481af | `src/gadget.rs` | `#[cfg(test)] mod gap_tests;` and `src/gadget/gap_tests.rs` | test only |
| 41774f6 | `src/tailscale.rs` | every CLI call (`status`, `is_peer`, `up_with_key`, `set_hostname`, `logout`, `Login::start`) goes through `fn cli() -> Command`. Outside `cfg(test)` it is `Command::new("tailscale")`; under `cfg(test)` it is the thread's stub script, or a path that does not exist. `Login::start_with` takes a `Command` instead of a program name | seam, same behaviour in the real binary (same program, found on `PATH`). The `cfg(test)` branch is not compiled into either release build. No test runs a real `tailscale` |
| 38dfd43 | `src/capture.rs` | `take_shot` decisions extracted as `pick_format`, `want_size`, `check_driver_format`, `frame_to_jpeg`; `open_camera`'s errno-to-message `match` extracted as `open_error_message(device, &io::Error)` | seam, same behaviour: the code and the messages are moved as written, `take_shot` calls them in the same order. Needed because `take_shot` and `open_camera` need a V4L2 device. Disclosed here because the goal gave no seam for `capture.rs`; accepted on the grounds that behaviour is preserved |
| 4414e0f | `src/capture.rs` | none (tests for `choose_size` and `encode_yuyv`) | test only |
| 67ab865, 31a72c8 (plan #604), 7294875 | `src/libcamera.rs` | none (`git diff 31a72c8 7294875 -- src/libcamera.rs` is one hunk inside `mod tests`) | tests only |
| bdb82e3 | `src/web.rs` | none | tests only |
| 23d1d40 | `src/gadget.rs` | `swipe_steps(duration)` extracted from `Gadget::swipe` (`(ms / 16).clamp(4, 120)`) | seam, same behaviour. This commit is titled `main:` (it also adds `gesture_duration`/`tap_hold` to `src/main.rs`) and dates from 2026-12-24 07:53, before the plan's first re-measure (80c7f79, 10:07). It matches the `git log` filter but may belong to another plan; listed so the list is complete |

**The web.rs `key_generate` copy fix** (the reply said the browser would ask for the key, but the page never asks) is **not a change of this plan**: it was already in the tree. Commit 5277088 (2026-12-21, "key-change toast matches the page flow") made the reply the constant `KEY_SET_MSG` ("new key set; the old one no longer works. It is shown on this page over the tailnet, not on the hotspot"). Neither `src/web.rs` production code nor `src/setup.html` was changed by plan #600. The plan added the guards `key_toast_does_not_promise_a_prompt` (the message must not contain "ask for it") and `key_generate_stores_a_new_key_and_says_where_to_find_it`, which checks the reply the handler really sends; both fail when the old text is put back.

**`src/v4l2.rs` was left unchanged.** Commit 38dfd43 first added two tests there (`wait_reports_the_polled_events_and_zero_on_timeout` and `set_frame_rate_rejects_a_zero_fraction_before_any_ioctl`, 40 lines, tests only). The plan must leave `v4l2.rs` alone, so those tests were removed (item `revert-v4l2-tests`: the file is restored to the plan base). Any survivor those tests had caught in `v4l2.rs` is not a result of this plan.

**Later `src/v4l2.rs` commits are not this plan's.** `git log --format='%h %ad %s' -- src/v4l2.rs` shows 6493a54 (the `revert-v4l2-tests` item: it dropped the tests that 38dfd43 and 58c4c52 added, so the plan's own hunk is gone) and, after it, 60daaed, 3c0598c and e1c26ba (all 2026-12-26). Those three add a `cfg(test)` `FakeKernel` seam and tests for `v4l2::m2m::Encoder`. No item of plan #600 made them, and this plan leaves `src/v4l2.rs` as it was at its base. A plain `git diff --stat` over the plan's range will show them; they do not count against the file scope.

**`src/gadget/gap_tests.rs` is test code.** It is the `cfg(test)` submodule of `src/gadget.rs` (declared as `#[cfg(test)] mod gap_tests;`, see the 37481af row above) and holds part of the gadget mutation tests. It is the "tests in the file's own `mod tests`" the goal asks for, in a separate file, and is not compiled into either release build.

## 5. The setup-page contract test (sketch 3)

Sketch 3 of [test-coverage-setup-html.md](test-coverage-setup-html.md), the route and state-field contract, is in `tests/setup_page.rs` (commit bdb82e3):

- `every_api_call_of_the_page_has_a_route_with_the_right_method`: every `/api/...` path the page calls has a `.route("<path>", get|post(...))` in `src/main.rs` with the matching method. `contract_check_notices_a_renamed_path` proves the check fails on a renamed path.
- `render_reads_only_fields_state_json_has`: every field `render()` reads from its state objects `s`, `p`, `t`, `w` exists in the matching struct in `src/web.rs`. `field_check_notices_a_renamed_field` proves it fails on a renamed field.

The test is text-based. It expects routes written as `.route("<path>", get|post(...))` and `render()` to name its state objects `s`, `p`, `t`, `w`. If either convention changes, the test fails loudly and has to be updated.

## 6. Test infrastructure worth reusing

- **A process-wide global** (`libcamera::STILL`, a `OnceLock`): re-run the test binary with `--exact` on one test and an env var, and let that test do nothing without the variable (`still_program_and_hang_limit_globals`).
- **A CLI stub** (`tailscale::tests::Stub`): an executable `/bin/sh` script in a fresh `$TMPDIR` directory, kept in a `thread_local`, so parallel tests never see each other's stub and `PATH` is never touched. The helper waits out ETXTBSY. Test data uses documentation-range addresses (RFC 5737).
- **Shared cache** (`web::PROBES`): `host_check_knows_the_probed_addresses_and_tailnet_names` accepts its answers only if the cache still holds its own probes afterwards, retries otherwise, and empties the cache before returning. A `host_allowed` seam that takes the probes would be simpler (a production change, not done).
- **Host-dependent branch**: `tailscale_key` takes a different branch depending on whether the host has a default route. The test asserts both outcomes.
- Two existing timing tests flaked under load: `libcamera::tests::describe_never_waits_for_a_capture` (654 ms against a 500 ms bound, once; its wall-clock bound was replaced in 31a72c8, plan #604) and `record::tests::record_hang_is_stopped_with_sigterm_and_keeps_the_video` (8.3 s against 2.5 s when run in the same process as `libcamera::` tests; both queue on the camera mutex).
- `-j3` cargo-mutants runs can be OOM-killed on the 7 GB machines; a mutant reported "unviable" with `SIGKILL` in its log should be re-run at `-j1`.

## 7. Nothing ran on a board

All results above are from the host. No test, build, run or mutant touched a device: not
`tailvision-01`, `tailvision-02`, the M5Stack or `rt1170-01-tailvision`, which were reserved by #596, #597 and #472. No USB gadget behaviour, V4L2 device, libcamera camera or real `tailscaled` was involved. The 21 gadget survivors, the `formats_of` capture survivor and the 62 `m2m::Encoder` survivors of `v4l2.rs` that are called device-only stay unverified on hardware.

## 8. Still open after this plan

- The `supervisor::join` Cancel overwrite (d-cancel's handoff, after #596's d-led).
- The lens lambda constant (after #594's mut-lens).
- `wpa.rs` G10 and O2 (after #591).
- `pipeline.rs` mutation gaps (after #597's b-reduce).
- A board harness that ships a checkout subset (after #567).
- `panic=abort` (the owner's decision).
- host-audit F1 (needs a design decision).
- The AM62P gadget re-cable (needs a person).
- The Pi Zero checks (no Pi Zero on the farm).

From the five files themselves, for the planner:

- `libcamera.rs`: no gap left; the 10 survivors are equivalent (section 3.2). The three clock boundaries (`stop_child`, `stream_camera` post-stream wait, `describe_cached`) would need a clock seam to stop being equivalent. `docs/mutants/README.md` still shows b1dd22d figures (outside this plan's scope).
- `gadget.rs`: D1 to D5 for a device or the dummy_udc qemu run; `udc_name` and the LicheeRV role logic need a configurable root for `/sys/class/udc` and `OTG_ROLE`.
- `web.rs`: the unreachable `redact_uri` arm, a `ProbeCache` clock seam, and an unmeasured `/api/*` handler layer.
- `web.rs`: the `ProbeCache::get` boundary needs a clock seam to stop being equivalent. The `tailscale.rs` `is_peer` boundary (`<` to `<=`) needs the same seam.
- `capture.rs`: see section 3.5; the helpers are in. `v4l2.rs` still has 62 device-only `m2m::Encoder` survivors.
