# Licensing

Not legal advice. This page says what is licensed how in this repository,
and what a scan of the two release binaries found. Written for plan #507,
2026-12-15.

## Own code

tailvision's own code is MIT (`LICENSE`, with an SPDX line in each file).

## Third-party crates

Every crate linked into either release binary, with its licence and the
notices those licences require (MIT/Apache copyright lines, the IJG clause
for `jpeg-encoder`), is in [THIRD-PARTY-NOTICES.md](../THIRD-PARTY-NOTICES.md).
`tests/licences.rs` keeps that file complete and fails on a GPL/AGPL crate.
The licence audit itself is in section 3 of [host-audit.md](host-audit.md).

## What else is inside the static binary

Both targets are fully static, linked by `rust-lld` with
`link-self-contained=yes` (`.cargo/config.toml`). Besides the crates, the
binary holds:

- **musl libc** (MIT) from the toolchain's `self-contained/libc.a`, plus the
  `crt1.o`, `crti.o`, `crtn.o`, `crtbegin.o` and `crtend.o` start files.
- **Rust `std`, `core`, `alloc`** (MIT or Apache-2.0) and
  **`compiler_builtins`** (MIT or Apache-2.0), which supplies helpers such
  as `__udivti3` and the `__aeabi_*` division routines.
- **LLVM libunwind** (Apache-2.0 with LLVM exception), from
  `self-contained/libunwind.a`.

The Rust toolchain's own licence texts are in its `share/doc/rust/`
(`COPYRIGHT.html`, `licenses/`).

## imx708.regs (GPL-2.0 data)

`lichee/cvi-still/imx708.regs` is GPL-2.0 (derived from Raspberry Pi's Linux
driver). It is runtime data installed next to `cvi-still` in the LicheeRV
image. It is not compiled into any binary. See the Licence section in
[lichee/README.md](../lichee/README.md); that is not repeated here.

## cvi-still and SOPHGO's libraries

`cvi-still` (the LicheeRV still-capture program) links SOPHGO's closed ISP
libraries. Their terms come from SOPHGO's SDK, not from this project.
tailvision's `LICENSE` does not cover them.

## Redistributing an SD image

An image is an aggregate of separately licensed works. Each keeps its own
licence:

- **Our MIT code and the Rust crates:** keep the copyright and licence
  notices with the binary. Ship `LICENSE` and `THIRD-PARTY-NOTICES.md`.
- **imx708.regs (GPL-2.0, LicheeRV image only):** if you give the image to
  someone, they must be able to get that file's source. The file is its own
  source (plain text register tables). Say where it came from, as
  `lichee/README.md` does, and keep the GPL-2.0 notice with it.
- **SOPHGO's libraries:** only under SOPHGO's terms. Check them before
  redistributing.
- **The OS itself** (Raspberry Pi OS or the LicheeRV base system) carries
  its own distro licences, kernel GPL included. Those obligations are
  yours as the one who ships the image; this repository adds nothing to
  them.
- **The Pi image** has no GPL data of tailvision's own.

Whether keeping the GPL file out of the binary is enough to keep SOPHGO's
libraries apart from it has not been checked by anyone with legal standing
(`lichee/README.md` says the same).

## ELF scan for statically linked GPL code

Host only. Nothing was run on a board. Built from commit `b1dd22d` with
`rustc 1.100.1 (20ddd0171 2026-11-25)`, `cargo 1.100.1`, GNU binutils 2.42
(`readelf`, `strings`, `nm`), `file` 5.45. `llvm-strings` and `llvm-nm`
are not installed on the machine; binutils did the work.

```sh
cargo build --release --target arm-unknown-linux-musleabihf
cargo build --release --target riscv64gc-unknown-linux-musl
b=target/<target>/release/tailvision
sha256sum $b; file $b
readelf -lSd $b                 # interpreter, dynamic section
readelf -p .comment $b
nm $b
strings -a $b | grep -c -e 'GPL' -e 'GNU General Public' -e libgcc \
  -e glibc -e 'GNU C Library' -e libstdc -e GLIBCXX -e 'GCC:' -e musl
# unstripped build, separate target dir:
CARGO_TARGET_DIR=$TMPDIR/unstripped cargo build --release --target <target> \
  --config profile.release.strip=false \
  --config profile.release.package.tailvision.strip=false
nm $TMPDIR/unstripped/<target>/release/tailvision
```

The `CARGO_PROFILE_RELEASE_STRIP=false` environment variables did not
override `.cargo/config.toml` here (binary stayed stripped); the `--config`
form worked.

| | arm-unknown-linux-musleabihf | riscv64gc-unknown-linux-musl |
|---|---|---|
| size | 6 996 416 B | 6 580 024 B |
| sha256 | `5cf32248300bb1431a4f585303ffdcfe0d372861467479873a0157c6b84ec5e3` | `2b6632ee1395571d5b4158324f2641a12ba1d3b7ffc02bca0ad56bac3133cf25` |
| `file` | ELF 32-bit ARM EABI5, statically linked, stripped | ELF 64-bit RISC-V, statically linked, stripped |
| interpreter, `DT_NEEDED` | none (no dynamic section) | none (no dynamic section) |
| `nm` (release) | no symbols | no symbols |
| GPL, GNU General Public, libgcc, glibc, GNU C Library, libstdc, GLIBCXX, Free Software Foundation, LGPL | 0 hits each | 0 hits each |
| `.comment` | rustc 1.100.1; LLD 23.1.5; `GCC: (Ubuntu 11.4.0-1ubuntu1~22.04.3) 11.4.0` | `GCC: (crosstool-NG UNKNOWN) 8.5.0`; rustc 1.100.1; LLD 23.1.5 |

Findings:

- Both binaries are static with no interpreter and no shared-library
  dependency, so nothing is loaded from the board's libc at run time.
- No GPL text, no glibc, no libstdc++, no libgcc string in either file.
- The `GCC:` lines in `.comment` are compiler stamps from the prebuilt musl
  objects (`libc.a`, `crt*.o`) shipped with the Rust toolchain. They show
  which GCC built musl, not that GCC runtime code is linked. The musl
  objects carry those stamps (`readelf -p .comment` on `crt1.o` shows the
  same string).
- Unstripped builds (48 256 symbols ARM, 143 926 RISC-V): `_start`,
  `__libc_start_main`, `memcpy`, `malloc` come from musl.
  `_Unwind_RaiseException` / `_Unwind_Resume` come from LLVM libunwind
  (the strings name it). The ARM `__aeabi_idiv`, `__aeabi_ldivmod` and
  other `__aeabi_*` helpers and the RISC-V `__udivti3` are defined in Rust's
  `compiler_builtins` (the `__udivti3` symbol is the Rust-mangled
  `compiler_builtins::int::udiv::__udivti3`; `libc.a` only references it).
  No `libgcc.a` is in the toolchain's `self-contained` directory or on the
  link line, and no libgcc symbol appears.

What the scan cannot prove: a string and symbol search finds nothing that
is not named. It does not read the machine code, so it cannot show that a
routine was not copied from GPL code without a banner. The release files
are stripped, so the verdict for them rests on strings and sections; the
symbol findings come from the separate unstripped build, which is not the
file that ships. It does not cover `cvi-still` (a different program, built
with SOPHGO's toolchain), the OS, or the kernel.

Verdict: **arm-unknown-linux-musleabihf: no statically linked GPL code
found. riscv64gc-unknown-linux-musl: no statically linked GPL code found.**
