# Mutation testing: src/h264_sps.rs

First measurement of this file. Plan #545 never covered it.

Tool: cargo-mutants 27.1.0 (`cargo install --locked cargo-mutants --version 27.1.0 --root "$CONNECTED_DEPS_DIR/cm"`), x86_64 host.

Nothing ran on a board. The module is a pure byte parser, and every number
below comes from host `cargo test` runs.

Command (the plan's command plus the flags noted below):

```
CARGO_PROFILE_DEV_DEBUG=0 CARGO_TARGET_DIR=$TMPDIR/tgt \
  cargo-mutants mutants --file src/h264_sps.rs -j 1 -C --bin=tailvision \
  --baseline skip --timeout 90 -- --bin tailvision h264_sps::
```

- `-j 1`, not 2. Two jobs sharing one `CARGO_TARGET_DIR` block each other on
  cargo's build-directory lock, and the blocked job shows up as a false
  `TIMEOUT`. Two jobs with separate target dirs (each scratch copy builds from
  scratch) took about 90 s a build on this machine, which was slower than one
  job with a warm shared target (5 to 20 s).
- `--baseline skip` and `--timeout 90`: cargo-mutants derives its test timeout
  from the baseline run, and on this machine a no-change `cargo test` step
  already takes 13 to 40 s of cargo overhead alone. The baseline was run by
  hand first and passes (`cargo test --bin tailvision h264_sps::`, 9 tests).
- "Before" ran on a clean checkout of `9b2e5fc` (the original 9 tests).
  "After" ran on the tree with the new tests.

## Totals

255 mutants generated.

| | before (9 tests) | after (36 tests) |
|---|---|---|
| caught | 146 | 244 |
| missed | 99 | 3 |
| timeout | 4 | 2 |
| unviable (do not compile) | 6 | 6 |

A timeout here is a mutant that makes the code loop forever, so the tests do
not finish. It counts as detected.

"After" is the full run on the tree with 36 tests (5 missed, 4 timeouts),
plus a targeted re-run (`-F` on those mutants' positions, 15 mutants) after
two further assertions went in: one for `annexb_nals` line 143 and one for the
exact `mismatches` fps boundary. The re-run caught the `143:35` and both
`470:30` mutants. It also caught `446:5` again: in the full run that one hit
a 90 s test timeout, which was load on the machine, not a hang. Its two
remaining timeouts, lines 147 and 154, are real hangs, as described below.

Unviable: `find_sps`, `parse_sps`, `parse_rbsp` -> `Ok(Default::default())`
(`Sps` has no `Default`), `parse_vui` -> `Ok(Some(Default::default()))`, and
`&&` -> `||` at `mismatches` lines 461 and 470 (let-chains).

## Before: where the 99 missed and 4 timed-out mutants sat

The nine original tests cover three fixed vectors and the happy path. Missed
mutants before, by function:

| function | missed | what was untested |
|---|---|---|
| `Sps::profile_name` | 15 | only High and Main were asserted: every other profile arm, the constraint-flag bit test (`0x80 >> n`), Constrained Baseline and Constrained High |
| `Sps::level_string` | 7 | level 1b (`level_idc == 9`, and 11 with set3 on 66/77/88) and the "not 1b" cases |
| `Sps::fps` | 2 | only one timing value (60 fps) and the zero guards |
| `annexb_nals` | 7 (+2 timeouts) | zero trimming, empty payloads, start-code detection with a non-zero middle byte |
| `Bits::bits`, `skip`, `ue`, `se` | 1, 4, 2, 13 | `se` was never decoded (the SPS test vectors have no scaling list or POC type 1), `skip` bounds, `ue` 32-bit limits |
| `skip_scaling_list` | 7 | no vector had a scaling matrix |
| `parse_rbsp` | 23 (+2 timeouts) | chroma/bit-depth limits, scaling-list counts and sizes, POC types 0/1/2/other, picture-size limits, cropping units per chroma format, crop larger than picture |
| `parse_vui` | 1 | VUI parts before the timing info |
| `mismatches` | 13 (+2 unviable) | never called by a test: size, level, profile and fps tolerance |
| `notes` | 3 | never called by a test |
| `Display for SpsError` | 1 | never formatted |

All of these were **real gaps**. A host test can observe each one with a
crafted byte vector. The tests build the vectors with a small bit writer
(`W`) and a parameter struct (`P`) in the test module. They include
emulation-prevention insertion, so the parser's `unescape` is exercised on
real escapes.

## After: every remaining survivor

| function | mutation | class | reason |
|---|---|---|---|
| `annexb_nals` (line 153) | `e > s` -> `e >= s` in the trailing-zero trim | equivalent | `s` is the payload start, so `data[s - 1]` is the `01` byte of the start code and is never `0`. With `e == s` the extra condition `data[e - 1] == 0` is false, so the loop stops at the same place. |
| `Bits::bits` (line 218) | `(v << 1) \| bit` -> `(v << 1) ^ bit` | equivalent | `v << 1` has its low bit clear, so `\|` and `^` give the same result. |
| `skip_scaling_list` (line 265) | `last + delta + 256` -> `last + delta - 256` | equivalent | The sum is reduced with `rem_euclid(256)`, and `+256` and `-256` are the same modulo 256. |
| `annexb_nals` (line 147) | `i += 3` -> `i *= 3` | caught (timeout) | `i` stays 0 when the first start code is at offset 0, so the scan never ends. |
| `annexb_nals` (line 154) | `e -= 1` -> `e /= 1` | caught (timeout) | `e` does not move, so any trailing zero loops forever. |

No survivor is device-only: the module has no I/O and no device state.

The 96 mutants that were missed before and are now caught are keyed by
function in the "Before" table above. Each function has one or more of these
tests in `h264_sps::tests`:

| function | killing tests |
|---|---|
| `Sps::profile_name` | `profile_names`, `profile_constraint_flags` |
| `Sps::level_string` | `level_strings` |
| `Sps::fps`, `Display for Sps` | `fps_from_timing`, `display_strings` |
| `Display for SpsError` | `display_strings` |
| `annexb_nals` | `annexb_splitting`, `find_sps_selection_and_errors` |
| `unescape`, `Bits::*` | `unescape_emulation_prevention`, `bit_reader_fixed_width_and_skip`, `exp_golomb_values`, `exp_golomb_limits` |
| `skip_scaling_list` | `scaling_matrix_list_counts_and_sizes` |
| `find_sps`, `parse_sps` | `find_sps_selection_and_errors`, `header_detection`, `truncation_names_the_stage` |
| `parse_rbsp` | `plain_profiles_have_no_chroma_fields`, `every_high_profile_reads_chroma_fields`, `sps_id_range`, `chroma_and_bit_depth_limits`, `scaling_matrix_list_counts_and_sizes`, `pic_order_count_types`, `picture_size_limits`, `crop_units_per_chroma_format_and_scan`, `crop_larger_than_picture_is_invalid` |
| `parse_vui` | `vui_field_combinations` |
| `mismatches` | `mismatches_none_when_it_matches`, `mismatches_each_field`, `fps_tolerance_is_half_a_percent` |
| `notes` | `notes_flag_missing_timing` |

## Production code

Unchanged. No test exposed a fault in the parser. The only edits are in
`#[cfg(test)] mod tests` of `src/h264_sps.rs`.

Note: `tests/h264_sps_cases.rs` and several other test crates include this file
through `#[path]`, so the new tests are compiled there too. Clippy
(`--all-targets -D warnings`) is clean with them.

## Checks

- `cargo test --bin tailvision h264_sps::`: 36 passed on the original code.
- `cargo test --test h264_sps_cases`: 63 passed.
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`: clean.
- `cargo build --release --target arm-unknown-linux-musleabihf` and
  `--target riscv64gc-unknown-linux-musl`: both build.
- Nothing ran on a board.
