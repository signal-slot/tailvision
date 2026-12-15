# MSRV check (rust-version = "1.90")

- Date: 2026-12-15
- Host: orion (x86_64-unknown-linux-gnu, Linux 6.8)
- Commit checked: b1dd22d
- Toolchains: installed with `rustup toolchain install <ver> --profile minimal`
  under `RUSTUP_HOME=$CONNECTED_DEPS_DIR/rustup` (`/home/orion/connected-deps/rustup`),
  plus `-t arm-unknown-linux-musleabihf -t riscv64gc-unknown-linux-musl`.
  `rust-lld` ships in each toolchain (`lib/rustlib/x86_64-unknown-linux-gnu/bin/rust-lld`),
  so no cross GCC is used; `.cargo/config.toml` is unchanged.
- `--locked` was used everywhere; Cargo.lock is unchanged.

## 1.90

```
$ rustc +1.90 -Vv
rustc 1.90.0 (1159e78c4 2025-09-14)
binary: rustc
commit-hash: 1159e78c4747b02ef996e55082b704c09b970588
commit-date: 2025-09-14
host: x86_64-unknown-linux-gnu
release: 1.90.0
LLVM version: 20.1.8
$ cargo +1.90 -V
cargo 1.90.0 (840b83a10 2025-07-30)

$ cargo +1.90 check --all-targets --locked
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 1m 13s

$ cargo +1.90 build --release --locked --target arm-unknown-linux-musleabihf
    Finished `release` profile [optimized] target(s) in 5m 37s

$ cargo +1.90 build --release --locked --target riscv64gc-unknown-linux-musl
    Finished `release` profile [optimized] target(s) in 5m 55s
```

All three succeed. The claim holds.

## Bisect

Toolchains below 1.90 were run with `--ignore-rust-version`, because cargo
otherwise refuses them against `rust-version = "1.90"`. Versions below 1.89
fail the host check already, so their cross builds were not run ("-").

| version | host check | arm build | riscv build | blocking error |
|---------|-----------|-----------|-------------|----------------|
| 1.90    | ok        | ok        | ok          | |
| 1.89    | ok        | ok        | ok          | |
| 1.88    | FAIL      | -         | -           | `uuid` 1.27.0: `[u8]::eq_ignore_ascii_case` is not yet stable as a const fn (stabilised in 1.89) |
| 1.87    | FAIL      | -         | -           | `uuid` (same), `sha2`, `rmcp-macros`, `image`: unstable `let` expressions in this position (let chains, edition 2024, stable in 1.88) |
| 1.86    | FAIL      | -         | -           | `sha2`, `image`, `wide`, `rmcp-macros`: unstable library features (`integer_sign_cast`, `unbounded_shifts`), let chains |
| 1.85    | FAIL      | -         | -           | `float_next_up_down`, `integer_sign_cast` (const `next_down`, `cast_signed`) in dependencies |

Real minimum for this lockfile: **1.89**. It is not a supported floor, because
it is set by the resolved versions in Cargo.lock (uuid 1.27.0 and others),
and a `cargo update` can move it.

## Conclusion

- 1.90 passes the host check and both rust-lld release cross builds, so
  `rust-version = "1.90"` is real. Cargo.toml is **not changed**, per the
  decision rule, even though 1.89 also builds.
- Nothing else was changed: this file is the only change.

## Gate on the default toolchain (rustc 1.100.1)

`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
`cargo test` (231 + other suites, 0 failed) and both release cross builds
(4m10s arm, 4m04s riscv) all pass.
