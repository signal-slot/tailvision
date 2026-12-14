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

pending (item gpl-scan)
