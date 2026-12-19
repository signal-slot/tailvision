# Supply-chain check (cargo-deny)

**Nothing here was run on a board.** All checks are host-only and read
`Cargo.lock` and the advisory database.

- Tool: cargo-deny 0.22.3 (installed with `cargo install cargo-deny --locked`)
- Toolchain: cargo/rustc 1.100.1
- Advisory DB: RustSec advisory-db commit `9af89d8dc6de` (2026-12-11), run on 2026-12-14
- Repository commit checked: `b1dd22d7c4ca` (plus the new `deny.toml`)
- Config: `deny.toml` at the repository root; graph targets
  `arm-unknown-linux-musleabihf`, `riscv64gc-unknown-linux-musl`,
  `x86_64-unknown-linux-gnu`.

## Results

| Command | Result |
|---|---|
| `cargo deny check` | `advisories ok, bans ok, licenses ok, sources ok` (exit 0) |
| `cargo deny check advisories` | `advisories ok` (exit 0) |
| `cargo deny check bans` | `bans ok` (exit 0, 3 duplicate-version warnings below) |
| `cargo deny check licenses` | `licenses ok` (exit 0) |
| `cargo deny check sources` | `sources ok` (exit 0) |

`cargo deny check bans` and `cargo deny check sources` are the two checks
`docs/host-audit.md` section 3 listed as not run; both pass.

### Policy

- **Licenses:** allow-list is exactly what the three targets pull in, all
  permissive: MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, Zlib, Unicode-3.0,
  0BSD, CC0-1.0, Unlicense, BSL-1.0, IJG (jpeg-encoder). Per-licence comments
  are in `deny.toml`.
- **Copyleft:** `LGPL-2.1-or-later` appears in `cargo deny list` only as one
  alternative of `r-efi` (`MIT OR Apache-2.0 OR LGPL-2.1-or-later`, a UEFI-only
  crate). It is **not** allowed; the MIT/Apache alternatives satisfy the check.
  `Apache-2.0 WITH LLVM-exception` (wasi crates), `NCSA` (libfuzzer-sys) and
  `ISC` are not reachable from the three targets, so they are not allowed.
- **Sources:** `unknown-registry = "deny"`, `unknown-git = "deny"`, only
  crates.io allowed, no git sources.
- **Bans:** `multiple-versions = "warn"`, `wildcards = "deny"`, no skip entries.
- **Advisories:** vulnerabilities denied, yanked denied.

### Duplicate-version warnings (bans)

| Crate | Versions |
|---|---|
| miniz_oxide | 0.8.9, 0.9.1 |
| pastey | 0.1.1, 0.2.3 |
| syn | 2.0.119, 3.0.6 |

Left as warnings; they come from transitive dependencies (image/png stack,
rmcp, proc-macro crates).

### Advisory ignores

None.

### Cargo.lock bumps

None. `Cargo.lock` was not changed.

## Statically linked GPL scan

**Nothing here was run on a board.** The scan reads the built ELF files, the
linker trace and the link map on the host. It judges what is linked in, not
how the binary behaves.

- Date: 2026-12-19
- Repository commit: `7a1f3707d67a` (`docs/supply-chain.md` only differs)
- Toolchain: rustc/cargo 1.100.1 (`20ddd0171 2026-11-25`), linker
  `rust-lld` (LLD 23.1.5) per `.cargo/config.toml`
  (`linker = "rust-lld"`, `linker-flavor=ld.lld`, `link-self-contained=yes`,
  `+crt-static`)
- Not linked into the Rust binary: `lichee/` (`cvi-still`, a separate C
  program) and `imx708.regs` (a runtime data file read from disk).

### Method

1. Build both release binaries from the lockfile:
   `cargo build --release --locked --target <triple>`.
2. Binary scan of the shipped (stripped) files: `file`, `readelf -d`
   (dynamic section), `readelf -p .comment`, `readelf -SW` (section names),
   and `strings -a <bin> | grep -iE 'GNU General|GPL|Lesser General|libgcc|libstdc|glibc|GLIBC|libc\.so|ld-linux|free software foundation|copyleft'`.
3. Link inputs. The shipped binary is stripped, so symbols are not available.
   Instead the final link was repeated in a scratch target dir with
   `cargo rustc --release --locked --target <triple> --bin tailvision -- -C link-arg=--trace -C link-arg=-Map=<map>`
   and every input file in the trace was listed
   (`grep -oE '[^ ]+\.a\([^)]*\)'` for archive members, `grep` for
   `libgcc|libstdc\+\+|libm\.a|libgcc_s|libpthread|libdl` in trace and map).
4. Toolchain pieces: `strings -a | grep -ciE 'GNU General|GPL|Lesser General|libgcc'`
   on every file in
   `$(rustc --print sysroot)/lib/rustlib/<triple>/lib/self-contained/`.
5. Native code in crates: `cargo tree --locked --target <triple> -e normal,build`
   for `cc`, `cmake`, `nasm-rs`, `pkg-config`, `openssl`, `ring`, `libz`;
   `grep` of every `build.rs` in the registry for `cc::Build`, `cmake::`,
   `nasm_rs`, `rustc-link-lib`; `cargo tree -e features -i rav1e` to see
   whether the `asm` feature is on; `find` for `.o`/`.a`/`.asm` files in the
   scratch `target/*/release/build`.

### Findings (both targets)

| Check | arm-unknown-linux-musleabihf | riscv64gc-unknown-linux-musl |
|---|---|---|
| sha256 of shipped binary | `2c61aca3062f6e65...ecb6c` | `aaacc69e37a9b4ee...b266d` |
| Size, ELF | 6,998,096 B, 32-bit ARM EABI5, static, stripped | 6,581,264 B, 64-bit RISC-V RVC, static, stripped |
| Dynamic section | none | none |
| `.comment` | rustc 1.100.1; `Linker: LLD 23.1.5`; `GCC: (Ubuntu 11.4.0-1ubuntu1~22.04.3) 11.4.0` | `GCC: (crosstool-NG UNKNOWN) 8.5.0`; rustc 1.100.1; `Linker: LLD 23.1.5` |
| Strings `GNU General`, `GPL`, `Lesser General`, `libgcc`, `libstdc`, `glibc`, `ld-linux`, `libc.so`, FSF, `copyleft` | none | none |
| `libgcc`, `libstdc++`, `libgcc_s`, `libm.a`, `libpthread`, `libdl` in link trace and map | none | none |
| Link inputs outside the crates | musl `libc.a` (302 members), LLVM `libunwind.a` (5 members), `crt1.o`, `crti.o`, `crtn.o`, `crtbegin.o`, `crtend.o`, `libcompiler_builtins` rlib | musl `libc.a` (288 members), LLVM `libunwind.a` (5 members), same crt objects, `libcompiler_builtins` rlib |
| `libunwind.a` members | `UnwindRegistersRestore`, `UnwindRegistersSave`, `UnwindLevel1-gcc-ext`, `Unwind-EHABI`, `libunwind` | `UnwindRegistersRestore`, `UnwindRegistersSave`, `UnwindLevel1-gcc-ext`, `UnwindLevel1`, `libunwind` |
| GPL strings in toolchain `libc.a`, `libunwind.a`, crt objects | none | none |
| x86 asm strings (`x86_64`, `avx2`) | none | none |

The `GCC:` line in `.comment` only records the compiler that built the
toolchain's prebuilt musl `libc.a`/crt objects; it is not a GPL finding.
`libgcc` is not on either link line: unwinding comes from LLVM libunwind
(Apache-2.0 WITH LLVM-exception) and integer/float helpers from Rust's
`compiler_builtins`.

### Self-contained and runtime pieces and their licences

| Piece | Source | Licence |
|---|---|---|
| musl `libc.a`, `crt1.o`, `crti.o`, `crtn.o` | Rust toolchain `self-contained/` | MIT |
| LLVM `libunwind.a` | Rust toolchain `self-contained/` | Apache-2.0 WITH LLVM-exception |
| `crtbegin.o`, `crtend.o` | Rust toolchain `self-contained/` | Rust-built stubs, no GPL text found (licence text is not embedded in the object files) |
| `compiler_builtins` | Rust toolchain rlib | MIT OR Apache-2.0 |
| `std`, `core`, `alloc`, `libc` crate 0.2.190 | Rust toolchain / crates.io | MIT OR Apache-2.0 |

The musl and `crt*` licences are recorded from the upstream projects, not
read out of the object files. The object files contain no licence text.

### Native code in crate build scripts

No build script compiles C, C++ or assembly into either binary. Two crates
have build scripts that can (`rav1e` 0.8.1 and `av-scenechange` 0.14.1, both
via `cc`/`nasm-rs`), but only under their `asm` feature, which is off:
`cargo tree -e features -i rav1e` shows no `asm` feature, the scratch build
dirs hold no `.o`, `.a` or `.asm` files, and the binaries have no x86 asm
symbols or strings. The only native library linked is musl `libc.a`
(through the `libc` crate and `std`). This relies on `image`'s `avif`
feature pulling `ravif` without `asm`; a bump of `image` or `imageproc`
needs this scan to be repeated. Dropping `avif` would remove `rav1e` and
about 30 crates.

The crate graph has no GPL, LGPL, AGPL or MPL package. `cargo deny check
licenses` above passes with the permissive allow-list; the only copyleft
mention is the unused `LGPL-2.1-or-later` alternative of `r-efi`
(UEFI-only), which is not in either binary (no LGPL strings found).

### Verdict

- **arm-unknown-linux-musleabihf: no statically linked GPL/LGPL code.**
  The binary is static musl + LLVM libunwind + `compiler_builtins` + permissive crates.
- **riscv64gc-unknown-linux-musl: no statically linked GPL/LGPL code.**
  Same composition; `libgcc` is not linked there either.

Limits: the shipped binaries are stripped, so the check is by strings,
sections and the link trace/map, not by symbol table; the `.comment`
`GCC:` lines come from the prebuilt toolchain archives. Repeat after
dependency bumps, an `image`/`imageproc` update, or a toolchain change.
