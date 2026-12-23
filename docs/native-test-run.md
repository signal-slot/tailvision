# Native test run

Commit: `b1dd22d` (main)
Plan: #519
Follow-up run after the section 7 fixes: [docs/native-test-run-2.md](native-test-run-2.md).

## 1. What this is, and what it is not

**This is a CPU and ABI result for tailvision's own test suite, run on
real CPUs.** It is not a board result for the camera, Wi-Fi, the USB
gadget or the LED. The tests do not exercise those devices on the board,
and nothing here says they work.

A Cortex-A76 (or A35) running AArch32 EL0 code is not an ARM1176 Pi Zero.
The arm run shows that the `arm-unknown-linux-musleabihf` test executables
load and run on a 64-bit ARM core in 32-bit mode. It says nothing about
ARMv6 hardware.

Earlier runs of this project were on the x86 host or under qemu user mode
(`docs/host-audit.md`, section 2). This file is the first run of the
suite on a C906 (riscv64) and on an AArch32-capable ARM core.

## 2. Step 1: host build

- Commit `b1dd22d`.
- Commands, per target:
  `cargo test --no-run --release --target <target>` with
  `riscv64gc-unknown-linux-musl` and `arm-unknown-linux-musleabihf`. Both
  link with rust-lld through `.cargo/config.toml`. Each target built in
  about 4 min 12 s.
- Toolchain: rustc 1.100.1 (20ddd0171 2026-11-25), LLVM 23.1.5, cargo
  1.100.1 (3acc79c0c 2026-11-05), host `x86_64-unknown-linux-gnu`.
- Build checkout (`CARGO_MANIFEST_DIR`): `/home/user/connected-work/task`.
- The crate has only `src/main.rs`, so there is no lib unit-test
  executable. The bin unit-test executable is `tailvision` (236 tests).
- Path pattern: `$TMPDIR/tgt/<target>/release/build/tailvision/<hash>/out/<name>-<hash>`
  (hash is the suffix of each name below).

### riscv64gc-unknown-linux-musl

`file`: ELF 64-bit LSB executable, UCB RISC-V, RVC, double-float ABI,
statically linked, stripped.

| Executable | Size (B) | sha256 |
| --- | --- | --- |
| `tailvision-03f01f3c5a0a806a` (bin unit tests) | 9160960 | `745545b12704fb2c8c73a930ae88a758570e20608e74c7191c4549aa82deafa3` |
| `http_surface-9553ad77069b4f13` | 868128 | `b67d03827f0c1efa757284dae637c547172d3f4da9c9b072f3e920dbbc570c2f` |
| `image_lichee_build-b5b3e14b486e2aca` | 841080 | `f3b9d9de54c81dc308e53fdb8c182a5587657d909c120b1bf3bdedff71001094` |
| `image_lichee_fetch-f4afa214439fe2ba` | 794216 | `1f0cd399e2304bc826a5524c6e7bf759f51e9193303a0164e880da1dd8e1bfc3` |
| `lichee_init-1a82d0192de99bc9` | 801216 | `90a715c950dbc05121088050f926aedd22020884e222e7391bef589e78d2fe5b` |
| `lichee_s95-08eca857105efe24` | 795352 | `8be01b3da3f89a3a6c89eabf92e9ae18abd2595a84274df6ac0f9ce5da970f82` |
| `pi_build_image-8231d8f7d3bf5a05` | 881640 | `56e8c502a44dcc7d40cfd983254354c2a688961fa04204ff9ce4baca0fa661e8` |
| `pi_cli-6fd489fae8938977` | 770208 | `181d6f7d6fb2cfebe28c444583ed3af8dfe0b7bcb36f53aadf10011031ef9805` |
| `pi_install-98d692b4ad3a4d71` | 815440 | `b9673fd78578135886632a4be9300a131ca043f5d5b011970e77629e1a74aeec` |
| `pi_update_via_bridge-964ca49762b0f8a5` | 806168 | `79c8c39852fc7e662af2ade26b1e6d834d91d704ddc8f0166b6f487618f70a68` |
| `setup_page-49f1cd01dc653397` | 774440 | `77c92d26f258ffb001eb65f775d45b864f37c4aa6a75bd852a6d98e769cb991c` |

### arm-unknown-linux-musleabihf

`file`: ELF 32-bit LSB executable, ARM, EABI5, statically linked,
stripped. Track B's checks add: Tag_CPU_arch v6, Tag_FP_arch VFPv2, every
LOAD segment aligned to 0x10000.

| Executable | Size (B) | sha256 |
| --- | --- | --- |
| `tailvision-923a8f94acc239fc` (bin unit tests) | 9873240 | `738e34c396c7ec00fa50d788d083a428696881d15dc2c07ff0cf8d9d40636a0b` |
| `http_surface-c6dfb36585753158` | 941440 | `fad56c730c5a1759e1480650e21f55cbf0a85cc1a78f58037b5b649af2c5cf73` |
| `image_lichee_build-1d2cf5989cef621e` | 900544 | `62b47e359cb72e2e34ec37fff7631eca493fdb64da153e5eb098121c3b9b876e` |
| `image_lichee_fetch-7308e1a963f99100` | 848120 | `502954e92376fadbd3b8235993d0a326b01296c6e7cb50ba927829e9b1aa4694` |
| `lichee_init-c6b0ce601b7857b1` | 859144 | `bcbdb8d40c3b4078c27f673ddf80e67948233c7501df781f7be67126f4398396` |
| `lichee_s95-2a63dc4b859558d2` | 850984 | `191811a2d443eeb80fb33effed70b8faba0f38267d249708eee9b2285f7477c5` |
| `pi_build_image-0c491f0e04305a1f` | 944688 | `b5e053b8e15ed118041cc067d3f5af5cd2d55a52e65bd10238f00b81a2e16632` |
| `pi_cli-95cbe59279ccd10d` | 822840 | `5e1a90b8c34fa139d09b395a5347bbc75198cc975106b4a1df46279a0583e3a1` |
| `pi_install-8ac01fe9599b54a7` | 871480 | `ebefd80189c8e5a3e1c25cb757bbca6136d9874ca59edda371389713eebc6f72` |
| `pi_update_via_bridge-de1e5190a47fbfc0` | 860512 | `bf921178f0c93ef9039a3a3641188c36a82d6c191916382e3dd6b2bc74c7015c` |
| `setup_page-52215ef3f0eb141f` | 824248 | `8f7c1ef3147fff623ae2db8e1893a48af5a5ae7e366d123138b7fa7fb0ee3259` |

### sha256 match between the host build and the device builds

Each device track built the tests again at `b1dd22d` on its own worker
(same checkout path `/home/user/connected-work/task`). The results match
the host set exactly, except for two executables per target:

- riscv64 (Track A build; same hashes in the names):
  - `http_surface`: `58bb8de22d4565e3bd36ab0c1b46129e82c965a5d3621bcd814b09004e8dcf6c`
  - `pi_cli`: `3d9f58231bd7a28146ddcd1f83a8990260e3d074f8ee4fe2922d90f545294b4f`
  - The sha256 on the board matched Track A's build.
- arm (Track B build, `CARGO_TARGET_DIR=$TMPDIR/target`):
  - `http_surface`: `450aed863648eab498c2c33e02c66c2c06c758d4e5bc6b5d55b4189e646378e3` (941440 B)
  - `pi_cli`: `e79eac4b080127f9d6d0f022a6f0c69c79c7707fda1119fe6fe49f3f280c225c` (822848 B)
  - The release `tailvision` binary: 6996416 B,
    `5cf32248300bb1431a4f585303ffdcfe0d372861467479873a0157c6b84ec5e3`.
  - `sha256sum -c` on the board: OK for all 12.

Why they differ: these two tests embed `CARGO_BIN_EXE_tailvision`, an
absolute path under `CARGO_TARGET_DIR`, and each worker used a different
`$TMPDIR`. The other 9 executables per target are byte-identical across
machines.

The compile-time paths do not exist on a board, so tests that need
`deploy/`, `lichee/` or `tests/fixtures` fail there as environment.

## 3. x86 baseline

`cargo test --release -- --test-threads=1` on the x86 host, 4 min 38 s
wall including the build.

| Executable | Passed | Failed | Ignored | Test time (s) |
| --- | --- | --- | --- | --- |
| `tailvision` (bin unit tests) | 231 | 0 | 5 | 19.44 |
| `http_surface` | 3 | 0 | 0 | 0.11 |
| `image_lichee_build` | 14 | 0 | 0 | 1.67 |
| `image_lichee_fetch` | 5 | 0 | 1 | 0.05 |
| `lichee_init` | 9 | 0 | 0 | 16.14 |
| `lichee_s95` | 8 | 0 | 0 | 8.07 |
| `pi_build_image` | 15 | 0 | 0 | 2.94 |
| `pi_cli` | 5 | 0 | 0 | 0.01 |
| `pi_install` | 10 | 0 | 0 | 6.27 |
| `pi_update_via_bridge` | 10 | 0 | 0 | 0.32 |
| `setup_page` | 4 | 0 | 0 | 0.00 |
| total | 314 | 0 | 6 | |

The 6 ignored tests are `#[ignore]` in the source:
`screen::rig_tests::tv02_corners_within_2px`,
`screen::rig_tests::tv02_finds_exactly_the_two_panels`,
`screen::tests::dump_region`, `screen::tests::dump_scene`,
`screen::timing_tests::tv02_timing`, and
`image_lichee_fetch::corrupt_tarball_is_downloaded_again` (plan #714).

Some tests print "skipped" and count as pass.

What each executable depends on:

| Executable | Needs |
| --- | --- |
| `http_surface` | `CARGO_BIN_EXE_tailvision` |
| `pi_cli` | `CARGO_BIN_EXE_tailvision`, the manifest dir |
| `setup_page` | `include_str` only |
| `lichee_init`, `lichee_s95` | `deploy/lichee` scripts, `/bin/sh`, `kill` |
| `pi_install` | `deploy/`, `sh` |
| `pi_update_via_bridge` | `deploy/`, `bash` |
| `image_lichee_build` | `lichee/`, `deploy/`, `bash`, `tar`, `openssl` |
| `image_lichee_fetch` | `lichee/fetch-sdk.sh`, `sh`, `tar`, `xz` |
| `pi_build_image` | the repo, `bash`, `tar`, `python3` |

Slow tests on x86: `lichee_init` (16 s) and `lichee_s95` (8 s). A timeout
on a slower CPU is likely a timing result; read the output first.

## 4. Track A: tailvision-01, LicheeRV Nano W, C906 (riscv64)

Date: 2026-12-15, 09:45-09:56 UTC.

Access: shared ssh as root only. No flash lease, nothing installed under
`/usr`, `/etc/init.d/S96tailvision` not touched, no restart or reboot.

Board facts:

- `uname`: `Linux tailvision-01 5.10.4-tag-20261109 #19 PREEMPT Tue Nov 10 10:18:34 CST 2026 riscv64`.
- One hart, isa `rv64imafdvcsu`, mmu sv39, `nproc` 1.
- MemTotal 130868 kB (about 128 MB visible to Linux), no swap.
- Rootfs `/dev/mmcblk0p2` ext4; `/tmp` is tmpfs.
- BusyBox 1.36.1 (`/usr/bin/time -v`).
- Load about 3.0-3.4 from the live service.

Scratch directory: `/root/native-test-20261215` on `/dev/mmcblk0p2` (the
SD card, not tmpfs), filled with scp, sha256 checked. `TMPDIR` pointed
into it. `oom_score_adj` was 1000 for the tests. Guards: kill at
`MemAvailable` < 30720 kB, 1200 s timeout. Wall time is `time -v` Elapsed;
peak RSS is its Maximum resident set size.

Results, `--test-threads=1` / default threads. The board has one hart, so
the default thread count equals 1 thread. The integration-test counts are
the same in both modes.

| Executable | Passed | Failed | Ignored | Wall (s), t1 / default | Peak RSS (kB), t1 / default |
| --- | --- | --- | --- | --- | --- |
| `tailvision` unit, t1 1st attempt | stopped by the low-memory guard after 125 s (`MemAvailable` 30304 kB, during `screen::tests::measures_the_lens_from_the_screen_edges`), rc=137 | | | | |
| `tailvision` unit, t1 retry | 222 | 9 | 5 | 148.36 (2m28.36s) | 74336 |
| `tailvision` unit, default | 222 | 9 | 5 | 156.85 (2m36.85s) | 75776 |
| `http_surface` | 0 | 3 | 0 | 0.09 / 0.18 | 3552 / 3552 |
| `image_lichee_build` | 0 | 14 | 0 | 0.53 / 0.83 | 5712 / 5648 |
| `image_lichee_fetch` | 1 | 4 | 1 | 0.25 / 0.32 | 3808 / 3744 |
| `lichee_init` | 0 | 9 | 0 | 0.13 / 0.25 | 3344 / 3344 |
| `lichee_s95` | 0 | 8 | 0 | 0.11 / 0.14 | 3296 / 3296 |
| `pi_build_image` | 1 | 14 | 0 | 0.16 / 0.23 | 3728 / 3728 |
| `pi_cli` | 0 | 5 | 0 | 0.08 / 0.08 | 3264 / 3280 |
| `pi_install` | 2 | 8 | 0 | 0.27 / 0.21 | 3840 / 3776 |
| `pi_update_via_bridge` | 0 | 10 | 0 | 0.47 / 0.49 | 6528 / 6576 |
| `setup_page` | 4 | 0 | 0 | 0.08 / 0.08 | 2672 / 2688 |

Verdict lines:

- `tailvision-03f01f3c5a0a806a t1 rc=137 reason=lowmem wall_s=125 min_memavail_kB=30304`
- `t1r: test result: FAILED. 222 passed; 9 failed; 5 ignored; ... finished in 148.18s`
- `def: test result: FAILED. 222 passed; 9 failed; 5 ignored; ... finished in 156.64s`
- `setup_page t1/def: test result: ok. 4 passed`

Lowest `MemAvailable`: 35356 kB in the default run and 35544 kB in the
retry.

Memory, MemFree / MemAvailable (kB):

| Point | Time (UTC) | MemFree | MemAvailable |
| --- | --- | --- | --- |
| before | 09:46:12 | 5492 | 47096 |
| after the first pass | 09:51:02 | 6296 | 52396 |
| before the retry | 09:52:03 | 9556 | 52460 |
| after the retry | | 5396 | 52428 |
| after cleanup | 09:55:39 | 7712 | 52448 |

Cleanup:

- The screen unit tests had created
  `/home/user/connected-work/task/target/screen-tests` (3.8 MB of PNGs,
  from the compile-time path). It was removed along with the scratch
  directory.
- Proof: `ls: /root/native-test-20261215: No such file or directory` and
  `ls: /home/user: No such file or directory`. A `find -newer` scan found
  nothing else.
- The tailvision service PID was **1225 before (09:40) and 1225 after
  (09:55)**; its parent `S96tailvision` is PID 1224, unchanged. The
  service still answers HTTP (403 on `/`).

## 5. Track B: rpi5 (AArch32 on a Cortex-A76)

- Board: Raspberry Pi 5 Model B Rev 1.1 (d04171), 8 GB; 4 x Cortex-A76
  (0x41/0xd0b) at 2.4 GHz (`resource:rpi5`). No fallback board was needed.
- Kernel: `Linux rpi5 6.18.50+rpt-rpi-2712 #1 SMP PREEMPT Debian 1:6.18.50-1+rpt1 (2026-09-11) aarch64`.
- `getconf PAGESIZE` 16384 (`CONFIG_ARM64_16K_PAGES=y`).
- Not throttled (0x0), 49 C.
- 32-bit EL0 evidence: `/boot/config-6.18.50+rpt-rpi-2712` has
  `CONFIG_COMPAT=y`, `CONFIG_COMPAT_BINFMT_ELF=y`, `CONFIG_COMPAT_VDSO=y`,
  `CONFIG_KUSER_HELPERS=y`, `CONFIG_COMPAT_32BIT_TIME=y` and
  `CONFIG_ARMV8_DEPRECATED=y`. `config.txt` has `arm_64bit=1`. The static
  ARMv6 `./tailvision --version` printed `tailvision 0.1.0`, rc=0.
- It runs despite 16K pages because the LOAD segments are 64 KiB aligned.
- Scratch directory: `~/native-test-20261215` under the login's home
  (login `signal-slot`).
- There is no `/usr/bin/time` on the board, so pass 2's wall time and
  peak RSS come from a small static ARMv6 wrapper calling musl
  `__wait4_time64` (calibration: `/bin/true` 560 kB; a 200 MiB allocation
  212688 kB). Pass 1's RSS (Python `RUSAGE_CHILDREN`, about 11008 kB
  everywhere) is invalid and is discarded.

Counts are identical in all 4 runs (2 passes x 2 modes). Wall time and
peak RSS are from pass 2, `--test-threads=1` / default threads; pass 1
wall times are in the last column.

| Executable | Passed | Failed | Ignored | Wall (s) pass 2, t1 / default | Peak RSS (kB) pass 2, t1 / default | Wall (s) pass 1, t1 / default |
| --- | --- | --- | --- | --- | --- | --- |
| `tailvision` unit | 223 | 8 | 5 | 19.835 / 14.118 | 21056 / 22896 | 33.954 / 57.012 |
| `http_surface` | 0 | 3 | 0 | 0.002 / 0.001 | 1568 / 1568 | 0.039 / 0.003 |
| `image_lichee_build` | 0 | 14 | 0 | 0.016 / 0.006 | 2688 / 2688 | 0.014 / 0.008 |
| `image_lichee_fetch` | 1 | 4 | 1 | 0.021 / 0.009 | 3632 / 3616 | 0.090 / 0.012 |
| `lichee_init` | 0 | 9 | 0 | 0.003 / 0.002 | 1568 / 1568 | 0.003 / 0.003 |
| `lichee_s95` | 0 | 8 | 0 | 0.002 / 0.001 | 1568 / 1568 | 0.003 / 0.002 |
| `pi_build_image` | 1 | 14 | 0 | 0.003 / 0.002 | 1568 / 1616 | 0.004 / 0.002 |
| `pi_cli` | 0 | 5 | 0 | 0.002 / 0.001 | 1568 / 1568 | 0.003 / 0.002 |
| `pi_install` | 2 | 8 | 0 | 0.007 / 0.004 | 1616 / 1568 | 0.008 / 0.005 |
| `pi_update_via_bridge` | 0 | 10 | 0 | 0.017 / 0.007 | 2688 / 2720 | 0.016 / 0.008 |
| `setup_page` | 4 | 0 | 0 | 0.001 / 0.001 | 1568 / 1568 | 0.002 / 0.002 |
| total | 231 | 83 | 6 | | | |

0 real failures. Pass 1's unit-test wall time was likely inflated by SD
writeback; pass 2 is the steady state.

Verdict lines:

- `tailvision 0.1.0`
- `RESULT2 t1 tailvision-923a8f94acc239fc RSSWRAP rc=101 wall_s=19.835 maxrss_kB=21056 test result: FAILED. 223 passed; 8 failed; 5 ignored`
- `RESULT2 default ... wall_s=14.118 maxrss_kB=22896 ... 223 passed; 8 failed; 5 ignored`

Memory, `free -k` used / free / available (kB):

| Point | Used | Free | Available |
| --- | --- | --- | --- |
| before pass 1 | 312144 | 7737008 | 7939584 |
| after pass 1 | 335216 | 7712848 | 7916512 |
| before pass 2 | 445504 | 7601680 | 7806224 |
| after pass 2 | 330272 | 7715840 | 7921456 |
| after cleanup | 311904 | 7761200 | 7939824 |

Cleanup: `ls -ld ~/native-test-20261215` gives "No such file or
directory". The tests had leaked 216 `/tmp` directories (`tv-init-*`,
`tv-pi-image-*`, `lichee_s95_*`); all were removed, and a recount gave 0.
No sudo, no package installed, no reboot.

## 6. Failures: environment and real

### Track A (C906)

Counts: unit tests 9 failed (6 environment, 3 real); integration tests all
environment.

**Environment, integration tests**

- `http_surface` (3) and `pi_cli` (4): `CARGO_BIN_EXE_tailvision` is
  ENOENT (`tests/http_surface.rs:157`/`:211`, `tests/pi_cli.rs:11`).
  `pi_cli::service_unit_flags_exist` cannot read its unit file (`:105`).
- `image_lichee_build` (14): ENOENT at `:84`.
- `image_lichee_fetch` (4): 3 because BusyBox `tar: unrecognized option: J`
  (`:132`), 1 because `sh: can't open .../lichee/fetch-sdk.sh`.
- `lichee_init` (9) and `lichee_s95` (8): the `deploy/lichee` scripts are
  missing (`:103`, `:78`).
- `pi_build_image` (14): ENOENT at `:215`/`:981`/`:1076`.
- `pi_install` (8): `deploy/install.sh` and the unit file are missing.
- `pi_update_via_bridge` (10): `deploy/update-via-bridge.sh` is missing
  (exit 127 instead of 1).

**Environment, unit tests (6; `tests/fixtures` is missing)**

- `screen::rig_tests::tv02_matching_helpers`,
  `screen::rig_tests::tv02_truth_parses_and_is_sane`
  (`src/screen/rig_tests.rs:46`, NotFound `tv02_rig.json`).
- `screen::tests::detects_the_lcd_in_the_fixture_photos`,
  `finds_every_screen_in_a_lit_cluttered_frame`,
  `finds_every_screen_in_a_wide_frame`,
  `finds_the_screen_in_a_rough_region` (`src/screen.rs:1621`, IoError
  NotFound).
- The classify agent reproduced these 6 under qemu-riscv64 8.2.2 without
  `tests/fixtures`; they pass from the checkout.

**Real (3).** None reproduce on x86, even pinned with `taskset -c 0`. All
are test-portability or timing faults, not CPU or ABI faults.

1. `led::tests::writes_trigger_files`
   - Output: `panicked at src/led.rs:313:9: assertion failed: find_t(&dir).is_none() || Path::new("/sys/class/leds/ACT").exists()`
   - Cause: the board has `/sys/class/leds/led-user`; `Led::find_in` falls
     back to it, but the assert allows only `ACT`. The test touched the
     real LED: trigger `[none]` and brightness 1, unchanged afterwards.
   - Suspected file: `src/led.rs:313`.
2. `led::tests::vanishing_directory_does_not_hang_soft_blink`
   - Output: `panicked at src/led.rs:558:39: called Result::unwrap() on an Err value: Os { code: 39, kind: DirectoryNotEmpty }`
   - Suspected race: `Led::write` (`std::fs::write`, `src/led.rs:181`)
     recreates `brightness` while `remove_dir_all` runs. x86: 30/30 pass
     on one core and 200/200 in the classify agent's runs; qemu 20/20
     pass.
   - Suspected files: `src/led.rs:181` and `:558`.
3. `web::tests::camera_line_does_not_wait_for_a_capture`
   - Output: `panicked at src/web.rs:937:9: assertion failed: ticks.load(Relaxed) >= 1`
   - Cause: with one hart the `spawn_blocking(describe)` finishes before
     the first poll, so the 5 ms ticker task never runs. The product
     checks (line format, under 1 s) passed. x86 passes, also under
     `taskset -c 0`. qemu pinned to one CPU reproduces it.
   - Suspected file: `src/web.rs:937` (the assertion), maybe
     `camera_backend` near `:305`.

### Track B (rpi5)

All 83 failures are environment. 0 real.

Unit tests (8):

- The same 6 fixture tests as Track A (`src/screen.rs:1621`,
  `src/screen/rig_tests.rs:46`).
- `screen::tests::detects_synthetic_panels` and
  `screen::tests::detects_and_rectifies_through_a_wide_lens`
  (`src/screen.rs:1784`/`:1820`): PermissionDenied creating
  `$CARGO_MANIFEST_DIR/target/screen-tests` under `/home/user` as a
  non-root user. On Track A root could create it, so they passed.
- The 3 Track A real failures passed on rpi5.

Integration tests:

- `http_surface`: all 3 (`:157`/`:211`, `CARGO_BIN_EXE`).
- `pi_cli`: 4 at `:11` (`CARGO_BIN_EXE`), plus `service_unit_flags_exist`
  (`:105`, `deploy/`).
- `image_lichee_build`: all 14 (`:84`).
- `image_lichee_fetch`: 4 (lines 187/203/237/258, `fetch-sdk.sh` missing).
- `lichee_init`: 9 (`:103`, `S96tailvision`).
- `lichee_s95`: 8 (`:78`, `S95tailscaled`).
- `pi_build_image`: 14 (`:215`/`:981`/`:1076`).
- `pi_install`: 5 at lines 147/176/205/273/289 (`install.sh` missing);
  `relative_target_dir_is_relative_to_repo_root` (`:72`, PermissionDenied);
  `service_unit_is_sane` and
  `unit_capabilities_and_paths_match_what_the_binary_does` (`:221`/`:310`).
- `pi_update_via_bridge`: 5 at `:161`/`:258`/`:295`/`:314` (script
  missing); `failure_still_cleans_up` (`:358`); 3 at `:121`/`:130`/`:139`
  (left `Some(127)`, right `Some(1)`); `missing_sdusb_exits` (`:150`);
  `relative_target_dir_is_relative_to_repo_root` (`:66`, PermissionDenied).

Tests that pass outside the unit tests and `setup_page`, on both boards:
`image_lichee_fetch::half_downloaded_tarball_is_kept_and_fails`,
`pi_build_image::repository_dnsmasq_conf_passes_dnsmasq_test` (probably a
skip), `pi_install::host_argument_is_required`,
`pi_install::remote_tmp_files_are_removed_even_when_a_step_fails`.

## 7. Handoffs

For each real failure on a board that x86 does not reproduce. Nothing was
fixed in this plan.

- **Owner of `src/led.rs`:**
  - `led::tests::writes_trigger_files` (`src/led.rs:313`): output
    `panicked at src/led.rs:313:9: assertion failed: find_t(&dir).is_none() || Path::new("/sys/class/leds/ACT").exists()`.
    On the LicheeRV `Led::find_in` falls back to the real `led-user`, and
    the assert allows only `ACT`, so the test touched real hardware.
    Direction: assert against the same candidates as `find_in` (`ACT`,
    `led0`, `led-user`), like `missing_led_directory_is_none`, or point
    the test at a temp directory.
  - `led::tests::vanishing_directory_does_not_hang_soft_blink`
    (`src/led.rs:181`, `:558`): output
    `panicked at src/led.rs:558:39: called Result::unwrap() on an Err value: Os { code: 39, kind: DirectoryNotEmpty }`.
    Suspected race: `Led::write` recreates `brightness` while
    `remove_dir_all` runs.
- **Owner of `src/web.rs`:**
  `web::tests::camera_line_does_not_wait_for_a_capture` (`src/web.rs:937`):
  output
  `panicked at src/web.rs:937:9: assertion failed: ticks.load(Relaxed) >= 1`.
  With one hart the blocking task finishes before the 5 ms ticker runs.
  Reproduces under qemu pinned to one CPU. Maybe `camera_backend` near
  `:305`.
- **Owner of `src/screen.rs`, and of `tests/**`** (not faults on the CPU):
  - The screen tests write debug PNGs under
    `$CARGO_MANIFEST_DIR/target/screen-tests` (`src/screen.rs` lines 1784
    and 1820). Anywhere but the build checkout this creates that absolute
    path on the target (Track A, 3.8 MB) or fails with PermissionDenied
    instead of skipping (Track B).
  - Tests leak `/tmp` directories when they panic early (216 on Track B),
    because their cleanup `Drop` is not reached.
  - A runtime override for the repository root (an environment variable
    that falls back to `env!("CARGO_MANIFEST_DIR")`) would make on-board
    runs meaningful.
  - BusyBox `tar` has no `-J`, so `image_lichee_fetch` tests that extract
    `.tar.xz` cannot run on the C906 board.

On Track B there are no real failures, so no handoff.
