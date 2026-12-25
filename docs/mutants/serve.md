# Mutation testing: src/file_serve.rs and src/http_serve.rs

First measurement of these two files (plan #545 never covered them).
Tool: cargo-mutants 27.1.0 (`cargo install --locked cargo-mutants --version 27.1.0 --root "$CONNECTED_DEPS_DIR/cm"`), x86_64 host.
**Nothing ran on a board.** Everything is host-only: in-memory/temp-file
reads and a local `127.0.0.1` socket.

Command (the plan's, with the second `--` that `cargo test` needs before more
than one test filter, and `CARGO_PROFILE_DEV_DEBUG=0`):

```
cargo-mutants mutants --file src/file_serve.rs --file src/http_serve.rs -j 2 -C --bin=tailvision -- --bin tailvision -- file_serve:: http_serve::
```

Without the second `--` the baseline fails (`unexpected argument 'http_serve::'`).

**How it was actually run.** A first run with `-j 2` and one shared
`CARGO_TARGET_DIR` gave wrong results (e.g. `if false` on `m.is_file()` was
"missed" although running that mutant by hand fails four tests): the two jobs
clobbered each other's test binary. Those numbers were discarded. The
reported numbers are from two parallel invocations of the same command with
`--shard 0/2` and `--shard 1/2`, `-j 1` each and a separate `CARGO_TARGET_DIR`
for each, `--no-shuffle`.

## Totals

| file | mutants | caught | missed | timeout | unviable |
|---|---|---|---|---|---|
| src/file_serve.rs, before | 112 | 93 | 11 | 1 | 7 |
| src/file_serve.rs, after | 112 | 103 | 1 | 1 | 7 |
| src/http_serve.rs, before | 20 | 1 | 4 | 0 | 15 |
| src/http_serve.rs, after | 20 | 5 | 0 | 0 | 15 |

Unviable (do not compile): the six `FileStream::poll_next` return-value
replacements, `parse_range -> Default::default()` (`Range` has no `Default`),
and the fifteen `ReadTimeoutBody::poll_frame` return-value replacements
(`Poll::new`, `Poll::from`, ... do not exist or do not type-check).

## Survivors before, and their verdict

All are in src/file_serve.rs / src/http_serve.rs; lines are at the tip
(41bfa94), before the new tests were added.

| function | mutation | verdict | test / reason |
|---|---|---|---|
| `CHUNK` (const, l.18) | `*` -> `+` (64+1024) | **real gap, now caught** | `chunk_is_64_kib`. `chunks_are_bounded` builds its size from `CHUNK` itself, so any value passed. |
| `http_date` (l.117) | `-` -> `+`, `-` -> `/`, `+` -> `-` in the year-of-era formula | **real gap, now caught** | `date_format_across_calendar_edges`: leap days (2000, 2004), 1 Mar after a leap day, 2100 (not a leap year), 23:59:59, year 9999, all checked against `date -u`. The two old cases (1970, 1994) never reach the leap-day correction. |
| `http_date` (l.121) | `-` -> `/` in the day-of-month formula | **real gap, now caught** | same test |
| `serve_file` (l.152) | guard `e.kind() == NotFound` -> `true` | **real gap, now caught** | `open_error_other_than_missing_is_500`: `<file>/child` fails with ENOTDIR and must give 500, not 404. |
| `serve_file` (l.156) | guard `m.is_file()` -> `true` | **real gap, now caught** (path handling) | `directory_is_not_served`: a directory is 404, never opened and streamed. |
| `serve_file` (l.184) | `start > 0` -> `start >= 0` | equivalent | With `start == 0` the extra `seek(SeekFrom::Start(0))` on a freshly opened file is a no-op. |
| `serve_file` (l.216) | `&&` -> `\|\|` (two places), `==` -> `!=` in the `Content-Disposition` filename sanitiser | **real gap, now caught** (header injection) | `download_name_is_made_header_safe`: `"`, `\`, newline, tab and non-ASCII become `_`, space and printable punctuation stay. |
| `serve` (http_serve.rs l.38) | body -> `()` | **real gap, now caught** | `serve_answers_over_a_local_socket_with_connect_info` (POST over `127.0.0.1`, `ConnectInfo` in the handler, body read) and `serve_closes_a_peer_that_never_finishes_its_head` (header read timeout closes the socket). |
| `ReadTimeoutBody::is_end_stream` | -> `true` / `false` | **real gap, now caught** | `wrapper_delegates_stream_end_and_size` |
| `ReadTimeoutBody::size_hint` | -> `Default::default()` | **real gap, now caught** | same test (exact size 42 must pass through) |
| `FileStream::poll_next` (l.49) | `-=` -> `/=` | caught (reported as a timeout) | `ranges` and `chunks_are_bounded` fail by hand (589939 chunks instead of 11) but the mutant makes the run exceed cargo-mutants' timeout first. It is detected, not a gap. |
| `FileStream::poll_next` (l.49) | `-=` -> `+=` | caught | `chunks_are_bounded` |

Still missing after the new tests: only the equivalent `start > 0` -> `>= 0`.

## Range parsing and traversal

The range checks (`start >= len`, `end < start`, suffix `-0`, `len == 0`,
multi-range, malformed) were already killed by `ranges`/`unsatisfiable`; the
new `parse_range_edges` pins their boundaries (`len` exactly, `len - 1`,
empty file, whitespace) directly on the parser. `serve_file` takes an already
resolved `&Path` from its caller in `main.rs`; it does no traversal check of
its own, so there is no traversal mutant in these two files (checking the
caller's path validation belongs to the `main.rs` items).

## Production code

No production code was changed; no test exposed a real fault.
