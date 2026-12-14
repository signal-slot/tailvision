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

Findings: pending re-review.

## src/v4l2.rs

Findings: pending re-review.

## src/mjpeg.rs

Findings: pending re-review.

## src/lens.rs

Findings: pending re-review.

## src/touch.rs

Findings: pending re-review.

## src/gadget.rs

Findings: pending re-review.

## src/led.rs

Findings: pending re-review.

## src/supervisor.rs

Findings: pending re-review.
