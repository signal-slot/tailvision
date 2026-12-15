# Release binary footprint and reproducibility

Date: 2026-12-15. Commit: `b1dd22d` (main). Host-only: nothing was run on a board,
nothing in `Cargo.toml`, `Cargo.lock`, `.cargo/config.toml` or `src/` was changed. Every
size experiment below used a throwaway copy of the tree and `--config` overrides.

Toolchain (host x86_64-unknown-linux-gnu, 8 cores):

| Tool | Version |
|---|---|
| rustc | 1.100.1 (20ddd0171 2026-11-25), LLVM bundled with it |
| cargo | 1.100.1 (3acc79c0c 2026-11-05) |
| targets | `arm-unknown-linux-musleabihf` (Pi Zero), `riscv64gc-unknown-linux-musl` (LicheeRV Nano), both linked with `rust-lld` per `.cargo/config.toml` |
| llvm-size | from `rustup component add llvm-tools` |
| cargo-bloat | 0.12.1 (`cargo install --root $CONNECTED_DEPS_DIR/cargo-bloat`) |
| diffoscope | not installed (not needed: the builds were identical) |

Profile in effect (unchanged): `strip=true`, `lto="fat"`, `codegen-units=1`,
`opt-level="s"`, with `opt-level=3` for the `tailvision` package. No `panic=` setting, so
unwinding.

## 1. Reproducibility

Method: `git archive HEAD` extracted twice, to `$TMPDIR/a/tailvision` and
`$TMPDIR/b/tailvision-other`; each with its own clean `CARGO_TARGET_DIR` inside the copy;
`cargo build --release --target <t> --locked`. Same user, same `$HOME` / `CARGO_HOME`.

| Target | Build | Source path | Wall time | Size (bytes) | sha256 |
|---|---|---|---|---|---|
| arm | A | `…/a/tailvision` | 217 s | 6 996 416 | `5cf32248300bb1431a4f585303ffdcfe0d372861467479873a0157c6b84ec5e3` |
| arm | B | `…/b/tailvision-other` | 217 s | 6 996 416 | `5cf32248300bb1431a4f585303ffdcfe0d372861467479873a0157c6b84ec5e3` |
| riscv64 | A | `…/a/tailvision` | 193 s | 6 580 024 | `2b6632ee1395571d5b4158324f2641a12ba1d3b7ffc02bca0ad56bac3133cf25` |
| riscv64 | B | `…/b/tailvision-other` | 242 s | 6 580 024 | `2b6632ee1395571d5b4158324f2641a12ba1d3b7ffc02bca0ad56bac3133cf25` |

(Times include cold dependency compilation on a shared machine; cargo-bloat and an
`rustup component add` ran alongside the first pair, so treat them as ±20 %.)

**Result: both targets are bit-identical across the two clean builds**, with different
source paths and different target dirs. `cmp` reports no difference. There is no
`.note.gnu.build-id` in either binary, so nothing derived from paths or time.

Why the source path does not leak: the package's own panic/location strings are relative
(`src/…`), and std's are already remapped to `/rustc/<commit>/…`.

What does leak: **the cargo registry path**. `strings` finds 388 absolute
`/home/orion/.cargo/registry/src/index.crates.io-…/<crate>/src/….rs` strings (panic
locations of dependencies) in each binary. The build is therefore reproducible only for
the same `CARGO_HOME`. Test (arm only, offline copy of the registry at another path):

| Build | CARGO_HOME / src path | RUSTFLAGS | Size | sha256 |
|---|---|---|---|---|
| X | `$TMPDIR/ch2`, `…/d/third` | config flags only | 7 006 648 | `4bff5ee959e6b9e9058c93aeaeab5a3679ad2e02718dac19952c3b046ac8fc5d` |
| Y | `$TMPDIR/ch2`, `…/d/third` | + remap | 6 988 616 | `b8af47569f67eaa7ae59b19d90abaefa8477d6c21d455d202e23229fe38fe60d` |
| Z | `~/.cargo`, `…/e/fourth` | + remap | 6 988 616 | `b8af47569f67eaa7ae59b19d90abaefa8477d6c21d455d202e23229fe38fe60d` |

- X differs from A/B (different size, 5.8 M differing bytes after the first shift): moving
  `CARGO_HOME` alone breaks reproducibility.
- Y == Z: with the flags below the output no longer depends on `CARGO_HOME` or the source
  path. Remapping also shrinks the binary by about 18 KB (shorter path strings).
- `strings Z | grep home/orion` finds nothing.

Proposal (not applied): reproducible release builds need the config's rustflags repeated
plus remap flags, e.g. for arm
`CARGO_TARGET_ARM_UNKNOWN_LINUX_MUSLEABIHF_RUSTFLAGS="-C linker-flavor=ld.lld -C link-self-contained=yes -C target-feature=+crt-static -C target-cpu=arm1176jzf-s --remap-path-prefix=$CARGO_HOME/registry/src=/cargo-registry --remap-path-prefix=$PWD=/src"`
(the env var replaces the config's rustflags, so they must be repeated; riscv: same
without `target-cpu`). It would be cleaner as a `[build] rustflags`-style entry using
`--config` in the deploy script, since `.cargo/config.toml` cannot expand `$CARGO_HOME`.
Note that this changes the sha256 of every release from the current one (the Pi's
installed binary hash will not match a rebuild with it).

## 2. Footprint

Sizes of the stripped release binaries (arm 6 996 416 B = 6.67 MiB; riscv64
6 580 024 B = 6.28 MiB), from `llvm-size -A`:

| Section | arm (B) | riscv64 (B) |
|---|---|---|
| `.text` | 5 932 048 | 4 687 736 |
| `.rodata` | 434 977 | 502 585 |
| unwind tables (`.ARM.extab`+`.ARM.exidx` / `.gcc_except_table`+`.eh_frame`+`.eh_frame_hdr`) | 378 348 | 1 069 340 |
| `.data` | 135 904 | 139 928 |
| `.data.rel.ro` | 113 052 | 176 360 |
| `.bss` | 2 312 | 6 248 (+136 `.sbss`) |
| `.got` + `.relro_padding` | 1 740 | 1 368 |

Berkeley view (`llvm-size`): arm text 6 745 413 / data 249 352 / bss 4 168; riscv64 text
6 260 185 / data 316 736 / bss 8 072. The static data is small; the footprint is code and
unwind tables. riscv64 spends 1.07 MB (16 %) on unwind tables against 0.38 MB on arm,
which is why `panic=abort` pays more there (section 3).

Per-crate and per-function sizes come from cargo-bloat on an unstripped build
(`--config profile.release.package.tailvision.strip=false` plus
`CARGO_PROFILE_RELEASE_STRIP=false`; cargo-bloat only forwards one `--config`, so the
package override is the config and the profile strip is the env var). `.text` of the
unstripped binary is 5.7 MiB (arm) and 4.5 MiB (riscv64); sizes are cargo-bloat's
symbol-prefix attribution ("guesswork" in its own words), and generics are attributed to
the crate that defines them, not to the crate that instantiates them.

### Top crates by `.text`

| # | Crate | arm | % | riscv64 | % |
|---|---|---|---|---|---|
| 1 | rmcp | 1.2 MiB | 20.9 | 949 KiB | 20.7 |
| 2 | std | 1013 KiB | 17.5 | 807 KiB | 17.6 |
| 3 | image | 665 KiB | 11.5 | 526 KiB | 11.5 |
| 4 | tailvision | 627 KiB | 10.8 | 496 KiB | 10.8 |
| 5 | tokio | 365 KiB | 6.3 | 267 KiB | 5.8 |
| 6 | clap_builder | 177 KiB | 3.0 | 132 KiB | 2.9 |
| 7 | serde_core | 154 KiB | 2.7 | 120 KiB | 2.6 |
| 8 | axum | 138 KiB | 2.4 | 108 KiB | 2.4 |
| 9 | regex_automata | 122 KiB | 2.1 | 102 KiB | 2.2 |
| 10 | regex_syntax | 113 KiB | 2.0 | 91 KiB | 2.0 |
| 11 | serde_json | 106 KiB | 1.8 | 80 KiB | 1.7 |
| 12 | tracing_subscriber | 97 KiB | 1.7 | 82 KiB | 1.8 |
| 13 | jpeg_encoder | 82 KiB | 1.4 | 62 KiB | 1.4 |
| 14 | hyper | 81 KiB | 1.4 | 58 KiB | 1.3 |
| 15 | exr | 63 KiB | 1.1 | 49 KiB | 1.1 |
| 16 | tiff | 51 KiB | 0.9 | 37 KiB | 0.8 |
| 17 | image_webp | 44 KiB | 0.8 | 34 KiB | 0.7 |
| 18 | schemars | 43 KiB | 0.7 | 34 KiB | 0.7 |
| 19 | rayon_core | 40 KiB | 0.7 | 29 KiB | 0.6 |
| 20 | imageproc | 33 KiB | 0.6 | 24 KiB | 0.5 |
| | 68/67 more crates | 186 KiB | 3.2 | 146 KiB | 3.2 |

`[Unknown]` (119/120 KiB) is C code: musl libc and libunwind.

### Top functions by `.text`

arm (cargo-bloat `-n 40`; first 12 shown, the other 9 000+ functions are 81.7 % of `.text`):

| Size | Crate | Function |
|---|---|---|
| 94.7 KiB | tailvision | `main::{closure#0}` (the whole server `main` future) |
| 54.2 KiB | rmcp | `<ClientRequest as Serialize>::serialize` (client-side message types, unused by a server) |
| 53.4 KiB | rmcp | `serve_inner::<RoleServer, NegotiatingStatelessHttpService<…>, OneshotTransport>` |
| 52.2 KiB | rmcp | `serve_inner::<RoleServer, TailvisionServer, WorkerTransport<…>>` |
| 46.9 KiB | image | `ImageReader::make_decoder` (references every enabled decoder) |
| 41.0 KiB | tailvision | `<Cli as clap::Args>::augment_args` |
| 36.9 KiB | hyper_util | `UpgradeableConnection<…>::poll` |
| 35.0 KiB | rmcp | `LocalSessionWorker::run::{closure}` |
| 33.8 KiB | rmcp | `<TailvisionServer as Service>::handle_request::{closure}` |
| 33.3 KiB | tailvision | `supervisor::run::{closure#0}` |
| 29.0 KiB | rmcp | `StreamableHttpService::handle_post::{closure}` |
| 28.2 KiB | tailvision | `screen::screen_candidates` |

riscv64 (same ranking; first 12):

| Size | Crate | Function |
|---|---|---|
| 83.6 KiB | tailvision | `main::{closure#0}` |
| 45.0 KiB | rmcp | `<ClientRequest as Serialize>::serialize` |
| 43.7 KiB | image | `ImageReader::make_decoder` |
| 39.8 KiB | rmcp | `serve_inner::<…NegotiatingStatelessHttpService…>` |
| 39.5 KiB | rmcp | `serve_inner::<…TailvisionServer…WorkerTransport…>` |
| 37.7 KiB | tailvision | `<Cli as clap::Args>::augment_args` |
| 36.7 KiB | image | `image_webp::vp8::Vp8Decoder::loop_filter` |
| 30.2 KiB | hyper_util | `UpgradeableConnection<…>::poll` |
| 27.7 KiB | rmcp | `TailvisionServer::handle_request::{closure}` |
| 27.6 KiB | rmcp | `LocalSessionWorker::run::{closure}` |
| 26.2 KiB | rmcp | `StreamableHttpService::handle_post::{closure}` |
| 24.7 KiB | tailvision | `supervisor::run::{closure#0}` |

No single function dominates (the biggest is 1.6 % of `.text`); the footprint is breadth.
Full tables are reproducible with the commands above.

### Largest dependencies and where they come from

Crate groups by size (sum of the table above): **rmcp** (~1 MiB, the MCP SDK; with its
serde-generated message types for both client and server roles), **std** (not
removable on stable), **image** (decoders for formats the program never opens), **tokio**,
**clap**, the **regex** pair, **serde**, **axum/hyper**.

- **image (~0.9 MiB with exr, tiff, image_webp, png, zune_jpeg, rayon_core)**:
  `Cargo.toml` already says `image = { default-features = false, features = ["png",
  "jpeg"] }`, but `imageproc 0.27` has `default = ["rayon", "image/default", "text",
  "fft"]` (`cargo tree -e features -i image`), so Cargo's feature unification turns the
  full `image` default set back on: avif (`ravif`/`rav1e`, compiled but dropped by LTO as
  no encoder is referenced), exr, tiff, webp, bmp, dds, gif, hdr, ico, pnm, qoi, tga, plus
  `rayon`. `ImageReader::make_decoder` then keeps every decoder alive. The source only
  uses `image::load_from_memory_with_format(.., Jpeg)`, `RgbImage`/`GrayImage`,
  `imageops` and imageproc's `canny`, `gaussian_blur_f32`, `warp_with`.
- **regex_automata + regex_syntax (~235 KiB)**: via `tracing-subscriber`'s `env-filter`
  feature (matchers → regex). `src/main.rs:844` uses `EnvFilter::try_from_default_env`.
- **rmcp**: features in effect are `server`, `macros`, `base64`, `schemars`, `uuid`,
  `tower`, `transport-async-rw`, `transport-worker`,
  `transport-streamable-http-server(-session)`; all pulled by the two features requested
  in `Cargo.toml` and rmcp's own defaults.
- **tokio**: already trimmed to the eight features listed in `Cargo.toml`; no
  `net`/`io-std` by hand (`net` arrives via axum/hyper). Nothing to remove.
- **clap**: `derive` only; `clap_builder` is 130–177 KiB, `augment_args` alone ~40 KiB.
- Duplicate crate versions (`cargo tree -d`): `miniz_oxide 0.8.9` (exr) and `0.9.1`
  (flate2 → png/tiff) — both go away together with exr/tiff; `pastey 0.1.1/0.2.3` and the
  second `memchr` are proc-macro/build-host copies and cost no target bytes.
  Dependency count: 258 unique crates in the normal tree.

## 3. Proposals (none applied)

All "measured" rows are single throwaway builds from `b/tailvision-other` (or a copy
with the one Cargo.toml edit), stripped release profile otherwise as committed, compared
with the baseline sizes in section 1 (arm 6 996 416 B, riscv64 6 580 024 B). Builds
succeeded; **no tests were run on the modified variants**.

| # | Change | Size effect arm / riscv64 | Basis | Risk |
|---|---|---|---|---|
| 1 | `imageproc = { version = "0.27", default-features = false }` in Cargo.toml (stops `image/default` + `rayon` + `text` + `fft` unification; the used API compiled unchanged; lock shrinks, `zune-inflate`, `zerocopy`, etc. drop) | **−1 333 472 B (−19.1 %) / −1 229 992 B (−18.7 %)** | measured | Low for size. Needs the tests/screen pipeline re-run: the `rayon` feature (parallel imageproc loops) goes away — no effect on the single-core Zero W/C906 but verify detection timings; `text`/`fft` are unused by the current `src/`. Touches Cargo.toml only (and the lock). |
| 2 | `[profile.release] panic = "abort"` | **−883 760 B (−12.6 %) / −1 069 000 B (−16.2 %)** | measured | `grep -rn "catch_unwind\|unwind\|JoinError\|is_panic" src` finds nothing, so no code relies on unwinding. But tokio/axum/hyper currently turn a panic in a spawned task or request handler into a dropped task/connection while the process keeps serving; with abort the whole daemon dies and relies on the supervisor/systemd restart (a gadget/camera glitch becomes a restart, in-flight USB HID state is lost). `cargo test` keeps unwinding regardless. Behaviour change: decide deliberately. |
| 3 | `opt-level = "s"` for the `tailvision` package (remove the `=3` override) | −1 391 248 B (−19.9 %) / −1 257 504 B (−19.1 %) | measured | **Regresses the C906**: the comment in `Cargo.toml` measures detection 3.0 s vs 1.8 s (1.7x slower); the same is likely on the ARM1176. Not recommended; recorded because it shows how much of the binary is `opt-level=3` inlining of generic image code (tailvision's own `.text` is only ~0.6 MiB; the rest is dependency generics instantiated in it). A cheaper variant is to keep 3 only where it matters (e.g. move the detection/lens code to a small workspace crate with `opt-level=3` and let the rest build at `s`/`z`) — **estimated**, not tried. |
| 4 | `opt-level = "z"` for dependencies (`[profile.release] opt-level="z"`, package override stays 3) | −77 872 B (−1.1 %) / **+7 536 B (+0.1 %)** | measured | Not worth it: a gain only on arm and a loss on riscv64, plus possibly slower image/JPEG/JSON code. Rejected. |
| 5 | Drop `tracing-subscriber`'s `env-filter` (default-features off + `fmt`, `ansi`); replace `EnvFilter` by a simple `LevelFilter` read from `RUST_LOG`/CLI | ≈ −230 to −330 KiB arm (regex_automata 122 + regex_syntax 113 + part of tracing_subscriber), ≈ −200 to −270 KiB riscv64 (≈ 3–5 %) | estimated from the per-crate table | Needs a code change in `src/main.rs` (owned by other open plans, so only a proposal). Loses `RUST_LOG=module=level` directives; verify the deploy units do not use them. |
| 6 | Trim rmcp to the server-only subset: no knob exists in the 3.9 feature list that removes the client message types (`ClientRequest::serialize` is the 2nd biggest function); the realistic route is an upstream feature or accepting it | up to ~100–200 KiB | estimated | Depends on rmcp; nothing to change locally. Listed so it is not rediscovered. |
| 7 | `codegen-units` | no change expected | estimated | Already `1` with fat LTO: the smallest setting. Raising it only grows the binary. Nothing to do. |
| 8 | `strip` / debuginfo | no change | by construction | Already `strip=true` for the profile and the package override; release has no debuginfo (the unstripped builds used for cargo-bloat are 13.3 MB arm / 16.7 MB riscv64 and are never deployed). `strip="symbols"` gives the same result; nothing to do. |
| 9 | Reproducibility flags (section 1) | −18 KB arm (shorter strings) | measured | Changes the binary hash; needs the deploy/build script to pass the flags. |
| 10 | Combined 1 + 2 | roughly −2.2 MB arm (−31 %), −2.2 MB riscv64 (−34 %) if the savings add; they overlap on image decoder unwind tables | **estimated (sum, not built)** | Both risks above. |

Ranking by value for risk: #1 first (largest, no behaviour change), then #5, then the
`panic=abort` decision (#2). Do not apply #3 or #4.

For the boards this matters mostly as flash/RAM at install and page-cache pressure: the
Pi Zero W has 512 MB RAM and the LicheeRV Nano 256 MB, so ~1.3 MB of unused decoders are
cheap in RAM terms (they are file-backed `.text`, only touched pages count) but real for
OTA transfer size over Tailscale and for build time (`rav1e` and friends are compiled
before LTO throws them away; #1 should also cut the cold build time).

## 4. What was not run

- Nothing on any board; no timing of any variant (the 1.7x C906 figure is the one already
  in `Cargo.toml`; the ARM1176 speed was never measured).
- `cargo test` on the modified variants (#1, #2, #4); only builds were done.
- Proposals #5, #6 and #10 were not built (estimates).
- Only the arm target was used for the remap test; riscv64 has the same registry-path
  strings (388) and the same fix is expected to work but was not built.
- Different user, different `$HOME` or a different rustc are untested for
  reproducibility; so is a rebuild on another machine (host LLVM/rust-lld come from the
  rustup toolchain, so the same toolchain version should reproduce).
- diffoscope: not installed and not needed.
- The `-Zbuild-std` / nightly-only options (`-Zlocation-detail=none`, `-Zfmt-debug=none`,
  std rebuilt with panic_immediate_abort) were not considered, as the project builds on
  stable.
- Gate on this commit with the doc added: `cargo fmt --check` ok, `cargo clippy
  --all-targets -- -D warnings` ok, `cargo test` ok (231 + others, 0 failed), both
  `--locked` release cross builds ok (builds A/B above).
