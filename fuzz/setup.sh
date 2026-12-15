#!/bin/sh
# Install (or reuse) the nightly Rust toolchain and cargo-fuzz used by the
# fuzz/ crate, under $CONNECTED_DEPS_DIR (or $FUZZ_DEPS_DIR). Idempotent: a
# second run only checks that everything is present.
#
#   fuzz/setup.sh            install, then print the environment to use
#   eval "$(fuzz/setup.sh)"  install and export RUSTUP_HOME/CARGO_HOME/PATH
#
# Nothing is installed into /tmp or into ~/.rustup / ~/.cargo.
set -eu

deps="${FUZZ_DEPS_DIR:-${CONNECTED_DEPS_DIR:-}}"
if [ -z "$deps" ]; then
    echo "fuzz/setup.sh: set CONNECTED_DEPS_DIR (or FUZZ_DEPS_DIR) to a directory for the toolchain" >&2
    exit 1
fi
case "$deps" in
    /tmp/*|/var/tmp/*) echo "fuzz/setup.sh: refusing to install under $deps" >&2; exit 1 ;;
esac

RUSTUP_HOME="$deps/rustup"
CARGO_HOME="$deps/cargo"
export RUSTUP_HOME CARGO_HOME
mkdir -p "$RUSTUP_HOME" "$CARGO_HOME"
PATH="$CARGO_HOME/bin:$PATH"
export PATH

if [ ! -x "$CARGO_HOME/bin/rustup" ]; then
    echo "fuzz/setup.sh: installing rustup into $CARGO_HOME" >&2
    init="$deps/rustup-init"
    if [ ! -x "$init" ]; then
        arch="$(uname -m)"
        curl --proto '=https' --tlsv1.2 -sSf -o "$init" \
            "https://static.rust-lang.org/rustup/dist/${arch}-unknown-linux-gnu/rustup-init"
        chmod +x "$init"
    fi
    "$init" -y --no-modify-path --profile minimal --default-toolchain none >&2
fi

if ! rustup run nightly rustc --version >/dev/null 2>&1; then
    echo "fuzz/setup.sh: installing nightly toolchain" >&2
    rustup toolchain install nightly --profile minimal >&2
fi
# This RUSTUP_HOME only serves the fuzz crate, so nightly is its default.
rustup default nightly >/dev/null 2>&1

if ! cargo +nightly fuzz --version >/dev/null 2>&1; then
    echo "fuzz/setup.sh: installing cargo-fuzz" >&2
    cargo +nightly install cargo-fuzz --locked >&2
fi

echo "fuzz/setup.sh: $(rustup run nightly rustc --version), $(cargo +nightly fuzz --version)" >&2
printf 'export RUSTUP_HOME=%s\nexport CARGO_HOME=%s\nexport PATH=%s/bin:"$PATH"\n' \
    "$RUSTUP_HOME" "$CARGO_HOME" "$CARGO_HOME"
