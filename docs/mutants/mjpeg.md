# Mutation testing: src/mjpeg.rs

Owner of gaps: **unowned**. `src/mjpeg.rs` only repairs UVC MJPEG frames: when the DHT is missing,
it inserts the standard Huffman tables (ITU-T T.81 Annex K.3) before the first SOS. It has no
video-recording code, so open plan #495 does not own it. Its only caller is
`src/capture.rs:190` (`mjpeg::ensure_dht(&frame)`).

## Run

Host x86_64, 8 cores, 7.7 GiB RAM, debug test profile, tree at commit b1dd22d (main).

```
cargo install --locked cargo-mutants --root "$TMPDIR/tools"     # cargo-mutants 27.1.0
export PATH="$TMPDIR/tools/bin:$PATH"

# Step 1: every mutant in the file, against the mjpeg unit tests
cargo mutants --file src/mjpeg.rs -j4 --timeout 60 -o "$TMPDIR/mout1" -- --bin tailvision mjpeg::

# Step 2: the survivors of step 1, against the full, unscoped `cargo test`
RE='72:44: replace \|\||72:20: replace < with <=|84:19: replace \+= with \*=|97:19: replace \+= with [-*]=|102:24: replace \+ with \*'
cargo mutants --file src/mjpeg.rs --re "$RE" -j3 --timeout 900 -o "$TMPDIR/mout2"
```

Why two steps: the unmutated full `cargo test` takes 184 s in debug on this host. Most of that is
the `screen::` detection tests, and one of them runs past 60 s. With `--timeout 120`, the
full-suite baseline itself timed out, so no mutant was tested. Running all 41 mutants against the
full suite with a timeout long enough for the baseline would take well over an hour. Step 1
therefore scopes the tests to `mjpeg::`. The full suite is a superset of those tests, so a mutant
caught in step 1 is also caught by the full suite. Step 2 then reruns every step-1 survivor
against the full, unscoped `cargo test`. This checks whether any other test (for example through
`capture.rs`) kills it.

| Step | Mutants | Wall time | Caught | Missed | Timeout | Unviable |
|------|---------|-----------|--------|--------|---------|----------|
| 1 (scoped to `mjpeg::`) | 41 | 8 min 22 s | 35 | 3 | 3 | 0 |
| 2 (full `cargo test`, survivors only) | 6 | 33 min (baseline 85 s build + 184 s test) | 0 | 3 | 3 | 0 |

**Result: 41 mutants, 35 caught, 3 missed, 3 timeout, 0 unviable.** The full suite kills none of
the six survivors. They are the same six an earlier run of this item found on the same code.

## Survivors

| # | Location | Mutant | Result | Class | Reason |
|---|----------|--------|--------|-------|--------|
| 1 | src/mjpeg.rs:72:44 | `\|\|` -> `&&` in `frame[0] != 0xFF \|\| frame[1] != SOI` | MISSED | **real gap** | Every non-JPEG test input gets both bytes wrong (`no_soi`, text junk). No test gives a frame where only one of `FF D8` matches. With `&&`, such a frame is parsed as a JPEG and gets a DHT inserted. |
| 2 | src/mjpeg.rs:72:20 | `<` -> `<=` in `frame.len() < 4` | MISSED | equivalent | When len == 4, the original passes the guard, but the loop test `i + 4 <= len` (6 <= 4) is false at once, so the frame is returned unchanged. The mutant returns the same bytes from the guard. Output is identical for every input. |
| 3 | src/mjpeg.rs:97:19 | `i += 2` -> `i *= 2` (standalone SOI/TEM/RSTn) | MISSED | **real gap** | In `fill_bytes_and_standalone_markers_are_skipped` (`FF D8 FF FF FF 01 FF D0 FF DA ...`), the cursor reaches TEM at 4. The mutant jumps 4 -> 8, skipping the RST0 at 6, but lands exactly on the SOS, so the output is the same. Elsewhere standalone markers occur only at `i == 2` (2*2 == 2+2). No test has a standalone marker at an offset where `*2` overshoots. |
| 4 | src/mjpeg.rs:84:19 | `i += 1` -> `i *= 1` (fill byte) | TIMEOUT | not a gap (caught by hang) | `i` never moves, so any frame with an `FF FF` fill loops forever. The fill-byte tests hang and the timeout kills the mutant. |
| 5 | src/mjpeg.rs:97:19 | `i += 2` -> `i -= 2` | TIMEOUT | not a gap (caught by hang) | At `i == 2`, the cursor goes back to 0 and re-reads `FF D8` (SOI, standalone) forever. |
| 6 | src/mjpeg.rs:102:24 | `i += 2 + len` -> `i += 2 * len` | TIMEOUT | not a gap (caught by hang) | The case `FF E0 00 00` in `degenerate_inputs_pass_through_without_panic` (length 0) leaves the cursor where it is, so it loops forever. For other lengths 2*len != 2+len, and other tests fail. |

Counts by class: **real gaps 2** (#1, #3), **equivalent 1** (#2), **caught by hang 3** (#4-#6).

Note on the TIMEOUTs: they count as detected, but each costs the whole test timeout (60 s scoped,
900 s full suite), and the failure is a hang, not an assertion. A later plan could add a
bounded-time harness: run `ensure_dht` on a thread and `recv_timeout` the result. That turns them
into fast assertion failures. This is optional and not counted as a gap.

## Failing-test sketches (real gaps)

Both go into `mod tests` in `src/mjpeg.rs`. They are sketches: neither was written into the tree.
They were checked by hand against the code above.

### Gap 1 (kills #1, 72:44): `half_matching_soi_passes_through`

```rust
#[test]
fn half_matching_soi_passes_through() {
    // First byte wrong, second byte is SOI; a well-formed SOS follows.
    let a = vec![0x00, SOI, 0xFF, SOS, 0x00, 0x02, 0x11, 0x22];
    // First byte 0xFF, second byte not SOI (EOI).
    let b = vec![0xFF, 0xD9, 0xFF, SOS, 0x00, 0x02, 0x11, 0x22];
    assert_eq!(ensure_dht(&a), a);
    assert_eq!(ensure_dht(&b), b);
}
```

With `||`, both frames return unchanged from the guard. With `&&`, the guard is false for both, the
loop finds `FF DA` at offset 2, and 420 bytes are inserted. Both `assert_eq!` fail.

### Gap 2 (kills #3, 97:19): `standalone_marker_after_a_segment_is_skipped_by_two`

```rust
#[test]
fn standalone_marker_after_a_segment_is_skipped_by_two() {
    // SOI, APP0 (length 4) at 2, RST0 at 8, SOS at 10.
    let f = vec![
        0xFF, SOI,
        0xFF, 0xE0, 0x00, 0x04, 0x00, 0x00,
        0xFF, 0xD0,
        0xFF, SOS, 0x00, 0x02, 0xAA,
    ];
    let out = ensure_dht(&f);
    assert_eq!(out.len(), f.len() + 420);
    assert_eq!(&out[..10], &f[..10]);
    assert_eq!(&out[10..12], &[0xFF, DHT]);
    assert_eq!(&out[10 + 420..], &f[10..]);
}
```

Original: the cursor goes 2 -> 8 (APP0) -> 10 (RST0), and the DHT is inserted at 10. With
`i *= 2`, it goes 8 -> 16. Then `16 + 4 <= 15` is false, the frame is returned unchanged, and the
length assertion fails. (`i -= 2` would loop between 8 and 6, so it is already caught by hang.)

## Notes for the planner

- Gaps are **unowned**: no open plan owns `src/mjpeg.rs`.
- `fill_bytes_and_standalone_markers_are_skipped` checks only the length and the DHT count. Gap 2's
  test pins the insertion offset after a standalone marker.
- Nothing under `src/`, `tests/` or `Cargo.*` was changed. This file is the only change.

## Re-measured (plan #604, cargo-mutants 27.1.0)

Full report for the plan: [docs/mutation-4.md](../mutation-4.md) (written by a later item of plan #604).
Nothing ran on a board; this is a host-only measurement.

Where and how: measured by this item (docs-mjpeg-netmgr) at `dec4768` (main), x86_64 host,
cargo-mutants 27.1.0. Command:

```sh
CARGO_PROFILE_DEV_DEBUG=0 CARGO_TARGET_DIR="$TMPDIR/tgt-mjpeg" \
  cargo mutants -f src/mjpeg.rs -j 1 -C --bin=tailvision -- --bin tailvision mjpeg::
```

(with `$CONNECTED_DEPS_DIR/cm/bin` on `PATH`). The test scope is the `mjpeg::` unit tests of
the binary, as in step 1 above. Wall time 5 min, auto timeout 20 s.

| | total | caught | missed | timeout | unviable | score |
|---|------:|-------:|-------:|--------:|---------:|------:|
| before (b1dd22d, step 1 above) | 41 | 35 | 3 | 3 | 0 | 38 / 41 detected, 2 real gaps |
| after (dec4768) | 44 | 43 | 1 | 0 | 0 | 43 / 43 non-equivalent |

The same totals were reported by the plan's earlier `measure-mjpeg-netmgr` item.

What changed:

* Gap 1 (`||` -> `&&` in the SOI guard) and Gap 2 (`i += 2` -> `i *= 2` for a standalone
  marker) are caught: the sketches above are now the tests `half_matching_soi_passes_through`
  and `standalone_marker_after_a_segment_is_skipped_by_two` (commit fee30b6).
* The three old TIMEOUTs (#4 to #6) are now caught by assertions: the scan loop is bounded by
  `frame.len()` passes, so a cursor that does not move ends as a pass-through instead of
  a hang. The file has gained code since b1dd22d (the bounded loop and the `0xD9 | 0x00`
  arm for EOI and a stuffed zero), so 44 mutants are generated now instead of 41, and every new
  one is caught.

Line numbers above are from b1dd22d; the survivor is matched by function.

| function | mutation | verdict | reason |
|---|---|---|---|
| `ensure_dht` | replace `<` with `<=` in `frame.len() < 4` (74:20 at dec4768, #2 above) | equivalent | for a 4-byte frame that starts `FF D8`, the original passes the guard, but the scan loop starts at `i = 2` and stops at once (`2 + 4 > 4`), so the frame comes back unchanged. The mutant returns the same bytes from the guard. The output is identical for every input. The source comment at the guard records this. |
