# Native test run

Commit: `b1dd22d` (main)
Plan: #519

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

Where this file says "not recorded", the figure was not in the reports
given to the writer, and it was not guessed.

## 2. Step 1: host build

- Commit `b1dd22d`.
- Commands, per target:
  `cargo test --no-run --release --target <target> --message-format=json`
  with `riscv64gc-unknown-linux-musl` and
  `arm-unknown-linux-musleabihf`. Both link with rust-lld through
  `.cargo/config.toml`.
- Toolchain: not recorded in the reports. The earlier host audit used
  rustc 1.100.1 and cargo 1.100.1; that is not a record of this build.
- Build checkout: `/home/orion/connected-work/task`.
- The `tailvision` bin executable is also the unit-test executable.

Test executables (path, size, sha256), riscv64gc-unknown-linux-musl:
**not recorded** in the reports given to the writer.

Test executables (path, size, sha256), arm-unknown-linux-musleabihf:
**not recorded** in the reports given to the writer.

sha256 match between host and boards: **not recorded.** The reports say
the boards' executables were built on other machines. The hash of an
executable depends on the checkout path (`CARGO_MANIFEST_DIR` is embedded)
and on `CARGO_TARGET_DIR`, so a mismatch is expected and is not a fault.

The compile-time paths do not exist on a board, so tests that need
`deploy/`, `lichee/` or `tests/fixtures` fail there as environment.

## 3. x86 baseline

| Run | Result | Wall time |
| --- | --- | --- |
| bin unit tests, `--test-threads=1`, x86 host | all pass | about 19 s |
| other executables, default threads | not recorded | not recorded |

Slow tests on x86 with timeouts: `lichee_init` (16 s) and `lichee_s95`
(8 s). A timeout on a slower CPU is likely a timing result; read the
output first.

## 4. Track A: tailvision-01, LicheeRV Nano W, C906 (riscv64)

Access: shared ssh as root only. No flash lease, nothing installed under
`/usr`, `/etc/init.d/S96tailvision` not touched, no restart or reboot.

Board facts: one hart (C906), 256 MB of RAM. Kernel and OS strings: not
recorded.

Scratch directory: a fresh directory on the SD card (not tmpfs). Its exact
path is not recorded. It was deleted after the run.

| Executable | Mode | Passed | Failed | Ignored | Wall | Peak RSS |
| --- | --- | --- | --- | --- | --- | --- |
| bin unit tests (`tailvision`) | `--test-threads=1` | 222 | 9 | 5 | about 2.5 min | about 75 MB |
| bin unit tests (`tailvision`) | default threads | 222 | 9 | 5 | about 2.5 min | about 75 MB |
| each `tests/*.rs` | both | not recorded | not recorded | not recorded | not recorded | not recorded |

- The board has one hart, so the default thread count is the same as
  `--test-threads=1`. The two modes gave the same result.
- The first `--test-threads=1` attempt was stopped by the 30 MB
  `MemAvailable` guard. The retry completed.
- Free memory before and after: not recorded.
- tailvision service PID before and after: reported as unchanged. The PID
  value is not recorded.
- The board was released.

## 5. Track B: rpi5 (AArch32 on a Cortex-A76)

- Board: rpi5 (`resource:rpi5`). No fallback board was needed.
- CPU: Cortex-A76.
- Kernel: `6.18.50+rpt-rpi-2712`, 16 K pages.
- 32-bit EL0: `CONFIG_COMPAT=y`. A static ARMv6 `tailvision` ran. The
  `--version` output string is not recorded.
- The release binary and the test executables use 64 KiB-aligned LOAD
  segments, so 16 K pages are no problem.
- Scratch directory under the login's home; the reports say it was
  cleaned up, and its path is not recorded.

| Scope | Passed | Failed | Ignored |
| --- | --- | --- | --- |
| all executables, both thread modes, both passes (same result each time) | 231 | 83 | 6 |

- Per-executable counts, and wall time and peak RSS per executable: not
  recorded, except that pass 2 is the valid one for RSS and wall time.
  Pass 1's unit-test wall times were probably inflated by SD-bridge
  writeback.
- All 83 failures are environment. There are 0 real failures.

## 6. Failures: environment and real

### Track A (C906): 9 failures of the bin unit tests

Environment (6): the screen tests that read `tests/fixtures`. They need the
checkout's fixtures at the compile-time path, which does not exist on the
board. Running from the repo root does not help. Test names: not recorded.

Real (3), none reproduced on x86 or in plain qemu. All three are test
portability or timing issues, not code faults:

- `writes_trigger_files` (`src/led.rs`): assumes `/sys/class/leds/ACT`,
  and falls back to the board's real `led-user`, so it touches real
  hardware on the LicheeRV.
- `vanishing_directory_does_not_hang_soft_blink` (`src/led.rs`): races,
  because `Led::write` creates missing files.
- A web test (`src/web.rs`, assertion `ticks >= 1` at about line 937):
  fails on a single-core CPU. Its name is not recorded. The classifier's
  emulated run reproduced it only when pinned to one CPU. The LED tests
  need the real board's `/sys/class/leds` for confirmation.

The three real names are the ones given in the reports; the classification
of the 9 was reconstructed there from the failures, not from a list.

### Track B (rpi5)

All 83 failures are environment (missing compile-time paths, fixtures,
host tools). None real. The individual names are not recorded.

## 7. Handoffs

For each real failure on a board that x86 does not reproduce. Nothing was
fixed in this plan.

- **Owner of `src/led.rs`:**
  - `writes_trigger_files`: assumes `/sys/class/leds/ACT`; on the LicheeRV
    it falls back to the real `led-user`, which is real hardware. Output
    not recorded. Suggestion: point the test at a temp directory.
  - `vanishing_directory_does_not_hang_soft_blink`: races on the C906
    because `Led::write` creates missing files. Output not recorded.
- **Owner of `src/web.rs`:** the `ticks >= 1` assertion at about line 937
  fails on a single-core CPU. Output not recorded.
- **Owner of `src/screen.rs`, and of `tests/**`** (not faults on the CPU):
  - The screen tests write debug PNGs under
    `$CARGO_MANIFEST_DIR/target/screen-tests` (about lines 1784 and 1820).
    Anywhere but the build checkout this creates that absolute path on the
    target (Track A) or fails with PermissionDenied instead of skipping
    (Track B).
  - Tests leak `/tmp` directories when they panic early, because their
    cleanup `Drop` is not reached.
  - A runtime override for the repository root (an environment variable
    that falls back to `env!("CARGO_MANIFEST_DIR")`) would make on-board
    runs meaningful.

On Track B there are no real failures, so no handoff.
