# Release binary size at the current tip

Date: 2026-12-20. Commit: `85d7f99` (main). **Host-only.** Nothing was run on a Pi Zero or
a LicheeRV Nano, and no device was used; every number below comes from builds and tools on
the x86_64 build host. Nothing in `Cargo.toml`, `Cargo.lock`, `.cargo/` or `src/` was
changed; the unstripped builds used `--config` / env overrides and a separate target dir.

This document measures the current tip. Reproducibility and the earlier size table are in
[`docs/binary-footprint.md`](binary-footprint.md) (2026-12-15, commit `b1dd22d`); it is cited,
not edited.

| Tool | Version |
|---|---|
| rustc | 1.100.1 (20ddd0171 2026-11-25) |
| cargo | 1.100.1 (3acc79c0c 2026-11-05) |
| cargo-bloat | 0.12.1 (`cargo install --root $CONNECTED_DEPS_DIR/cargo-bloat`) |
| llvm-size | from `rustup component add llvm-tools` (toolchain-bundled LLVM) |
| targets | `arm-unknown-linux-musleabihf`, `riscv64gc-unknown-linux-musl`, linked with `rust-lld` per `.cargo/config.toml` |

Profile in effect (unchanged): `strip=true`, `lto="fat"`, `codegen-units=1`,
`opt-level="s"`, `opt-level=3` for package `tailvision`, unwinding panics.

## 1. Sizes

Stripped = `cargo build --release --locked --target <t>` (what ships). Unstripped =
`CARGO_PROFILE_RELEASE_STRIP=false cargo build --release --locked --target <t> --config profile.release.package.tailvision.strip=false`
with `CARGO_TARGET_DIR` under `$TMPDIR` (both the profile and the package override must be
turned off, otherwise the binary stays stripped).

| Target | Stripped (bytes) | Unstripped (bytes) | Stripped, MiB | sha256 (stripped) |
|---|---|---|---|---|
| arm-unknown-linux-musleabihf | 7 201 104 | 13 612 536 | 6.87 | `7686f907…167fdc6cb0` |
| riscv64gc-unknown-linux-musl | 6 774 472 | 16 980 512 | 6.46 | `c63302c6…f78e51` (full: `c63302c68044893f944e652b3e4372dcb5b6a695863c245d632e88192cd78e51`) |

Full arm sha256: `7686f907a7ae45a698d47948c0ceaa0650edd23ac0a1b93f47466a167fdc6cb0`.

Change since `docs/binary-footprint.md` (`b1dd22d`, stripped arm 6 996 416 B, riscv64
6 580 024 B): **arm +204 688 B (+2.9 %), riscv64 +194 448 B (+3.0 %)**. cargo-bloat shows the
`tailvision` crate itself went from 627 to 725 KiB of `.text` on arm (575 KiB on riscv64,
was 496), i.e. about +98 / +79 KiB; the remainder of the growth was not attributed (the commits in between were not
bisected, and the dependency versions of `b1dd22d` were not compared). (Not a like-for-like with
`docs/host-audit.md` section 5, which quotes 6,899,976 / 6,494,408 B at an earlier tip.)

Sections (`llvm-size -A`, stripped, bytes; only sections over 20 kB):

| Section | arm | riscv64 |
|---|---|---|
| `.text` | 6 125 448 | 4 856 144 |
| `.rodata` | 437 689 | 505 641 |
| unwind: `.ARM.extab` + `.ARM.exidx` / `.gcc_except_table` + `.eh_frame` + `.eh_frame_hdr` | 321 604 + 63 440 = 385 044 | 581 444 + 436 548 + 71 764 = 1 089 756 |
| `.data.rel.ro` | 114 888 | 179 296 |
| `.data` | 135 952 | 140 024 |

Berkeley view (`llvm-size`): arm text 6 948 221 / data 251 236 / bss 4 324; riscv64 text
6 451 601 / data 319 768 / bss 10 328. The unstripped difference is debug info
(`.debug_str` 1.3 MB on both, `.debug_info` 0.85 / 0.69 MB, plus line/ranges/frame tables);
it is never deployed.

## 2. Biggest crates and functions

Tool: **cargo-bloat 0.12.1** on the unstripped builds (`cargo bloat --release --locked
--target <t> --config … --crates -n 25`, and `-n 30` for functions). `.text` of the
unstripped binary: 5.8 MiB arm, 4.6 MiB riscv64. cargo-bloat's own caveat applies: sizes are
symbol-prefix guesswork, and a generic is attributed to the crate that defines it. `nm` was
not needed.

### Top crates by `.text`

| # | Crate | arm | % of .text | riscv64 | % of .text |
|---|---|---|---|---|---|
| 1 | rmcp | 1.2 MiB | 20.3 | 949.6 KiB | 20.0 |
| 2 | std | 1.1 MiB | 18.3 | 885.5 KiB | 18.7 |
| 3 | tailvision | 725.3 KiB | 12.1 | 575.2 KiB | 12.1 |
| 4 | image | 664.9 KiB | 11.1 | 526.5 KiB | 11.1 |
| 5 | tokio | 365.7 KiB | 6.1 | 267.1 KiB | 5.6 |
| 6 | clap_builder | 176.6 KiB | 3.0 | 131.5 KiB | 2.8 |
| 7 | serde_core | 154.7 KiB | 2.6 | 120.5 KiB | 2.6 |
| 8 | axum | 143.3 KiB | 2.4 | 111.8 KiB | 2.4 |
| 9 | regex_automata | 121.6 KiB | 2.0 | 102.3 KiB | 2.2 |
| 10 | [Unknown] (musl libc, libunwind) | 119.7 KiB | 2.0 | 120.9 KiB | 2.6 |
| 11 | regex_syntax | 113.0 KiB | 1.9 | 90.8 KiB | 1.9 |
| 12 | serde_json | 106.1 KiB | 1.8 | 79.8 KiB | 1.7 |
| 13 | tracing_subscriber | 96.5 KiB | 1.6 | 82.0 KiB | 1.7 |
| 14 | jpeg_encoder | 81.7 KiB | 1.4 | 62.1 KiB | 1.3 |
| 15 | hyper | 80.5 KiB | 1.3 | 57.8 KiB | 1.2 |
| 16 | exr | 66.3 KiB | 1.1 | 46.9 KiB | 1.0 |
| 17 | tiff | 47.3 KiB | 0.8 | 39.0 KiB | 0.8 |
| 18 | image_webp | 43.6 KiB | 0.7 | 33.9 KiB | 0.7 |
| 19 | schemars | 42.7 KiB | 0.7 | 34.3 KiB | 0.7 |
| 20 | http | 41.9 KiB | 0.7 | 39.3 KiB | 0.8 |
| 21 | rayon_core | 39.7 KiB | 0.7 | 28.5 KiB | 0.6 |
| 22 | hyper_util | 37.6 KiB | 0.6 | 30.7 KiB | 0.6 |
| 23 | png | 35.9 KiB | 0.6 | 26.1 KiB | 0.5 |
| 24 | imageproc | 32.6 KiB | 0.5 | 23.9 KiB | 0.5 |
| 25 | zune_jpeg (arm) / hashbrown 36.3 KiB (riscv64) | 30.7 KiB | 0.5 | 36.3 KiB | 0.8 |
| | other (72 crates) | 305.4 KiB | 5.1 | 238.8 KiB | 5.0 |

### Top functions by `.text` (first 15 of `-n 30`)

Long generic names are abbreviated with `…`.

arm:

| Size | Crate | Function |
|---|---|---|
| 100.0 KiB | tailvision | `main::{closure#0}` |
| 54.2 KiB | rmcp | `<ClientRequest as Serialize>::serialize::<FlatMapSerializer<…>>` |
| 52.6 KiB | rmcp | `serve_inner::<RoleServer, NegotiatingStatelessHttpService<TailvisionServer>, OneshotTransport<…>>` |
| 51.7 KiB | rmcp | `serve_inner::<RoleServer, TailvisionServer, WorkerTransport<LocalSessionWorker>>` |
| 46.9 KiB | image | `ImageReader<Cursor<&[u8]>>::make_decoder` |
| 41.0 KiB | tailvision | `<Cli as clap::Args>::augment_args` |
| 36.9 KiB | hyper_util | `auto::UpgradeableConnection<…>::poll` |
| 35.0 KiB | rmcp | `LocalSessionWorker::run::{closure}` |
| 33.8 KiB | rmcp | `<TailvisionServer as Service<RoleServer>>::handle_request::{closure}` |
| 33.8 KiB | tailvision | `supervisor::run::{closure#0}` |
| 29.0 KiB | rmcp | `StreamableHttpService::handle_post::<Body>::{closure}` |
| 28.2 KiB | tailvision | `screen::screen_candidates` |
| 26.7 KiB | tailvision | `TailvisionServer::tool_router` |
| 26.6 KiB | regex_automata | `dfa::dense::Builder::build_from_nfa` |
| 26.6 KiB | image | `image_webp::vp8::Vp8Decoder::loop_filter` |

The rest of the top 30 are exr (`Header::read` 24 KiB and several 17–24 KiB
`ReadImage`/`read_pixels` instantiations), clap `Parser::get_matches_with` (25.6 KiB),
`Camera::screen::{closure}` (17.3 KiB), `screen::multi::candidates::small_candidates_from`
(17.2 KiB), `jpeg_encoder::Encoder::encode` (18.4 KiB), and more rmcp model (de)serialisers
for client-side types. The other 9 551 functions are 84.7 % of `.text`.

riscv64:

| Size | Crate | Function |
|---|---|---|
| 88.1 KiB | tailvision | `main::{closure#0}` |
| 45.0 KiB | rmcp | `<ClientRequest as Serialize>::serialize` |
| 43.7 KiB | image | `ImageReader::make_decoder` |
| 39.8 KiB | rmcp | `serve_inner::<…NegotiatingStatelessHttpService…>` |
| 39.5 KiB | rmcp | `serve_inner::<…TailvisionServer…WorkerTransport…>` |
| 37.7 KiB | tailvision | `<Cli as clap::Args>::augment_args` |
| 36.7 KiB | image | `image_webp::vp8::Vp8Decoder::loop_filter` |
| 30.2 KiB | hyper_util | `UpgradeableConnection<…>::poll` |
| 27.7 KiB | rmcp | `TailvisionServer::handle_request::{closure}` |
| 27.4 KiB | rmcp | `LocalSessionWorker::run::{closure}` |
| 26.2 KiB | rmcp | `StreamableHttpService::handle_post::{closure}` |
| 24.1 KiB | tailvision | `supervisor::run::{closure#0}` |
| 23.6 KiB | image | `exr::meta::header::Header::read` |
| 23.5 KiB | tailvision | `screen::screen_candidates` |
| 22.3 KiB | tailvision | `TailvisionServer::tool_router` |

The other 9 305 functions are 83.8 % of `.text`. As in the earlier doc, no function exceeds
about 2 % of `.text`: the size is breadth. The decoders for formats the program never opens
(exr, tiff, webp VP8) show up by name in the top 30, which is the visible part of the
`image` feature finding in section 3.

## 3. Which Cargo feature pulls in each heavy crate

From `cargo tree --locked -e features --target <t>` (full output per target: 1 552 lines arm,
1 549 riscv64; the two agree for these crates) and `cargo tree -i <crate> -e features`.
Direct dependencies as written in `Cargo.toml` at this commit.

| Heavy crate | Pulled in by |
|---|---|
| rmcp | direct dependency, `features = ["server", "transport-streamable-http-server"]`. In effect: `base64` (via `transport-streamable-http-server` → `server-side-http`), `default`, `macros`, `schemars` (via `server`), `tower`, `transport-async-rw`, `transport-worker`, `transport-streamable-http-server-session`, `uuid`. No feature exists to drop the client message types (`ClientRequest::serialize` is the 2nd biggest function). |
| image (664.9 KiB) | `Cargo.toml` asks for `image = { default-features = false, features = ["png", "jpeg"] }`, but it is pulled by **imageproc feature `default`** (`default = ["rayon", "image/default", "text", "fft"]`), which enables `image/default` → `default-formats` → `avif`, `bmp`, `dds`, `exr`, `ff`, `gif`, `hdr`, `ico`, `pnm`, `qoi`, `tga`, `tiff`, `webp`, plus `image/rayon`. |
| exr, tiff, image_webp, rayon_core, png/zune_jpeg extras | pulled in by **image features `exr`, `tiff`, `webp`, `rayon`** (`default-formats`), which is switched on by **imageproc feature `default`** → `image/default`. `png` and `jpeg` themselves are requested by tailvision's own `image` features. `rayon_core` is also pulled by `exr` and `imageproc feature "rayon"`. |
| imageproc | direct dependency, default features (`default`, `fft`, `rayon`, `text`). |
| regex_automata, regex_syntax | `matchers` (default) ← **tracing-subscriber feature `env-filter`** (requested in `Cargo.toml`). |
| tracing_subscriber | direct dependency, `features = ["env-filter"]` (plus defaults `std`, `fmt`, `ansi`, `registry`). |
| tokio | direct dependency with `rt-multi-thread`, `macros`, `signal`, `process`, `time`, `fs`, `io-util`, `sync` (also effective: `rt`, `bytes`, `libc`, `mio`, `socket2`, `signal-hook-registry`, `tokio-macros`). `net` is not requested by tailvision: it comes from **hyper-util / axum** (`tokio` is reached via `hyper-util feature "default"` ← axum `default`). |
| axum, hyper, hyper_util, http | direct dependency `axum = "0.8.9"`, default features (`form`, `http1`, `json`, `matched-path`, `original-uri`, …); hyper and hyper-util come from axum `default`/`http1`, and again via rmcp's `transport-streamable-http-server`. |
| serde_core, serde_json | direct `serde` (`derive`) and `serde_json`; also **schemars** (`serde_json/alloc`) and rmcp. |
| schemars | direct dependency and **rmcp feature `schemars`** (via rmcp `server`). |
| clap_builder | direct `clap` with `derive`; in effect `color`, `error-context`, `help`, `std`, `usage`, … (clap defaults). |
| jpeg_encoder | direct dependency, `default` → `std`. |
| std, [Unknown] | the Rust standard library for the musl target and the bundled musl libc / libunwind; not a Cargo feature. |

## 4. Against the boards' flash and RAM

Only numbers already in `docs/host-audit.md` and `docs/lichee-unit-compare.md` are used
here. Nothing was measured on a board for this document.

| Item | LicheeRV Nano | Pi Zero W |
|---|---|---|
| Binary, stripped (this doc) | 6 774 472 B (6.46 MiB) | 7 201 104 B (6.87 MiB) |
| Free flash / storage | **not recorded** (neither doc has a filesystem or SD-card free-space figure; `docs/lichee-unit-compare.md` section 0 only lists the installed binary at 6 482 488 B, an older build) | **not recorded** |
| RAM, total | 256 MB vendor figure, `docs/host-audit.md` section 5 ("not measured here"). `docs/lichee-unit-compare.md` `free` on tailvision-02 reports total 130 868 kB, used 69 676, free 3 124, buff/cache 58 068, available 55 068, swap 0 (section 0); end-of-soak: used 67 672, free 6 384, buff/cache 56 812, available 56 940 kB (section 1). The 256 MB vendor figure and the 130 868 kB kernel total differ; the second doc does not explain it, and the first notes that the LicheeRV's reserved ION/camera memory was not found. | 512 MB vendor figure, `docs/host-audit.md` section 5 (not measured). `docs/lichee-unit-compare.md` has no Pi Zero figure. |
| Free RAM for userland | 55 068 – 56 940 kB available (`lichee-unit-compare.md` sections 0 and 1, tailvision-02, running); `docs/host-audit.md` section 5: "not recorded" | not recorded |
| tailvision VmRSS | 3.6–5.4 MB over 200 captures, 5.76–5.78 MB after each restart (`lichee-unit-compare.md` section 5 table); VmHWM 29 248 kB (section 1) | not recorded |
| Startup RSS, emulation (qemu 8.2.2 user mode, includes qemu overhead, `host-audit.md` section 5) | 14.7 MB | 16.1 MB (arm build) |

Reading: the stripped binary is about 6.5–6.9 MiB. It is file-backed `.text`, so only the
touched pages count for RAM; the 5.4 MB RSS and 29 MB HWM recorded in the second doc are
well below the 55 MB available. Whether the binary (and its `.orig` copy kept by the
deploy step, `lichee-unit-compare.md` section 0) fits comfortably in flash cannot be
judged from these two docs: **free flash is not recorded for either board.** For RAM the
available figure on a running Lichee unit is about 55 MB (of 130 868 kB total reported by the
kernel), so a 6.5 MiB file-backed image is about 12 % of that if it were all resident, which
it is not (RSS 3.6–5.8 MB). The Pi Zero W has no recorded figure beyond the vendor 512 MB.

## 5. Handoffs

Proposals only. None is applied here (`Cargo.toml`, `Cargo.lock`, `.cargo/`, `src/` untouched).
Savings marked *measured* are from `docs/binary-footprint.md` section 3 at `b1dd22d`, **not
re-measured at this tip**; the others are estimates from the tables above. Re-measure before
acting.

| # | Reduction | Estimated saving (arm / riscv64) | Risk |
|---|---|---|---|
| 1 | `imageproc = { version = "0.27", default-features = false }`: stops `image/default` (exr, tiff, webp, avif, …), `rayon`, `text`, `fft` being unified in. Evidence: section 3; cargo-bloat shows exr + tiff + image_webp + rayon_core ≈ 197 / 148 KiB of `.text` directly, and `make_decoder` 47 / 44 KiB. | measured earlier: −1 333 472 B (−19 %) / −1 229 992 B (−18.7 %) | Low for size; re-run the screen detection tests and timings because imageproc's `rayon` loops go away (single-core boards, but unverified on them). |
| 2 | `[profile.release] panic = "abort"` | measured earlier: −883 760 B (−12.6 %) / −1 069 000 B (−16.2 %); unwind sections are 385 044 B arm and 1 089 756 B riscv64 now | A panic in a spawned task or request handler would kill the daemon instead of the task; relies on the supervisor/init restart. `cargo test` still unwinds. A behaviour decision. |
| 3 | Drop `env-filter` from `tracing-subscriber` (`default-features = false`, `fmt`, `ansi`), replace `EnvFilter` with a level filter | ≈ regex_automata + regex_syntax + part of tracing_subscriber ≈ 235–330 KiB arm, 190–270 KiB riscv64 (estimated) | Needs a `src/main.rs` change; loses `RUST_LOG=module=level` directives. |
| 4 | rmcp server-only subset (no client message types) | up to ~100–200 KiB (estimated from `ClientRequest::serialize` 54 / 45 KiB and the other client-side (de)serialisers in the top 30) | No such rmcp feature today; needs upstream. Nothing local to change. |
| 5 | Drop or replace `clap` derive with a hand-written argument parser | ≤ clap_builder 177 / 132 KiB + `augment_args` 41 / 38 KiB (estimated, upper bound) | Large code change, loses `--help` generation. Low value. |
| 6 | Package `tailvision` at `opt-level="s"` instead of 3 | measured earlier −1.39 MB / −1.26 MB | **Not recommended**: the `Cargo.toml` comment records detection 1.7x slower on the C906 (3.0 s vs 1.8 s). |
| 7 | `opt-level="z"` for dependencies | measured earlier −77 872 B arm / **+7 536 B riscv64** | Not worth it. |
| 8 | Reproducibility remap flags | measured earlier ≈ −18 KB arm | Changes the binary hash; needs the build script to pass them (see `binary-footprint.md` section 1). |

Order by value for risk: #1, then #3, then the #2 decision. #1 + #2 together are estimated at
roughly −2.2 MB on each target if the savings add (they overlap on the image decoders'
unwind tables); not built.

## 6. What was not done

- No build, test or timing on a Pi Zero or a LicheeRV Nano; no device was touched. All numbers
  are host-built, host-measured.
- The handoff savings in section 5 were not re-measured at `85d7f99`.
- Flash and storage free space: not recorded in the two permitted docs, so not compared.
- The size growth since `b1dd22d` was attributed only by crate (cargo-bloat), not bisected
  by commit.
- Gate on this commit with this file added: `cargo fmt --check`, `cargo clippy --all-targets
  -- -D warnings` and `cargo test` passed; both `--locked` release cross builds
  (stripped) succeeded and are the ones measured above.
