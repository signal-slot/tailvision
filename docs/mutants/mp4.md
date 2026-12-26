# Mutation testing: src/mp4.rs and src/mp4_probe.rs

First measurement of these two files (plan #545 never covered them).
Tool: cargo-mutants 27.1.0 (`cargo install --locked cargo-mutants --version 27.1.0 --root "$CONNECTED_DEPS_DIR/cm"`), x86_64 host.
Nothing ran on a board; every run and test here is host-only.

Command (same before and after):

```
CARGO_PROFILE_DEV_DEBUG=0 cargo-mutants mutants --file src/mp4.rs --file src/mp4_probe.rs \
  -j 2 -C --bin=tailvision -- --bin tailvision -- mp4:: mp4_probe::
```

Notes on the command:

- The two test filters go after a second `--`. With `-- --bin tailvision mp4:: mp4_probe::` cargo
  rejects the second filter ("unexpected argument") and the baseline fails.
- `CARGO_TARGET_DIR` is **not** set. With `-j 2` both jobs would share one target directory and
  the first run's results were unreliable (survivors that a hand-applied mutant killed). Without it
  each job builds in its own scratch copy. `$TMPDIR` was on disk, not `/tmp`.
- `tests/mp4_roundtrip.rs` also compiles `src/mp4_probe.rs` (via `#[path]`), so the new probe
  tests run there too. That test binary was not part of the mutation run.

## Totals

| | before (existing tests) | after (new tests) |
|---|---|---|
| mutants generated | 362 | 362 |
| caught | 246 | 341 |
| missed | 105 | 10 |
| timeout | 3 | 3 |
| unviable (do not compile) | 8 | 8 |

Timeouts are infinite loops (`i *= 3` or `pos *= size` never advances from 0), i.e. the mutant is
detected as a hang. Counted separately, as the tool does. Unviable: `Ok(Default::default())` for
`Mp4Writer::create`, `finish`, `parse_sps`, `probe`, `parse_moov`, `parse_trak` (no `Default`),
`delete match arm 8` in `write_access_unit` (arm `7..=9` has no `8` arm, does not compile), and
`&&` -> `||` at `mp4.rs:116` (let-chain).

Before: 105 survivors. 95 of them were killed by the new tests. Of the remaining 10, nine are
equivalent and one (the MAX_MOOV boundary) is a real gap left open. The existing tests only
covered one well-formed 40-frame file plus a few error cases for the writer, and a handful of
happy/garbage cases for the probe. Nothing exercised high-profile SPS fields, scaling lists, crop units, interlacing, POC types,
`Bits::se`, timestamp bumping, the 1-frame duration, stts run merging, or any size boundary in
`probe`.

## Tests added

`src/mp4.rs` (module `tests`): `single_frame_gets_the_nominal_duration`,
`equal_deltas_merge_and_a_change_starts_a_run`,
`timestamps_that_do_not_increase_are_bumped_by_one_tick`,
`stss_stsz_and_header_fields_for_a_small_file` (also pins `matrix()` through the tkhd offsets),
`frames_before_the_first_idr_are_dropped_even_with_params`, `avcc_tail_for_high_profiles_only`,
`split_annexb_edges`, `bit_reader_values`, `emulation_prevention_bytes_are_removed`,
`sps_chroma_formats_and_crop_units`, `sps_interlaced_doubles_height_and_vertical_crop`,
`sps_bit_depths_and_profiles`, `sps_scaling_lists_are_skipped_exactly`, `sps_poc_types`,
`sps_size_limits`. They use a small configurable SPS bit writer (`Cfg`, `Sl`).

`src/mp4_probe.rs` (module `tests`): a `Parts` builder (raw payloads of every box the probe reads)
and `parts_default_matches_the_main_fixture`, `version_1_tkhd_and_mdhd`,
`unsupported_versions_are_errors`, `non_video_tracks_are_skipped`, `sample_entry_checks`,
`stsz_bounds`, `stts_bounds_and_zero_runs`, `stss_and_chunk_offset_bounds`, `parse_header_edges`,
`top_level_box_walk`, `oversized_moov_is_refused`.

Failing-first: the "before" column is the measurement against the unchanged tests (these tests did
not exist), and the "after" run is the same command with the tests. Each of the 95 mutants moved
from missed to caught is a mutant the new tests fail on. A hand-applied check of
`finish`'s `(i + 1)` -> `(i * 1)` also fails the existing
`box_tree_gap_and_moov_after_mdat` and passes on the original code.

Production code: **unchanged.** No test exposed a real fault.

## Survivors after the new tests (10)

| line | function | mutation | class | reason |
|---|---|---|---|---|
| 333:21 | `avcc` | `\|` -> `^` (`0xfc \| chroma_format_idc`) | equivalent | `0xfc` has bits 2..7 set; `chroma_format_idc` of a valid SPS is 0..=3, which only touches bits 0..1, so `\|` and `^` agree. Differs only for an invalid idc >= 4. |
| 334:21 | `avcc` | `\|` -> `^` (`0xf8 \| (bdl-8)`) | equivalent | `bit_depth_luma-8` is 0..=6 (checked `<= 14`), inside the 3 clear low bits of `0xf8`. |
| 335:21 | `avcc` | `\|` -> `^` (chroma) | equivalent | same, for `bit_depth_chroma-8`. |
| 334:46 | `avcc` | `-` -> `+` in `bdl - 8` | equivalent | `bdl+8` and `bdl-8` differ by 16, and `0xf8 \|` masks all but the low 3 bits. |
| 335:48 | `avcc` | `-` -> `+` in `bdc - 8` | equivalent | same. |
| 356:17 | `split_annexb` | `>` -> `>=` in `while e > s && data[e-1]==0` | equivalent | With `e == s`, `data[s-1]` is the `01` of the start code (s >= 3), never 0, so the loop stops either way. |
| 404:26 | `Bits::bits` | `\|` -> `^` in `(v << 1) \| bit` | equivalent | The shifted value's low bit is 0, so `\|` and `^` agree. |
| 441:33 | `parse_sps` | `== 1` -> `!= 1` for `separate_colour_plane_flag` | equivalent | `separate` only selects `chroma_arr` 0 instead of 3, and both take the `_ => (1, 1)` arm, so the size is identical. The flag bit is still consumed in both. |
| 453:52 | `parse_sps` | `+ 256` -> `- 256` (scaling-list `next`) | equivalent | `(x+256) % 256` and `(x-256) % 256` are congruent mod 256, so `next != 0` and every later `last + delta` agree; only the sign of the Rust remainder differs. |
| 77:21 | `probe` | `body > MAX_MOOV` -> `>=` | real gap, left open | A moov body of exactly 256 MiB is accepted by the original and refused by the mutant. A test would have to read 256 MiB (`vec![0; MAX_MOOV]`), too heavy for the boards that run the suite natively. The `==` and `<` variants are killed by `oversized_moov_is_refused` (sparse file, body = MAX_MOOV + 1). A seam (`#[cfg(test)]` smaller limit) would close it; not done, no refactor without a test that needs it. |

## Caught-by-hang and unviable

| function | mutation | class |
|---|---|---|
| `split_annexb` | `i += 3` -> `*= 3`; `e -= 1` -> `/= 1` | caught (timeout, infinite loop) |
| `probe` | `pos += size` -> `*= size` | caught (timeout, infinite loop) |
| `Mp4Writer::create`, `Mp4Writer::finish`, `parse_sps`, `probe`, `parse_moov`, `parse_trak` | `Ok(Default::default())` | unviable |
| `write_access_unit` | delete match arm `8` | unviable |
| `write_access_unit` | `&&` -> `||` at line 116 (let-chain) | unviable |

## Real gaps that were open before, by function (all now caught)

| function | mutants | what pinned them |
|---|---|---|
| `Mp4Writer::write_access_unit` | `\|\|`/`&&` at the drop condition (125), `prev + 1` bump (131), `size +=` | frames-before-IDR test, bump test |
| `Mp4Writer::finish` | `TIMESCALE / 30` (161), `*rd == d` guard (189), `+ 1` in stss (204), `w << 16` / `h << 16` (251/252), `matrix()` body (320) | single-frame, run-merging and header-field tests |
| `avcc` | `\|` -> `&`, `-` -> `/` for depth fields | `avcc_tail_for_high_profiles_only` (chroma 4:2:2, luma 10 bit, chroma 11 bit) |
| `split_annexb` | `i + 3`, `i + 2`, trailing-zero trim and its arithmetic | `split_annexb_edges` |
| `Bits::bits`, `Bits::se`, `Bits::ue`, `Bits::new` | shift, sign, parity and emulation-prevention mutants | `bit_reader_values`, `emulation_prevention_bytes_are_removed` |
| `parse_sps` | scaling lists (list count, 16/64 entries, chaining of `last`), POC arms 0/1, chroma units, interlace, size guards | the `sps_*` tests |
| `probe` | loop/avail arithmetic, `seen`, first-box check, `moov.is_none()`, `is_fourcc` | `top_level_box_walk`, `oversized_moov_is_refused` |
| `parse_header` | `< 8`, `< 16`, `size < hdr`, exceeds | `parse_header_edges` |
| `u64_at`, `parse_trak` | version-1 `tkhd`/`mdhd` arms, offsets, every `count * n > len - k` bound, `avcC` length, 78-byte entry, `cnt == 0`, empty `stts` | the `Parts` tests |

Device-only gaps: none. Both files are pure byte code and the writer's only I/O is a local file.

## Follow-up: MAX_MOOV seam (mp4-moov-limit)

The one real gap left open above (`body > MAX_MOOV` -> `>=` in `probe`) is closed.

**Production change made for testability.** `MAX_MOOV` lives in `src/mp4_probe.rs`, not
`src/mp4.rs`, so the seam is there. `probe(path)` now calls a private
`probe_with_limit(path, max_moov)` with `MAX_MOOV`; the body is unchanged apart from comparing
against the parameter. Release behaviour is identical (same limit, same message). The file is
still included by `tests/mp4_roundtrip.rs` and the other `#[path]` tests; they build and pass.

**Test.** `moov_limit_boundary_is_inclusive` builds a real small file and checks that a moov body
equal to the limit is accepted, one byte over is refused ("moov box too large"), and limit + 1
is accepted. It did not compile before the seam.

**Re-check** (cargo-mutants 27.1.0, own target dir, `-F 'replace > with .* in probe_with_limit'`,
test filter `mp4_probe::`): 3 mutants, 3 caught, including the old survivor (`>` -> `>=`).
The previous totals for the rest of the two files stand (the filter `mp4::` in the task text does
not match the `mp4_probe::tests` names, so that module has to be run as `mp4_probe::`). The
mutants of `probe_with_limit` outside the `>` comparison were not re-run here; they were
covered by the original run when the code was still inside `probe`. Nothing ran on a board.
