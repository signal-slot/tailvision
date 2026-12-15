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
