# Release binary size after the imageproc and env-filter reductions

Date: 2026-12-23. Commit: `1472f3b` (integration tip, `main`). **Host-only.** No board was
used; every number comes from builds on the x86_64 build host. Nothing in `Cargo.toml`,
`Cargo.lock`, `.cargo/` or `src/` was changed. The panic=abort figures come from an
environment override (`CARGO_PROFILE_RELEASE_PANIC=abort`) and a separate target dir.

This re-measures [`docs/binary-size.md`](binary-size.md) (commit `85d7f99`), which is cited,
not edited. Its section 5 proposed (1) `imageproc` with default features off, (2)
`panic = "abort"`, (3) dropping `tracing-subscriber`'s `env-filter`. Reductions 1 and 3 are
now in `Cargo.toml` (`imageproc = { default-features = false }`, `tracing-subscriber` with
`fmt`, `ansi`, `std` only). Reduction 2 is **not** applied.

| Tool | Version / note |
|---|---|
| rustc / cargo | 1.100.1 (as in `docs/binary-size.md`) |
| size | GNU binutils `size -A` / `size` (no `llvm-size` on this machine, so `llvm-tools` was not available; section sizes are the same ELF fields) |
| cargo-bloat | 0.12.1, installed later for section 5. Only the per-crate table was refreshed; the per-function table of `docs/binary-size.md` section 2 was not. |
| targets | `arm-unknown-linux-musleabihf`, `riscv64gc-unknown-linux-musl`, `rust-lld` per `.cargo/config.toml` |

## 1. Method

```
cargo build --release --locked --target <t>                                   # unwind (shipped profile)
CARGO_PROFILE_RELEASE_PANIC=abort CARGO_TARGET_DIR=<other dir> \
  cargo build --release --locked --target <t>                                 # panic=abort estimate
size -A <binary>; size <binary>
```

The release profile has `strip=true`, so the binaries are already stripped; the file size is
the shipped size and no separate strip copy was needed (the section headers of the
allocated sections remain, which is what `size` reads). Profile otherwise unchanged:
`lto="fat"`, `codegen-units=1`, `opt-level="s"`, `opt-level=3` for package `tailvision`.
Unstripped builds were not repeated.

## 2. Sizes at `1472f3b`

| Target | File (bytes) | MiB | sha256 (first 12) | `docs/binary-size.md` | Delta |
|---|---|---|---|---|---|
| arm-unknown-linux-musleabihf | 6 220 384 | 5.93 | `ad0d67a285a5` | 7 201 104 | **−980 720 (−13.6 %)** |
| riscv64gc-unknown-linux-musl | 5 841 576 | 5.57 | `300fd3c2a091` | 6 774 472 | **−932 896 (−13.8 %)** |

Sections (bytes):

| Section | arm now | arm before | Δ | riscv64 now | riscv64 before | Δ |
|---|---|---|---|---|---|---|
| `.text` | 5 489 520 | 6 125 448 | −635 928 | 4 337 632 | 4 856 144 | −518 512 |
| `.rodata` | 254 049 | 437 689 | −183 640 | 307 577 | 505 641 | −198 064 |
| `.eh_frame` (+ `_hdr`) | 4 + 12 | – | – | 391 220 + 63 252 | 436 548 + 71 764 | −53 840 |
| `.gcc_except_table` | – | – | – | 586 700 | 581 444 | +5 256 |
| `.ARM.extab` + `.ARM.exidx` | 325 272 + 55 432 | 321 604 + 63 440 | −4 340 | – | – | – |
| unwind total | 380 720 | 385 044 | −4 324 | 1 041 172 | 1 089 756 | −48 584 |
| `.data.rel.ro` | 89 412 | 114 888 | −25 476 | 143 208 | 179 296 | −36 088 |
| `.data` | 4 624 | 135 952 | −131 328 | 8 416 | 140 024 | −131 608 |

Berkeley view (`size`): arm text 6 124 313 / data 94 416 / bss 5 760; riscv64 text 5 686 441
/ data 152 040 / bss 8 664 (before: arm 6 948 221 / 251 236 / 4 324, riscv64 6 451 601 /
319 768 / 10 328).

The saving is about 13.6–13.8 % on both targets, mostly `.text` (−0.6 / −0.5 MB) and
`.rodata` (−0.18 / −0.20 MB) plus `.data` (−131 kB each, large static tables no longer
linked). The two reductions are **not separated**: both were applied together at the tip, and
no build with only one of them was made. Other commits between `85d7f99` and `1472f3b` (for
example the capture queue) are also in the delta; the dependency versions were not compared.
Unwind sections barely moved, as expected, since the reductions do not touch panic handling.

## 3. panic=abort, re-estimated

Same tip, same profile, only `CARGO_PROFILE_RELEASE_PANIC=abort` added.

| Target | Unwind (bytes) | Abort (bytes) | Saving | Earlier estimate (`docs/binary-size.md`) |
|---|---|---|---|---|
| arm-unknown-linux-musleabihf | 6 220 384 | 5 315 464 | **−904 920 (−14.5 %)** | −883 760 (−12.6 %) |
| riscv64gc-unknown-linux-musl | 5 841 576 | 4 749 488 | **−1 092 088 (−18.7 %)** | −1 069 000 (−16.2 %) |

Section detail (abort build, bytes): arm `.text` 4 910 856 (−578 664), `.rodata` 252 297,
`.ARM.extab` 14 716 (−310 556), `.ARM.exidx` 42 248; riscv64 `.text` 3 902 448 (−435 184),
`.rodata` 302 793, `.gcc_except_table` 14 728 (−571 972), `.eh_frame` 321 396 (−69 824),
`.eh_frame_hdr` 54 308 (−8 944). On riscv64 `.eh_frame` mostly stays: it is still emitted
for the remaining C/ABI frames.

Combined, against `docs/binary-size.md`: arm 7 201 104 → 5 315 464 B (−26.2 %), riscv64
6 774 472 → 4 749 488 B (−29.9 %).

Caveat (unchanged from `docs/binary-size.md` section 5): a panic in a spawned task or request
handler would end the daemon instead of the task; this is a behaviour decision, not applied
here. `cargo test` always unwinds. The abort binaries were **not run**, on a host or a board.

## 4. Handoff

- Reductions 1 and 3 are verified in the binary: −13.6 % arm, −13.8 % riscv64 together. Do not
  re-propose them.
- panic=abort remains unapplied; its measured saving is 0.86 MiB (arm) / 1.04 MiB (riscv64).
  It waits for the deploy/ plans and a decision on supervisor/init restart behaviour. If
  applied, set it in `[profile.release]` and re-run the gate; no source change was needed to
  build it.
- `imageproc` and `tracing_subscriber` were measured with cargo-bloat; see section 5. The
  unwind build is the one measured. `tracing_subscriber` shrank from 96.5 KiB (`docs/binary-size.md`)
  to 45.6 KiB (arm) / 36.5 KiB (riscv64). `imageproc` is 32.6 KiB on arm, the same figure as
  before, so the arm `imageproc` saving is **not** visible in `.text`; on riscv64 it is 24.0 KiB.
  `docs/binary-size.md` gives no riscv64 figure, so no riscv64 delta is claimed.
- The sha256 values above are those of the host builds at `1472f3b`; builds are reproducible
  only with the same toolchain.

## 5. Per-crate `.text` (cargo-bloat)

Measured at `cb4c9dd`, unwind profile (no panic=abort), host x86_64. `cargo bloat` fails on
the repo as is with `section .symtab is missing`, because the release profile strips symbols
twice: `[profile.release] strip = true` and the `[profile.release.package.tailvision]`
override. Both must be turned off for the analysis build, without editing `Cargo.toml`.
`cargo bloat` accepts only one `--config`, so one is an env var. `.text` is the same as in the
shipped binary; only the symbol table is added. Sizes are cargo-bloat's estimate ("guesswork").
Without `--bin tailvision` it analyses `fake_cvi_still` instead.

```
cargo install --root "$CONNECTED_DEPS_DIR/cargo-bloat" cargo-bloat      # 0.12.1
export PATH="$CONNECTED_DEPS_DIR/cargo-bloat/bin:$PATH"
export CARGO_PROFILE_RELEASE_STRIP=false
for t in arm-unknown-linux-musleabihf riscv64gc-unknown-linux-musl; do
  cargo bloat --release --locked --bin tailvision --crates -n 70 --target $t \
    --config profile.release.package.tailvision.strip=false
done
```

Use a separate `CARGO_TARGET_DIR` (the profile change rebuilds everything, 3-5 min each).
`.text` totals: arm 5.2 MiB, riscv64 4.1 MiB.

| Crate | arm size | arm % of .text | riscv64 size | riscv64 % of .text |
|---|---|---|---|---|
| std | 1.2 MiB | 23.1 | 991.2 KiB | 23.4 |
| rmcp | 1.1 MiB | 21.5 | 910.1 KiB | 21.5 |
| tailvision | 1.1 MiB | 20.6 | 863.3 KiB | 20.4 |
| tokio | 424.9 KiB | 7.9 | 310.0 KiB | 7.3 |
| clap_builder | 179.4 KiB | 3.3 | 133.6 KiB | 3.2 |
| serde_core | 162.8 KiB | 3.0 | 126.5 KiB | 3.0 |
| axum | 141.4 KiB | 2.6 | 111.4 KiB | 2.6 |
| serde_json | 124.9 KiB | 2.3 | 94.6 KiB | 2.2 |
| [Unknown] | 119.5 KiB | 2.2 | 120.8 KiB | 2.9 |
| image | 117.5 KiB | 2.2 | 88.7 KiB | 2.1 |
| jpeg_encoder | 93.8 KiB | 1.7 | 71.5 KiB | 1.7 |
| hyper | 80.1 KiB | 1.5 | 60.5 KiB | 1.4 |
| http | 46.4 KiB | 0.9 | 43.0 KiB | 1.0 |
| **tracing_subscriber** | **45.6 KiB** | 0.9 | **36.5 KiB** | 0.9 |
| schemars | 43.8 KiB | 0.8 | 35.2 KiB | 0.8 |
| **imageproc** | **32.6 KiB** | 0.6 | **24.0 KiB** | 0.6 |

Everything else (hashbrown, anyhow, zune_jpeg, tracing, ...) is under 0.9 % each. Rows are in
arm order, so riscv64's own order differs slightly (hashbrown 36.3 KiB is above schemars there).
