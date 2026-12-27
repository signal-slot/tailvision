#!/bin/sh
# SPDX-License-Identifier: MIT
# Run every libtest executable in a directory twice (--test-threads=1 and
# default threads) and print a markdown table per mode plus VERDICT lines.
# POSIX sh; written for BusyBox ash. See README.md.

usage() {
    cat >&2 <<USAGE
usage: run.sh [-b BUNDLE] [-r PACK] [-s NAMES] [-S EXE=FILTER]... [-t SECS] [-w SCRATCH] EXEDIR OUTDIR
  EXEDIR   directory of test executables (regular, executable files)
  OUTDIR   output directory: logs and results are written here
  -r PACK  checkout pack made by pack.sh (tarball or directory): unpacked into
           SCRATCH/checkout; exports TAILVISION_TEST_ROOT, TAILVISION_BIN and
           TAILVISION_FAKE_CVI_STILL pointing into it
  -s NAMES comma-separated executables to skip (name with or without the
           cargo -<hash> suffix), e.g. -s lichee_init
  -S EXE=FILTER
           repeatable: pass --skip FILTER (libtest) to every executable whose
           name starts with EXE, e.g. -S web=camera_line -S lib=led::
  -t SECS  per-run timeout (default: none); works without timeout(1) too
  -w DIR   scratch directory (default OUTDIR/scratch); one fresh TMPDIR per run
  -b DIR   bundle from stage.sh: unpack its stage.tar under the scratch
           directory (which must be the one stage.sh got as -w) for the
           runs, remove it at the end
USAGE
    exit 2
}

SKIP=
SKIPF=
TMO=
SCRATCH=
PACK=
BUNDLE=
while getopts b:r:s:S:t:w: opt; do
    case $opt in
    b) BUNDLE=$OPTARG ;;
    r) PACK=$OPTARG ;;
    s) SKIP=$OPTARG ;;
    S) case $OPTARG in
        ?*=?*) SKIPF="$SKIPF$OPTARG
" ;;
        *) echo "run.sh: -S needs EXE_PREFIX=FILTER" >&2; exit 2 ;;
        esac ;;
    t) TMO=$OPTARG ;;
    w) SCRATCH=$OPTARG ;;
    *) usage ;;
    esac
done
shift $((OPTIND - 1))
[ $# -eq 2 ] || usage
EXEDIR=$1
OUT=$2
[ -d "$EXEDIR" ] || { echo "run.sh: $EXEDIR is not a directory" >&2; exit 2; }
case $TMO in
'' | *[!0-9]*) [ -z "$TMO" ] || { echo "run.sh: -t needs whole seconds" >&2; exit 2; } ;;
esac
mkdir -p "$OUT/logs" || exit 2
[ -n "$SCRATCH" ] || SCRATCH=$OUT/scratch
mkdir -p "$SCRATCH" || exit 2
# absolute paths, because each run changes into its own directory
EXEDIR=$(cd "$EXEDIR" && pwd)
OUT=$(cd "$OUT" && pwd)
SCRATCH=$(cd "$SCRATCH" && pwd)

# --- test environment ----------------------------------------------------
# Everything lives under the scratch directory, so removing it removes it all.
ENVVARS=
if [ -n "$PACK" ]; then
    [ -e "$PACK" ] || { echo "run.sh: -r $PACK does not exist" >&2; exit 2; }
    rm -rf "$SCRATCH/checkout"
    mkdir -p "$SCRATCH/checkout" || exit 2
    if [ -d "$PACK" ]; then
        cp -R "$PACK"/. "$SCRATCH/checkout/" || { echo "run.sh: copying $PACK failed" >&2; exit 2; }
    else
        # Three attempts, each into an empty checkout dir so a half-unpacked
        # attempt leaves nothing behind: tar -z; then gzip -dc into tar (BusyBox
        # tar without -z, as on tailvision-01); then a plain .tar. gzip -t keeps
        # a plain .tar out of the second attempt.
        fresh_checkout() { rm -rf "$SCRATCH/checkout" && mkdir -p "$SCRATCH/checkout"; }
        unpacked=
        tar -xzf "$PACK" -C "$SCRATCH/checkout" 2>/dev/null && unpacked=1
        if [ -z "$unpacked" ]; then
            fresh_checkout || exit 2
            if gzip -t "$PACK" 2>/dev/null; then
                gzip -dc "$PACK" | tar -xf - -C "$SCRATCH/checkout" && unpacked=1
            fi
        fi
        if [ -z "$unpacked" ]; then
            fresh_checkout || exit 2
            tar -xf "$PACK" -C "$SCRATCH/checkout" && unpacked=1
        fi
        [ -n "$unpacked" ] || { echo "run.sh: unpacking $PACK failed" >&2; exit 2; }
    fi
    TAILVISION_TEST_ROOT=$SCRATCH/checkout
    TAILVISION_BIN=$SCRATCH/checkout/bin/tailvision
    TAILVISION_FAKE_CVI_STILL=$SCRATCH/checkout/bin/fake_cvi_still
    for b in "$TAILVISION_BIN" "$TAILVISION_FAKE_CVI_STILL"; do
        [ -x "$b" ] || { echo "run.sh: pack lacks executable ${b#"$SCRATCH"/checkout/}" >&2; exit 2; }
    done
    export TAILVISION_TEST_ROOT TAILVISION_BIN TAILVISION_FAKE_CVI_STILL
    ENVVARS="TAILVISION_TEST_ROOT=$TAILVISION_TEST_ROOT TAILVISION_BIN=$TAILVISION_BIN TAILVISION_FAKE_CVI_STILL=$TAILVISION_FAKE_CVI_STILL"
fi
# the screen tests' directory: always set unless the caller chose one
if [ -z "${TAILVISION_SCREEN_TEST_DIR:-}" ]; then
    TAILVISION_SCREEN_TEST_DIR=$SCRATCH/screen
fi
mkdir -p "$TAILVISION_SCREEN_TEST_DIR" 2>/dev/null
export TAILVISION_SCREEN_TEST_DIR
ENVVARS="$ENVVARS TAILVISION_SCREEN_TEST_DIR=$TAILVISION_SCREEN_TEST_DIR"

# --- staged checkout and binaries (-b, see stage.sh) ------------------------
# stage.sh rewrote the executables' compile-time host paths to roots
# SCRATCH/stage-<k>xxx; unpack the checkout subset and the binaries there.
STAGED=
unstage() {
    for r in $STAGED; do
        case $r in stage-?*) rm -rf "${SCRATCH:?}/$r" ;; esac
    done
    STAGED=
}
if [ -n "$BUNDLE" ]; then
    [ -f "$BUNDLE/stage.info" ] && [ -f "$BUNDLE/stage.tar" ] ||
        { echo "run.sh: $BUNDLE has no stage.info/stage.tar" >&2; exit 2; }
    want=$(sed -n 's/^scratch //p' "$BUNDLE/stage.info")
    [ "$want" = "$SCRATCH" ] || {
        echo "run.sh: bundle was staged for scratch $want, not $SCRATCH (use -w $want)" >&2
        exit 2
    }
    roots=$(sed -n 's/^root //p' "$BUNDLE/stage.info")
    for r in $roots; do
        case $r in stage-?* ) ;; *) echo "run.sh: bad root $r" >&2; exit 2 ;; esac
        case $r in */* | *..*) echo "run.sh: bad root $r" >&2; exit 2 ;; esac
    done
    STAGED=$roots
    trap 'unstage' EXIT
    trap 'unstage; exit 130' INT TERM
    for r in $roots; do rm -rf "${SCRATCH:?}/$r"; done
    # every member must lie under a root: nothing lands elsewhere
    bad=$(tar -tf "$BUNDLE/stage.tar" | awk -v roots="$(echo $roots)" '
        BEGIN { n = split(roots, r, " ") }
        { ok = 0; for (k = 1; k <= n; k++) if (index($0, r[k] "/") == 1) ok = 1
          if (!ok || $0 ~ /(^|\/)\.\.(\/|$)/) { print; exit } }')
    [ -z "$bad" ] || { echo "run.sh: stage.tar member outside the roots: $bad" >&2; exit 2; }
    tar -xf "$BUNDLE/stage.tar" -C "$SCRATCH" ||
        { echo "run.sh: unpacking $BUNDLE/stage.tar failed" >&2; exit 2; }
fi

# --- measurement method -------------------------------------------------
TIMEBIN=
# NATIVE_TEST_RUN_TIME=PATH names an extra candidate (tried first)
for c in $NATIVE_TEST_RUN_TIME /usr/bin/time /bin/time; do
    [ -z "$NATIVE_TEST_RUN_NO_TIME" ] || break
    if [ -x "$c" ] && "$c" -v true 2>&1 | grep -q 'Maximum resident'; then
        TIMEBIN=$c
        break
    fi
done
# BusyBox time -v prints ru_maxrss (already kB) multiplied by the page size
# in kB, so its figure is 4 times too high on 4 KiB pages: divide it back.
RSSDIV=1
if [ -n "$TIMEBIN" ] && "$TIMEBIN" --help 2>&1 | grep -q BusyBox; then
    PG=$(getconf PAGESIZE 2>/dev/null)
    case $PG in '' | *[!0-9]*) PG=4096 ;; esac
    RSSDIV=$((PG / 1024))
fi
HAVE_TIMEOUT=0
command -v timeout >/dev/null 2>&1 && HAVE_TIMEOUT=1
METHOD="poll /proc/PID/status VmHWM"
USE_TIME=0
if [ -n "$TIMEBIN" ] && { [ -z "$TMO" ] || [ $HAVE_TIMEOUT -eq 1 ]; }; then
    USE_TIME=1
    METHOD="$TIMEBIN -v (Maximum resident set size)"
    [ $RSSDIV -eq 1 ] || METHOD="$METHOD / $RSSDIV (BusyBox time reports ru_maxrss times the page size in kB)"
fi
# Poll path: a non-interactive sh starts "cmd &" with SIGINT ignored and the
# test inherits that; "trap - INT" cannot undo it. Probe, in this order, for
# a launcher that resets SIGINT and then execs the test in the same process
# (so $! stays the test's own pid): GNU env --default-signal=INT, python3,
# perl. LKIND stays empty when none exists (a warning goes in the report).
LKIND=
if env --default-signal=INT true >/dev/null 2>&1; then
    LKIND=env
elif python3 -I -c 'import signal,os,sys; signal.signal(signal.SIGINT, signal.SIG_DFL); os.execvp(sys.argv[1], sys.argv[1:])' true >/dev/null 2>&1; then
    LKIND=python3
elif perl -e '$SIG{INT} = "DEFAULT"; exec @ARGV or die' -- true >/dev/null 2>&1; then
    LKIND=perl
fi
launch_child() { # exec "$@" with SIGINT at its default
    case $LKIND in
    env) exec env --default-signal=INT "$@" ;;
    python3) exec python3 -I -c 'import signal,os,sys; signal.signal(signal.SIGINT, signal.SIG_DFL); os.execvp(sys.argv[1], sys.argv[1:])' "$@" ;;
    perl) exec perl -e '$SIG{INT} = "DEFAULT"; exec @ARGV or die' -- "$@" ;;
    *) exec "$@" ;;
    esac
}
if [ $USE_TIME -eq 0 ]; then
    if [ -n "$LKIND" ]; then
        METHOD="$METHOD (child launched with SIGINT reset via $LKIND)"
    else
        METHOD="$METHOD (WARNING: no SIGINT-reset launcher (env --default-signal, python3, perl): the test inherits SIGINT ignored, tests that trap INT fail)"
    fi
fi
NAP=1
sleep 0.1 2>/dev/null && NAP=0.1

now() { # seconds with centiseconds from /proc/uptime
    read -r up _ </proc/uptime
    echo "$up"
}
elapsed() { # $1 start $2 end -> seconds, 2 decimals
    awk -v a="$1" -v b="$2" 'BEGIN { printf "%.2f", b - a }'
}
rss_of() { # VmHWM in kB of pid $1, empty if gone
    sed -n 's/^VmHWM:[[:space:]]*\([0-9][0-9]*\).*/\1/p' "/proc/$1/status" 2>/dev/null
}

skipped() { # $1 base name, $2 display name
    case ",$SKIP," in
    *",$1,"* | *",$2,"*) return 0 ;;
    esac
    return 1
}

# run_one EXE DISPLAY MODE ARGS...  -> appends a tab row to $OUT/rows.MODE
run_one() {
    exe=$1 disp=$2 mode=$3
    shift 3
    # per-executable libtest --skip filters from -S
    bn=${exe##*/}
    oldifs=$IFS
    IFS='
'
    for sf in $SKIPF; do
        case $bn in "${sf%%=*}"*) set -- "$@" --skip "${sf#*=}" ;; esac
    done
    IFS=$oldifs
    rd=$SCRATCH/run.$disp.$mode
    rm -rf "$rd"
    mkdir -p "$rd/tmp" || return
    log=$OUT/logs/$disp.$mode.log
    rc=0 rss= timedout=
    t0=$(now)
    if [ $USE_TIME -eq 1 ]; then
        (
            cd "$rd" || exit 99
            if [ -n "$TMO" ]; then
                TMPDIR=$rd/tmp timeout -s KILL "$TMO" "$TIMEBIN" -v "$exe" "$@"
            else
                TMPDIR=$rd/tmp "$TIMEBIN" -v "$exe" "$@"
            fi
        ) >"$log" 2>&1
        rc=$?
        [ "$rc" -eq 137 ] && [ -n "$TMO" ] && timedout=1
        t1=$(now)
        rss=$(sed -n 's/.*Maximum resident set size ([A-Za-z]*): *\([0-9][0-9]*\).*/\1/p' "$log" | tail -n 1)
        [ -z "$rss" ] || rss=$((rss / RSSDIV))
    else
        # The test runs in the FOREGROUND: a '&' job of a non-interactive shell
        # starts with SIGINT ignored, the test inherits that, and a shell
        # cannot undo it (set -m needs a tty). Only the monitor is a '&' job.
        rm -f "$rd.pid" "$rd.peak" "$rd.tmo"
        (
            n=0
            while [ ! -s "$rd.pid" ] && [ $n -lt 200 ]; do
                n=$((n + 1))
                sleep 0.05 2>/dev/null || sleep 1
            done
            pid=$(cat "$rd.pid" 2>/dev/null)
            [ -n "$pid" ] || exit 0
            peak=0
            while kill -0 "$pid" 2>/dev/null; do
                v=$(rss_of "$pid")
                [ -n "$v" ] && [ "$v" -gt "$peak" ] && peak=$v
                if [ -n "$TMO" ]; then
                    t=$(now)
                    if awk -v a="$t0" -v b="$t" -v m="$TMO" 'BEGIN { exit !(b - a >= m) }'; then
                        : >"$rd.tmo"
                        kill -9 "$pid" 2>/dev/null
                    fi
                fi
                sleep $NAP
            done
            echo "$peak" >"$rd.peak"
        ) &
        mon=$!
        (cd "$rd" && TMPDIR=$rd/tmp exec sh -c 'echo $$ >"$0" && exec "$@"' "$rd.pid" "$exe" "$@") >"$log" 2>&1
        rc=$?
        wait "$mon"
        [ -e "$rd.tmo" ] && timedout=1
        peak=$(cat "$rd.peak" 2>/dev/null)
        [ -n "$peak" ] || peak=0
        rm -f "$rd.pid" "$rd.peak" "$rd.tmo"
        t1=$(now)
        rss=$peak
    fi
    [ -n "$timedout" ] && rc=124
    wall=$(elapsed "$t0" "$t1")
    [ -n "$rss" ] || rss=0
    leaks=$(ls -A "$rd/tmp" 2>/dev/null | wc -l | tr -d ' ')
    # sum every libtest "test result:" line
    sums=$(sed -n 's/^test result: [A-Za-z]*\. \([0-9][0-9]*\) passed; \([0-9][0-9]*\) failed; \([0-9][0-9]*\) ignored.*/\1 \2 \3/p' "$log" |
        awk '{ p += $1; f += $2; i += $3; n++ } END { if (n) print p, f, i, n }')
    if [ -n "$sums" ]; then
        set -- $sums
        p=$1 f=$2 i=$3
        status=ok
    else
        p=0 f=1 i=0
        status=NORESULT
    fi
    [ -n "$timedout" ] && status=TIMEOUT
    # failed names come from the "failures:" summary list (indented names
    # right after a "failures:" header): a test that prints on its own
    # "test x ... " line has no "... FAILED" line of its own
    names=$(awk '
        /^failures:$/ { c = 1; next }
        c && /^    [^ ]/ { sub(/^    /, ""); print; next }
        { c = 0 }
    ' "$log" | tr '\n' ' ')
    [ -n "$names" ] || names=$(sed -n 's/^test \(.*\) \.\.\. FAILED$/\1/p' "$log" | tr '\n' ' ')
    names=${names% }
    printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
        "$disp" "$p" "$f" "$i" "$rc" "$wall" "$rss" "$leaks" "$status" "$names" >>"$OUT/rows.$mode"
    rm -rf "$rd" # only ever inside the scratch directory
}

: >"$OUT/rows.t1"
: >"$OUT/rows.def"
N=0
for exe in "$EXEDIR"/*; do
    [ -f "$exe" ] && [ -x "$exe" ] || continue
    base=${exe##*/}
    case $base in *.d | *.so | *.rlib | *.rmeta | *.o) continue ;; esac
    disp=$(printf '%s' "$base" | sed 's/-[0-9a-f]\{16\}$//')
    # two executables may share a display name (lib and bin unit tests)
    if grep -q "^$disp	" "$OUT/rows.t1" 2>/dev/null; then disp=$base; fi
    if skipped "$base" "$disp"; then
        echo "skip $base" >&2
        continue
    fi
    N=$((N + 1))
    echo "run $base" >&2
    run_one "$exe" "$disp" t1 --test-threads=1
    run_one "$exe" "$disp" def
done

report() { # $1 mode file suffix, $2 title, $3 verdict label
    echo
    echo "### $2"
    echo
    echo "| Executable | Passed | Failed | Ignored | rc | Wall (s) | Peak RSS (kB) | TMPDIR leaks | Status | Failed tests |"
    echo "| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- |"
    awk -F'\t' '
        { printf "| `%s` | %d | %d | %d | %s | %s | %s | %d | %s | %s |\n", $1, $2, $3, $4, $5, $6, $7, $8, $9, ($10 == "" ? "-" : $10)
          p += $2; f += $3; i += $4; w += $6; l += $8; if ($7 + 0 > m) m = $7 + 0 }
        END { printf "| **total** | %d | %d | %d | | %.2f | %d (max) | %d | | |\n", p, f, i, w, m, l }
    ' "$OUT/rows.$1"
}

echo "## Native test run"
echo
echo "- Executables: $N (from $EXEDIR)"
echo "- Peak RSS method: $METHOD"
echo "- Per-run timeout: ${TMO:-none}"
echo "- Pack (-r): ${PACK:-none}"
echo "- Test environment:$ENVVARS"
echo "- Skipped: ${SKIP:-none}"
[ -z "$BUNDLE" ] || echo "- Staged bundle (-b): $BUNDLE (under $SCRATCH: $(echo $STAGED))"
if [ -n "$SKIPF" ]; then
    echo "- Skip filters (-S): $(printf '%s' "$SKIPF" | tr '\n' ' ' | sed 's/ $//')"
fi
echo "- A \"NORESULT\" or \"TIMEOUT\" executable counts as 1 failed."
report t1 "threads=1 (--test-threads=1)"
report def "threads=default"
echo
for m in t1 def; do
    if [ $m = t1 ]; then lab=1; else lab=default; fi
    awk -F'\t' -v lab="$lab" '{ p += $2; f += $3; i += $4; l += $8 }
        END { printf "VERDICT threads=%s passed=%d failed=%d ignored=%d leaks=%d\n", lab, p, f, i, l }' "$OUT/rows.$m"
done
unstage
