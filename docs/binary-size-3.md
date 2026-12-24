<!-- SPDX-License-Identifier: MIT -->
# Release binary size: `imageproc` default features off, measured alone

Date: 2026-12-24. Commit: `30a9149` (`main`). **Host-only.** Every number comes from builds on
the x86_64 build host. **Nothing ran on a board**, and the binaries were not executed anywhere.
Nothing in `Cargo.toml`, `Cargo.lock`, `.cargo/` or `src/` was changed; this file is the whole
change.

[`docs/binary-size.md`](binary-size.md) (section 5, proposal 1) proposed
`imageproc = { version = "0.27", default-features = false }`. That is already in `Cargo.toml`,
and [`docs/binary-size-2.md`](binary-size-2.md) measured it together with the `env-filter`
removal (`c492f23`), so the two effects were not separated. This file measures proposal 1
alone. Those two files are cited, not edited.

| Tool | Version |
|---|---|
| rustc / cargo | 1.100.1 (3acc79c0c 2026-11-05) |
| size | GNU binutils `size` / `size -A` |
| cargo-bloat | 0.12.1 (`cargo install --root "$CONNECTED_DEPS_DIR/cargo-bloat" cargo-bloat`) |
| targets | `arm-unknown-linux-musleabihf`, `riscv64gc-unknown-linux-musl`, `rust-lld` per `.cargo/config.toml` |

## 1. Method

- **AFTER** is the current tree (`imageproc = { version = "0.27", default-features = false }`).
  No feature is missing: it builds and the `imageproc::*` modules used under `src/` need none.
- **BEFORE** is a scratch copy (`git archive HEAD`, under `$TMPDIR`, never committed) with one
  edit: `imageproc = "0.27"` (default features on). The extra features pull in more crates, so
  the scratch copy's `Cargo.lock` was updated with
  `cargo update -p imageproc --precise <the locked imageproc version>`. This touched the scratch
  copy only; the repository's `Cargo.lock` is unchanged.
- Separate `CARGO_TARGET_DIR`s for before and after; the shipped release profile (`strip=true`,
  `lto="fat"`, `codegen-units=1`, `opt-level="s"`, `opt-level=3` for package `tailvision`).

```
cargo build --release --locked --target <t>        # file size, size -A (shipped, stripped)
size -A <binary>; size <binary>

# per-crate, symbols kept (see binary-size-2.md section 5 for why both strips are off)
export PATH="$CONNECTED_DEPS_DIR/cargo-bloat/bin:$PATH"
CARGO_PROFILE_RELEASE_STRIP=false cargo bloat --release --locked --bin tailvision \
  --crates -n 40 --target <t> --config profile.release.package.tailvision.strip=false
```

The cargo-bloat builds are a different build (symbols kept) from the size builds; `.text` is
the same, as in `binary-size-2.md`. cargo-bloat sizes are its own estimate ("guesswork").

## 2. Stripped sizes

| Target | Before (bytes) | After (bytes) | Delta |
|---|---|---|---|
| arm-unknown-linux-musleabihf | 7 548 200 | 6 231 920 | **−1 316 280 (−17.4 %)** |
| riscv64gc-unknown-linux-musl | 7 068 584 | 5 854 552 | **−1 214 032 (−17.2 %)** |

sha256 (host builds, same toolchain only): arm before `5b962cf1…de05`, after `4528c9af…f29b`;
riscv64 before `27170a6a…0389`, after `9a67327c…a036`.

Sections (`size -A`, bytes):

| Section | arm before | arm after | riscv64 before | riscv64 after |
|---|---|---|---|---|
| `.text` | 6 429 456 | 5 499 288 | 5 078 426 | 4 346 568 |
| `.rodata` | 456 241 | 254 417 | 523 233 | 307 977 |
| `.eh_frame` | 4 | 4 | 445 908 | 392 316 |
| `.eh_frame_hdr` | 12 | 12 | 72 796 | 63 428 |
| `.ARM.exidx` + `.ARM.extab` | 63 848 + 347 272 | 55 592 + 326 264 | – | – |
| `.gcc_except_table` | – | – | 625 164 | 588 596 |
| `.data` | 135 736 | 4 648 | 139 560 | 8 464 |
| `.data.rel.ro` | 113 560 | 89 636 | 179 896 | 143 624 |

`.text` −930 168 (arm) / −731 858 (riscv64); `.rodata` −201 824 / −215 256; `.data`
−131 088 / −131 096 (tables of the dropped codecs). On arm the unwind data lives in
`.ARM.exidx`/`.ARM.extab`, on riscv64 in `.eh_frame*` and `.gcc_except_table`.

## 3. Per-crate `.text` (cargo-bloat, KiB)

`.text` totals from cargo-bloat: arm 6.1 MiB → 5.2 MiB, riscv64 4.8 MiB → 4.1 MiB. "–" means the
crate is not in the binary; "<x" means it fell below the 40-row cut-off (smallest row shown).

| Crate | arm before | arm after | arm delta | riscv64 before | riscv64 after | riscv64 delta |
|---|---|---|---|---|---|---|
| image | 679.1 | 117.5 | **−561.6** | 537.0 | 88.6 | **−448.4** |
| exr | 65.1 | – | −65.1 | 46.3 | – | −46.3 |
| tiff | 48.4 | – | −48.4 | 39.9 | – | −39.9 |
| image_webp | 44.9 | – | −44.9 | 34.8 | – | −34.8 |
| png | 35.6 | <1.7 | ≈ −34 | 25.9 | <1.4 | ≈ −24 |
| rayon_core | 34.1 | – | −34.1 | 24.4 | – | −24.4 |
| zune_jpeg | 30.7 | 22.5 | −8.2 | 22.4 | 16.7 | −5.7 |
| miniz_oxide | 22.2 | 10.9 | −11.3 | 15.9 | 7.9 | −8.0 |
| weezl | 13.8 | – | −13.8 | 10.4 | – | −10.4 |
| fdeflate | 12.5 | – | −12.5 | 8.8 | – | −8.8 |
| zune_inflate | 10.4 | – | −10.4 | 8.1 | – | −8.1 |
| imageproc | 32.8 | 32.6 | −0.2 | 23.9 | 24.0 | +0.1 |
| tokio | 448.6 | 434.7 | −13.9 | 316.6 | 317.5 | +0.9 |
| std, rmcp, tailvision | unchanged within 2 KiB | | | unchanged within 2 KiB | | |

`imageproc` itself does not shrink: the saving is in `image`, which `imageproc`'s default
features enable with every codec (`exr`, `tiff`, `webp`, `rayon` …); with them off, only the
`png` and `jpeg` features named in `Cargo.toml` remain, and `rayon_core` (parallel iterators)
drops out. This explains why `binary-size-2.md` saw no `imageproc` change in `.text`. The small
tokio/zune_jpeg/miniz_oxide moves are LTO inlining differences from the changed crate graph, not
source changes. Totals of the table above are incomplete (the other rows sit in "And N more
crates"); use section 2 for the real figures.

## 4. Not done, on purpose

- **panic=abort (proposal 2) is untouched.** It waits for the owner's decision; its estimate
  (−0.86 MiB arm, −1.04 MiB riscv64) is in `binary-size-2.md` section 3 and was not re-measured.
- **env-filter (proposal 3) was already removed in `c492f23`.** `ffbd21d` warns on `RUST_LOG`
  directives the logger cannot honour, so it is left alone; nothing was changed here.
- No board was used and no binary was run; the figures are file and section sizes only.

## 5. Gate (host)

`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test` pass on the
unchanged tree. Both release cross builds (`cargo build --release --locked --target <t>`) are
the AFTER builds in section 2 and succeed. With no source or manifest change, Pi and LicheeRV
builds cannot regress.
