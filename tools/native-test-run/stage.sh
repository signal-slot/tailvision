#!/bin/sh
# SPDX-License-Identifier: MIT
# Host side of a staged board run: build the test executables for TARGET,
# rewrite their compile-time host paths to same-length paths inside the
# board's scratch directory, and pack the files the tests read (the tracked
# checkout and the binaries cargo built) into a bundle that run.sh -b
# unpacks there. Nothing on the board outside the scratch directory is
# named by the rewritten paths. See README.md ("Staged run").

usage() {
    cat >&2 <<USAGE
usage: stage.sh -t TARGET -w BOARD_SCRATCH OUTDIR
  -t TARGET         rust target, e.g. riscv64gc-unknown-linux-musl
  -w BOARD_SCRATCH  absolute scratch directory run.sh will get as -w on the
                    board (exactly as its 'cd DIR && pwd' prints it)
  OUTDIR            new bundle directory: exes/, stage.tar, stage.info, run.sh
USAGE
    exit 2
}

TARGET=
BSCR=
while getopts t:w: opt; do
    case $opt in
    t) TARGET=$OPTARG ;;
    w) BSCR=$OPTARG ;;
    *) usage ;;
    esac
done
shift $((OPTIND - 1))
[ $# -eq 1 ] && [ -n "$TARGET" ] && [ -n "$BSCR" ] || usage
OUT=$1
case $BSCR in
/*) ;;
*) echo "stage.sh: -w must be absolute" >&2; exit 2 ;;
esac
case $BSCR in
*/ | *//* | */./* | */../* | */. | */..) echo "stage.sh: -w must be a plain path (no //, ., .., trailing /)" >&2; exit 2 ;;
esac
[ ! -e "$OUT" ] || { echo "stage.sh: $OUT exists" >&2; exit 2; }
command -v python3 >/dev/null || { echo "stage.sh: needs python3" >&2; exit 2; }

HERE=$(cd "$(dirname "$0")" && pwd)
REPO=$(cd "$HERE/../.." && pwd)
cd "$REPO" || exit 2

# --- build and list ---------------------------------------------------------
mkdir -p "$OUT/exes" || exit 2
OUT=$(cd "$OUT" && pwd)
JSON=$OUT/.build.json
cargo test --no-run --release --target "$TARGET" --message-format json >"$JSON" || {
    echo "stage.sh: cargo test --no-run failed" >&2
    exit 1
}
# test executables and the [[bin]] executables, from the artifact messages
python3 -I - "$JSON" "$OUT/.tests" "$OUT/.bins" <<'PY' || exit 1
import json, sys
tests, bins = set(), set()
for line in open(sys.argv[1]):
    try:
        m = json.loads(line)
    except ValueError:
        continue
    if m.get("reason") != "compiler-artifact" or not m.get("executable"):
        continue
    if m["profile"]["test"]:
        tests.add(m["executable"])
    elif "bin" in m["target"]["kind"]:
        bins.add(m["executable"])
open(sys.argv[2], "w").write("".join(p + "\n" for p in sorted(tests)))
open(sys.argv[3], "w").write("".join(p + "\n" for p in sorted(bins)))
PY
TDIR=$(cargo metadata --format-version 1 --no-deps |
    python3 -I -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])') || exit 1

# --- the path map -------------------------------------------------------------
# A rewritten literal must keep its length (Rust literals are ptr+len, the
# length is in the code), so each root is BOARD_SCRATCH/stage-<k> padded
# with x to the length of the host prefix. Every string that starts with a
# root lies under BOARD_SCRATCH/.
pad_root() { # $1 host prefix, $2 tag -> board root
    python3 -I -c '
import sys
pre, scr, tag = sys.argv[1:]
head = scr + "/stage-" + tag
if len(head) > len(pre):
    sys.exit("stage.sh: scratch %r too long for host prefix %r (%d > %d chars)" % (scr, pre, len(head), len(pre)))
print(head + "x" * (len(pre) - len(head)))
' "$1" "$BSCR" "$2"
}
MROOT=$(pad_root "$REPO" m) || exit 2
MAP="$REPO $MROOT"
case $TDIR/ in
"$REPO"/*) TROOT= ;;
*) TROOT=$(pad_root "$TDIR" t) || exit 2
   MAP="$MAP
$TDIR $TROOT" ;;
esac
# board root of a host path under one of the prefixes
board_path() {
    case $1 in
    "$REPO"/*) echo "$MROOT${1#"$REPO"}" ;;
    "$TDIR"/*) echo "$TROOT${1#"$TDIR"}" ;;
    *) return 1 ;;
    esac
}

# --- rewrite the executables -----------------------------------------------
# Copies only; the build output is left as cargo wrote it.
printf '%s\n' "$MAP" >"$OUT/.map"
python3 -I - "$OUT/.map" "$OUT/exes" "$OUT/.tests" "$OUT/.bins" "$OUT/stage.patched" <<'PY' || exit 1
import os, sys
pairs = [l.split(" ", 1) for l in open(sys.argv[1]).read().splitlines() if l]
pairs = [(a.encode(), b.encode()) for a, b in pairs]
# longest prefix first, so a nested target dir maps to its own root
pairs.sort(key=lambda p: -len(p[0]))
outdir, report = sys.argv[2], open(sys.argv[5], "w")
def patch(src, dst):
    data = open(src, "rb").read()
    n = 0
    for a, b in pairs:
        assert len(a) == len(b)
        n += data.count(a)
        data = data.replace(a, b)
    with open(dst, "wb") as f:
        f.write(data)
    os.chmod(dst, 0o755)
    report.write("%d\t%s\n" % (n, os.path.basename(dst)))
for p in open(sys.argv[3]).read().split():
    patch(p, os.path.join(outdir, os.path.basename(p)))
# the [[bin]] executables are patched too (a staged server binary would
# otherwise look for host paths); they go into stage.tar, not exes/
os.makedirs(os.path.join(outdir, "..", ".bins.d"), exist_ok=True)
for p in open(sys.argv[4]).read().split():
    patch(p, os.path.join(outdir, "..", ".bins.d", os.path.basename(p)))
PY

# --- stage.tar: the tracked checkout and the binaries ------------------------
TAR=$OUT/stage.tar
MREL=${MROOT#"$BSCR"/}
git ls-files -z | python3 -I -c '
import os, sys
for p in sys.stdin.buffer.read().split(b"\0"):
    if p and os.path.isfile(p):
        sys.stdout.buffer.write(p + b"\0")
' >"$OUT/.files"
tar -cf "$TAR" --null -T "$OUT/.files" --transform "s,^,$MREL/," --owner=0 --group=0 || exit 1
while IFS= read -r b; do
    bp=$(board_path "$b") || { echo "stage.sh: $b is outside $REPO and $TDIR" >&2; exit 1; }
    rel=${bp#"$BSCR"/}
    tar -rf "$TAR" -C "$OUT/.bins.d" --transform "s,^,${rel%/*}/," --owner=0 --group=0 "${b##*/}" || exit 1
done <"$OUT/.bins"

{
    echo "scratch $BSCR"
    echo "root $MREL"
    [ -z "$TROOT" ] || echo "root ${TROOT#"$BSCR"/}"
} >"$OUT/stage.info"
cp "$HERE/run.sh" "$OUT/run.sh"
rm -rf "$OUT/.bins.d" "$JSON" "$OUT/.files" "$OUT/.map" "$OUT/.tests" "$OUT/.bins"
echo "stage.sh: $(ls "$OUT/exes" | wc -l | tr -d ' ') test executables, $(awk '{ n += $1 } END { print n + 0 }' "$OUT/stage.patched") paths rewritten" >&2
echo "stage.sh: on the board: sh run.sh -b BUNDLE -w $BSCR BUNDLE/exes OUTDIR" >&2
