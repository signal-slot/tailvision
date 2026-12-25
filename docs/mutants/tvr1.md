# Mutation testing: src/tvr1.rs

Tool: cargo-mutants 27.1.0 (`cargo install --locked cargo-mutants --version 27.1.0 --root "$CONNECTED_DEPS_DIR/cm"`), x86_64 host.
First measurement of this file (plan #545 never covered it). Nothing ran on a board.

Command (both runs; the "before" run used `--timeout 120`, the "after" run `--timeout 60`):

```
CARGO_PROFILE_DEV_DEBUG=0 cargo-mutants mutants --file src/tvr1.rs -j 2 -C --bin=tailvision \
    --timeout 60 --build-timeout 900 -- --bin tailvision tvr1::
```

`CARGO_TARGET_DIR` was **not** set for the measured runs. With one shared
`CARGO_TARGET_DIR` for both `-j 2` jobs, cargo-mutants gave wrong results in two
earlier attempts (stale binaries: 61 spurious timeouts, and a `4 + w*h` -> `4 - w*h`
mutant "missed" that fails 9 tests when run by hand). Each job therefore built in
its own scratch copy under `$TMPDIR`. The scoped test run (`tvr1::`) takes about 3 s.

## Totals

| | before | after |
|---|---|---|
| mutants generated | 102 | 102 |
| caught | 82 | 80 |
| missed | 4 | 0 |
| timeouts | 6 | 12 |
| unviable (do not compile) | 10 | 10 |

A timeout means the mutated test binary never finished (an endless loop in the
parser or in `has_idr`), so the mutant is detected, but only by a hang and only
after the time limit. The count rose from 6 to 12 because the new `has_idr`
test feeds the mutated loops inputs that make them spin (for example `i += 3`
-> `i *= 3` stays at 0); those six were failing fast before. No mutant survives.

## Survivors (before) and verdicts

| line (b. HEAD) | function | mutation | before | class / verdict |
|---|---|---|---|---|
| 385:34 | `Parser::complete` | `payload.len() < 4` -> `<= 4` | missed | **real gap**. A 4-byte analysis record (size 0x0, no pixels) was never fed. Killed by `analysis_frame_with_no_pixels_is_valid`. |
| 455:23 | `has_idr` | first `&&` -> `\|\|` in the start-code test | missed | **real gap**. No test had a lone `0` or `1` byte near a NAL-5 byte. Killed by `has_idr_needs_the_whole_start_code`. |
| 455:41 | `has_idr` | second `&&` -> `\|\|` | missed | **real gap**, same test. |
| 455:31 | `has_idr` | `i + 1` -> `i * 1` | missed | **real gap**, same test (`[0, 9, 1, 0x65]`: `au[i*1]` is the first zero again). |
| 274:9 | `Parser::feed` | body -> `Ok((0, None))` | timeout | caught by hang (callers loop while data remains and never advance). |
| 281:9 | `Parser::feed_inner` | body -> `Ok((0, None))` | timeout | caught by hang, same reason. |
| 299:26 | `Parser::feed_inner` | `hlen < HEADER_LEN` -> `==` / `<=` | timeout | caught by hang: a full header is never parsed or is parsed too early, and the feed loops make no progress. |
| 315:27 | `Parser::feed_inner` | `buf.len() < h.len` -> `<=` | timeout | caught by hang: a zero-length payload (`empty_stream_and_empty_payload`) never completes. |
| 461:15 | `has_idr` | `i += 1` -> `i *= 1` | timeout | caught by hang: `i` stays 0. |

The 4 real gaps are the only ones that were not detected at all. Nothing is
equivalent and nothing is device-only: the parser is pure and takes bytes.

Unviable (10; they do not compile because `Header` / `Record` / `VideoUnit` /
`AnalysisFrame` have no `Default`): `Record::into_owned` -> `Default::default()`
and the two "delete field" mutants (`data`, `luma`); `Parser::feed`,
`Parser::feed_inner` -> `Ok((0 or 1, Some(Default::default())))` (4);
`Parser::parse_header` and `Parser::complete` -> `Ok(Default::default())` (2);
`parse_header` `len as usize > max` -> `len as usize < max` (1) fails to compile, because `usize <` is parsed as the start of a generic argument.

## New tests (in `src/tvr1.rs`, `mod tests`)

Each was checked by hand against its mutant (apply the mutation, `cargo test --bin tailvision -- tvr1::`, then restore):

| test | fails against | result on original |
|---|---|---|
| `analysis_frame_with_no_pixels_is_valid` | `payload.len() <= 4` | passes |
| `has_idr_needs_the_whole_start_code` | `&&` -> `\|\|` (both), `i + 1` -> `i * 1` | passes |
| `analysis_length_must_match_exactly_in_both_directions` | (none in this run; guards the `4 + w*h` size check and its error text) | passes |

`cargo test --bin tailvision -- tvr1::` passes (17 tests). The re-measure above
(0 missed) was run on the tree with these tests.

## Production code

Unchanged. No test exposed a fault in `src/tvr1.rs`.
