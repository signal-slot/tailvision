# Fuzzing

**Host only.** Every target below runs on an x86_64 Linux host with no
camera, no screen, no radio, no USB gadget and no board. A result here says
nothing about behaviour on a Raspberry Pi or a LicheeRV Nano.

The fuzz targets live in `fuzz/`, a cargo-fuzz package with its own
workspace and its own `Cargo.lock`. It is not part of the root package, so
the project gate (`cargo fmt --check`, `cargo clippy --all-targets -- -D
warnings`, `cargo test`, the two release cross builds) and the root
`Cargo.lock` do not see it.

tailvision is a binary crate without a `lib.rs`. `fuzz/src/lib.rs`
`include!`s `src/main.rs`, so the support library is a second copy of the
whole crate; its `api` module is what the targets call. Its `[dependencies]`
must follow the root `Cargo.toml`. The only hooks in `src/` are visibility
changes: `pub(crate) mod wpa` in `src/netmgr.rs`, and the wpa parsers and
`Network` (with its fields) made `pub`. In `src/main.rs`, the crate doc comment `//!` became
`//`, because `include!` does not accept inner doc comments.

## Targets

| target | input | what it checks |
|---|---|---|
| `mjpeg_dht` | bytes | `mjpeg::ensure_dht`: no panic, output never shorter than the input |
| `config_load` | bytes written as `config.json` | `config::Store::load` as at start-up; a config that loads saves and loads again unchanged |
| `wpa_parse` | text (lossy UTF-8) | `netmgr/wpa.rs`: `parse_conf`, `render_conf` round trip, `decode_conf_ssid`, `decode_cli`, `status_field`, `state_of`, `parse_scan_results` (sorted, signal ≤ 100), `network_block` from `"ssid\npsk"` parses back to that SSID |
| `screen_detect` | `[w-1, h-1]` (mod 96), 16 bytes of region `f32`s, RGB pixels | `find_screen_quad`, `find_screen_quads`, `find_all_screens`, `detect`, `detect_all`, `detect_in` (no lens): no panic, every corner finite |
| `tvr1` | byte 0 mod 16 = k, k chunk-size bytes, then a TVR1 stream | `tvr1::Parser` fed in those chunks: no panic, `feed` progress and `used <= len`, `records()` counts the returned records, records, feed error and `finish()` equal to a one-chunk feed, limits, order (info first, end last), `Poisoned` after an error |
| `mp4_probe` | byte 0 bit 0 clear: the rest is a file; set: parameters of a round trip (w, h, n, then per frame flags, pts step, payload length) | `mp4_probe::probe` on arbitrary files: no panic, no hang, no allocation beyond the moov limit (`-rss_limit_mb=2048`), an Ok `Mp4Info` is finite, non-negative and bounded by the file length; round trip: a baseline-profile stream through `mp4::Mp4Writer`, then `probe` reads back size, sample and sync counts, duration (±1 µs), `co64`, file length |
| `mcp_args` | `<tool>\n<arguments JSON>` | in process: serde decoding of the tool's `*Params` as rmcp does it, `Camera::screen_request`, `touch.rs` mapping (`screenshot_to_screen`, `frame_to_screen`, `to_digitizer` ≤ `TOUCH_MAX`), `gadget.rs` `ascii_to_usage`, `key_name_to_usage`, `parse_modifiers` |
| `mcp_http` | `<tool>\n<arguments>` | the real binary on loopback: one `tools/call` per input on an initialised MCP session, with the Bearer key |
| `http_api` | a raw HTTP request; `$KEY` and `$PORT` are replaced | the real binary on loopback: the router of `src/main.rs`, the key gate, `/mcp`, the fallback |

For `mcp_args` and `mcp_http`, an unknown tool name on the first line picks
a tool by the input's first byte.

`mcp_http` and `http_api` start `tailvision` once per fuzzing process
(`fuzz/src/child.rs`), the way `tests/http_surface.rs` does. They use a free
port on 127.0.0.1, a state dir under `$TMPDIR`, `--no-hotspot --no-led
--no-gadget`, and a Wi-Fi interface and video device that do not exist. The
binary is `$TAILVISION_BIN`, or else `target/debug/tailvision` from a
`cargo build` at the repository root. An input fails when the child exits,
prints `panicked`, or stops answering: no response head within
`$TAILVISION_FUZZ_TIMEOUT_MS` (default 5000), and then no answer to a probe
either. The child is not instrumented, so libFuzzer's coverage covers only
the client side of these two targets. They mutate the seeds without
coverage guidance. From loopback the setup page and `/api/*` answer 403
before any handler runs, so those handlers are not reached.

Seeds are in `fuzz/seeds/<target>/`. They include a JPEG with and without
DHT, the `config.json` shapes from the `src/config.rs` tests, the `wpa_cli`
samples from the `wpa.rs` tests, small synthetic and downscaled fixture
frames, valid tool arguments, and one request per route.

## Setup

```
fuzz/setup.sh                 # idempotent; nightly + cargo-fuzz under $CONNECTED_DEPS_DIR
eval "$(fuzz/setup.sh)"       # also export RUSTUP_HOME, CARGO_HOME, PATH for this shell
```

The script installs rustup (when that `CARGO_HOME` has none), the nightly
toolchain (minimal profile) and `cargo-fuzz` into `$CONNECTED_DEPS_DIR/rustup`
and `$CONNECTED_DEPS_DIR/cargo`. To use another directory, set
`FUZZ_DEPS_DIR`. The script never installs into `~/.rustup`, `~/.cargo` or
`/tmp`. Run the project gate in a shell without these exports.

**Run cargo fuzz from `fuzz/`.** The repository's `.cargo/config.toml`
gives the release profile fat LTO, and with ASan and SanitizerCoverage that
fails to link (`undefined symbol: __sancov_gen_*`). `fuzz/.cargo/config.toml`
overrides the profile, but cargo reads it only when the current directory is
`fuzz/` or below.

## Running

```
cargo build                   # at the root: the binary for mcp_http and http_api
cd fuzz
cargo +nightly fuzz list
cargo +nightly fuzz build
mkdir -p corpus/<t>
cargo +nightly fuzz run <t> corpus/<t> seeds/<t> -- \
    -max_total_time=900 -timeout=10 -rss_limit_mb=2048
```

New inputs go into the first corpus directory, so name `corpus/<t>` first
(it is ignored by git) and keep `seeds/<t>` read-only. Crashes and timeouts
are written to `artifacts/<t>/`. To reproduce one:

```
cargo +nightly fuzz run <t> artifacts/<t>/crash-…
```

## Minimising

```
cargo +nightly fuzz tmin <t> artifacts/<t>/crash-…      # writes minimized-from-…
cargo +nightly fuzz cmin <t> corpus/<t>                 # shrink a corpus
```

## From finding to test

`tests/fuzz_regressions.rs` `include!`s `src/main.rs`, like the fuzz
library, so its submodules reach private parsers. It runs in the normal
`cargo test`. The unit tests of `src/` compile and run there a second time.
There is one submodule per target, `tests/fuzz_regressions/reg_<t>.rs`. Its
`run(data)` makes the same calls and assertions as the target, and its
`seeds_pass` test feeds `fuzz/seeds/<t>/` through `run`. The two HTTP
submodules start the binary through `support.rs`, which includes
`fuzz/src/child.rs`. For a finding:

1. Minimise it with `cargo fuzz tmin`.
2. Add a `#[test]` to `reg_<t>.rs` that calls `run` with the minimised
   bytes, as a byte string literal. Name the test after the defect.
3. If the fix is in a file that an open plan is still changing, mark the test
   `#[ignore = "…"]` and paste the panic message and the stack into a
   comment. Remove the `ignore` together with the fix.
4. When `run` in the target and `run` in the test differ, change both.

## Results

Host-only. Commit = the tree that was fuzzed. Seconds = `-max_total_time`.

| target | commit | seconds | execs | findings | status |
|---|---|---|---|---|---|
| `mjpeg_dht` | `f0b8b6e` | 900 | 332,420,890 (~369k/s); cov 104, ft 214, corpus 77 | 0 crashes, 0 hangs, 0 OOM | clean; no re-run after #487 (open) |
| `config_load` | `61d2c6013c58` | 900 | 3,553,580 (~3,944/s); cov 1851, ft 5498 | an earlier run found a non-finite `camera_lock` float (`gain`, `lens_position`, `awb_gains`) that overflowed; this run: 0 crashes, 0 hangs, 0 OOM | overflow fixed by fix-config-camera-lock (668c817: rejected at load); test `reg_config_load` passes; run confirms it |
| `wpa_parse` | `e667af5` | 900 (901 measured) | 3,188,393; cov 1422, ft 7172, corpus 1986 | first run: bugs A–E (A `decode_conf_ssid` char-boundary panic, B `quality()` overflow, C hostapd config newline injection, D SSID length, E unterminated block); this run: 0 crashes, 0 hangs | A, B fixed by fix-wpa-panics (7be5a15); C, D, E by fix-wpa-validation (3f7f180). A 120 s smoke run after the fix hit a check in the harness (`networnetwork={` mid-line), not a parser bug; fixed in the harness |
| `screen_detect` | not recorded (the timeouts below came from runs at `c24e56c` and `db91b0c`) | 900 | 497 (too few to count the absence of crashes or non-finite corners as evidence); non-finite corner count not recorded | two timeouts: a 96x48 frame (> 10 s) and a 96x72 frame (~21 s, a second artifact `b52b014d` has the same stack) in `screen_candidates` `erode` / `distance_transform`, `src/screen.rs:579` | ignored, pending plan #472 (see the list below). `slow_96x48_stripes` has no symbolised stack and may be another bug. The 96x72 case is not minimised |
| `mcp_args` | `4acef50` | 900 (901 measured) | 13,362,635 (~14.8k/s); cov 4960, ft 12032, corpus 2374 | 0 crashes, 0 timeouts, 0 OOM. An earlier run hit a NaN quad corner that made `Projection::from_control_points` (nalgebra SVD) hang in `ScreenGeometry::frame_to_screen` (11 s timeout) | clean; the NaN-corner hang is fixed by fix-touch-nan (non-finite corners are rejected with an error; `nan_corners_hang_frame_to_screen` is no longer ignored). The target still skips non-finite corners before the call, so it does not reach the new error. Only the pure mapping functions are fuzzed; the real `Gadget::type_text` and `press_key` need hardware and were not run |
| `mcp_http` | `393c8f6` | 901 | 608,452 (~675/s); cov 1474, ft 4533, corpus 1087 | 0 crashes, 0 libFuzzer timeouts, 0 OOM; 73 harness head timeouts ("no response head within 5 s") in this run, 77 in an earlier one. A later settle item (mcp-http-timeouts) could not reproduce them: 20 fresh-server seed replays, 5 under load, and a 120 s stress of 24,112 `tools/call` under load, all with 0 timeouts. The timeout inputs were not saved, so the replay used the seeds and a `tools/call` loop, not the exact inputs | not a finding: not reproducible, no test. Re-open only if a later run records a timeout together with its input (4a329dd) |
| `http_api` | `11ee547` | 900 | 48,511 (~53/s); cov 1502, ft 4221, corpus 493 | 0 crashes, 0 hangs, 0 OOM. The run first stopped on a stale check (421 vs 403, Host gate); `check()` now accepts 421 and `malformed_host_gets_421_not_403` covers it | clean; re-run if #491 changes the `web.rs` gate order (`http_api_check.rs` `foreign_host` and `malformed_host_gets_421_not_403` would need updating together) |
| `tvr1` | `5a4224a6accc` | 900 (901 measured) | 38,939,092 (~43.2k/s); cov 2415, ft 6488, corpus 2668 | 0 crashes, 0 hangs, 0 OOM | clean; new target (2027-01). `fuzz/src/lib.rs` `Camera` literal updated (`lock` became `queue`) so the library builds at this tip |
| `mp4_probe` | `6dc0aba8dfc1` | 900 (901 measured) | 957,465 (~1.06k/s); cov 1372, ft 3423, corpus 277 | 0 crashes, 0 hangs, 0 OOM | clean; new target (2027-01). Scratch file under `std::env::temp_dir()` |

All results are host-only and claim nothing about behaviour on a board.
`mcp_http` and `http_api` run the child without instrumentation, so
coverage numbers do not apply to them. "not recorded" means the number was
not kept by the run's handoff or commit message; it was not re-measured.

### Findings still open

These are the ignored tests of `cargo test --test fuzz_regressions --
--ignored --list` (6 tests). The first two are fuzz findings; the others are
ignored tests of `src/` that the regression crate includes a second time.

- `reg_screen_detect::slow_96x48_stripes`: detection takes over 10 s on a
  96x48 frame in `src/screen.rs`. Ignored pending plan #472.
- `reg_screen_detect::slow_96x72_erode`: a 96x72 frame takes over 20 s in
  `screen_candidates` erode (`src/screen.rs:579`). Ignored pending plan #472.
- `gadget::e2e_tests::gadget_end_to_end_on_dummy_udc`: not a fuzz finding;
  needs configfs and dummy_udc (`TAILVISION_GADGET_E2E=1` in the qemu guest).
- `screen::tests::dump_region`, `screen::tests::dump_scene`: not checks;
  debug dumps run by hand with `TV_SCENE`.
- `screen::timing_tests::tv02_timing`: not a fuzz finding; timing, run with
  `--release`.

The ignored tests do not run in `cargo test`; each fuzz finding above
fails until its fix lands (#472).
