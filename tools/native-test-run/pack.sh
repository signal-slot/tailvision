#!/bin/sh
# SPDX-License-Identifier: MIT
# Pack the checkout subset and the release binaries a board test run needs
# into one tarball. Run on the host, from the repository root. POSIX sh.
# See README.md.

# --- PATH LIST: git pathspecs (tracked files only); extend here -----------
PACK_PATHS='
deploy
README*.md
lichee/README.md
lichee/*.sh
tests/fixtures
fuzz/seeds
THIRD-PARTY-NOTICES.md
src/gadget.rs
src/main.rs
Cargo.toml
lichee/cvi-still/imx708.regs
src/web.rs
src/netmgr.rs
'
# --- binaries copied into bin/ from the release directory -----------------
PACK_BINS='tailvision fake_cvi_still'
# --------------------------------------------------------------------------

usage() {
    cat >&2 <<USAGE
usage: tools/native-test-run/pack.sh [-b BINDIR] [-o OUT.tar.gz] TRIPLE
  TRIPLE   target triple, binaries come from target/TRIPLE/release;
           "host" means target/release
  -b DIR   take the binaries from DIR instead (e.g. for a host dry run)
  -o FILE  output tarball (default target/native-test-pack-TRIPLE.tar.gz)
  -h       this help
Run from the repository root. Contains: the tracked files matching the PACK_PATHS
list at the top of this script, plus bin/{$PACK_BINS}.
USAGE
    exit 2
}

for a in "$@"; do [ "$a" = --help ] && usage; done
BINDIR=
OUTF=
while getopts b:o:h opt; do
    case $opt in
    b) BINDIR=$OPTARG ;;
    o) OUTF=$OPTARG ;;
    *) usage ;;
    esac
done
shift $((OPTIND - 1))
[ $# -eq 1 ] || usage
TRIPLE=$1

[ -f Cargo.toml ] && [ -d .git ] || { echo "pack.sh: run from the repository root" >&2; exit 2; }
if [ -z "$BINDIR" ]; then
    if [ "$TRIPLE" = host ]; then BINDIR=target/release; else BINDIR=target/$TRIPLE/release; fi
fi
for b in $PACK_BINS; do
    [ -f "$BINDIR/$b" ] || { echo "pack.sh: missing binary $BINDIR/$b (cargo build --release --bins [--target $TRIPLE])" >&2; exit 1; }
done
[ -n "$OUTF" ] || OUTF=target/native-test-pack-$TRIPLE.tar.gz

STAGE=$(mktemp -d "${TMPDIR:-/tmp}/ntr-pack.XXXXXX") || exit 1
LIST=$STAGE.list
trap 'rm -rf "$STAGE" "$LIST"' EXIT INT TERM
set -f
# shellcheck disable=SC2086
git ls-files -z -- $PACK_PATHS >"$LIST" || exit 1
set +f
[ -s "$LIST" ] || { echo "pack.sh: no tracked files matched" >&2; exit 1; }
tar -cf - --null -T "$LIST" | tar -xf - -C "$STAGE" || exit 1
mkdir "$STAGE/bin" || exit 1
for b in $PACK_BINS; do
    cp "$BINDIR/$b" "$STAGE/bin/$b" && chmod 755 "$STAGE/bin/$b" || exit 1
done
mkdir -p "$(dirname "$OUTF")" || exit 1
tar -czf "$OUTF" -C "$STAGE" . || exit 1
n=$(tar -tzf "$OUTF" | grep -vc '/$')
echo "pack.sh: $OUTF: $n files, $(wc -c <"$OUTF" | tr -d ' ') bytes" >&2
