# Mutation testing: src/mjpeg.rs

Owner of gaps: **unowned**. `src/mjpeg.rs` only repairs UVC MJPEG frames (inserts the standard DHT);
it holds no video-recording code, so open plan #495 does not own it.

## Run

```
cargo install --locked cargo-mutants --root "$TMPDIR/tools"      # cargo-mutants 27.1.0
cargo mutants --file src/mjpeg.rs -j4 --timeout 60 -o "$TMPDIR/mout" -- --bin tailvision mjpeg::
```

- Tool: cargo-mutants 27.1.0, host x86_64, debug profile.
- Test scope: only the unit tests of `mjpeg::` (`--bin tailvision mjpeg::`), not the full `cargo test`.
  Reason: no file under `tests/` mentions mjpeg, and an unscoped first attempt (full `cargo test`,
  release) took about 2 min per mutant because every mutant rebuilt and re-ran all integration tests
  (aborted after 9 of 41 mutants, all caught). Other `src/` modules do not call `mjpeg::` in a way
  those tests could assert on, so scoping loses nothing for this file.
- Wall time of the scoped run: 7 min 12 s (baseline build 51 s; `-j4`, 8 cores).
- Mutants: 41 generated, 41 tested. **35 caught, 3 missed, 3 timeout, 0 unviable.**

## Survivors

| # | Location | Mutant | Result | Class | Reason |
|---|----------|--------|--------|-------|--------|
| 1 | src/mjpeg.rs:72:44 | `\|\|` -> `&&` in the guard `frame[0] != 0xFF \|\| frame[1] != SOI` | MISSED | **real gap** | No test has a frame whose first byte is wrong but whose second byte is `0xD8` (or the reverse). With `&&` such input is parsed as a JPEG and gets a DHT inserted instead of passing through. |
| 2 | src/mjpeg.rs:72:20 | `<` -> `<=` in `frame.len() < 4` | MISSED | equivalent | A 4-byte frame passes the guard with `<`, then the loop condition `i + 4 <= len` (2 + 4 <= 4) is false and the frame is returned unchanged. Output is the same for len == 4. |
| 3 | src/mjpeg.rs:97:19 | `i += 2` -> `i *= 2` (standalone markers SOI/0x01/RSTn) | MISSED | **real gap** | `i` is 2 at the only point where the tests skip a standalone marker, and 2*2 == 2+2. Existing tests also assert only length and DHT count, not the insertion offset, so skipping to a wrong offset goes unnoticed. |
| 4 | src/mjpeg.rs:84:19 | `i += 1` -> `i *= 1` (fill byte) | TIMEOUT | equivalent (detected) | `i` never advances, so the loop spins forever. Any test that has a `FF FF` fill byte hangs, i.e. the mutant is detected by hang, not by an assertion. Not a gap. |
| 5 | src/mjpeg.rs:97:19 | `i += 2` -> `i -= 2` | TIMEOUT | equivalent (detected) | `i` goes backwards and re-reads the same markers forever; detected by hang. |
| 6 | src/mjpeg.rs:102:24 | `i += 2 + len` -> `i += 2 * len` | TIMEOUT | equivalent (detected) | For a segment with length field 0 the cursor does not advance, so the zero-length case in `degenerate_inputs_pass_through_without_panic` spins forever (for larger lengths 2*len differs from 2+len and other tests fail); detected by hang. |

Counts by class: real gaps 2 (#1, #3); equivalent 1 (#2); detected-by-hang 3 (#4-#6).

Note on the three TIMEOUTs: they are caught only because the test run hangs until cargo-mutants'
60 s timeout. That is a detection, but a slow and unclear one. If a faster, cleaner failure is wanted,
a test that runs `ensure_dht` on a thread with a deadline would turn them into assertion failures.
This is optional and is not counted as a gap.

## Failing-test sketches (real gaps)

Both go into `mod tests` in `src/mjpeg.rs`. They are sketches; none has been written or run.

### Gap 1: `ensure_dht_rejects_wrong_soi_byte_pair` (kills #1, line 72:44)

```rust
#[test]
fn wrong_soi_pair_passes_through_even_if_one_byte_matches() {
    // Valid-looking scan after a bad start: first byte wrong, second == SOI.
    let a = vec![0x00, SOI, 0xFF, SOS, 0x00, 0x02, 0x11, 0x22];
    // First byte == 0xFF, second byte not SOI (EOI here).
    let b = vec![0xFF, 0xD9, 0xFF, SOS, 0x00, 0x02, 0x11, 0x22];
    assert_eq!(ensure_dht(&a), a);
    assert_eq!(ensure_dht(&b), b);
}
```

Expected under `||`: both returned unchanged. Under the `&&` mutant both get 420 bytes inserted
before the SOS, so `assert_eq!` fails.

### Gap 2: `standalone_marker_after_a_segment_is_skipped_to_the_right_offset` (kills #3, line 97:19)

```rust
#[test]
fn standalone_marker_after_a_segment_is_skipped_to_the_right_offset() {
    // SOI, APP0 (len 4), RST0 at offset 8 (i != 2), then SOS.
    let f = vec![
        0xFF, SOI,
        0xFF, 0xE0, 0x00, 0x04, 0x00, 0x00,
        0xFF, 0xD0,
        0xFF, SOS, 0x00, 0x02, 0xAA,
    ];
    let out = ensure_dht(&f);
    assert_eq!(out.len(), f.len() + 420);
    // DHT goes directly before SOS at offset 10, after the RST0 marker.
    assert_eq!(&out[..10], &f[..10]);
    assert_eq!(&out[10..12], &[0xFF, DHT]);
    assert_eq!(&out[10 + 420..], &f[10..]);
}
```

Expected: the DHT is inserted at offset 10. With `i *= 2`, `i` goes 8 -> 16, past the end, so the
frame is returned unchanged and the length assertion fails. (`i -= 2` and other arithmetic variants
also fail here.)

## Notes for the planner

- `fill_bytes_and_standalone_markers_are_skipped` and `fill_bytes_between_markers_are_skipped` check
  only length and DHT count (the second also checks position, but only for fill bytes), so they leave
  the standalone-marker offset (#3) unpinned. Gap 2 fixes that.
- No code was changed; only this file was added.
