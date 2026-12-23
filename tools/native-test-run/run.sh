#!/bin/sh
# SPDX-License-Identifier: MIT
# Run every libtest executable in a directory twice (--test-threads=1 and
# default threads) and print a markdown table per mode plus VERDICT lines.
# POSIX sh; written for BusyBox ash. See README.md.

usage() {
    cat >&2 <<USAGE
usage: run.sh [-s NAMES] [-t SECS] [-w SCRATCH] EXEDIR OUTDIR
  EXEDIR   directory of test executables (regular, executable files)
  OUTDIR   output directory: logs and results are written here
  -s NAMES comma-separated executables to skip (name with or without the
           cargo -<hash> suffix), e.g. -s lichee_init
  -t SECS  per-run timeout (default: none)
  -w DIR   scratch directory (default OUTDIR/scratch); one fresh TMPDIR per run
USAGE
    exit 2
}

SKIP=
TMO=
SCRATCH=
while getopts s:t:w: opt; do
    case $opt in
    s) SKIP=$OPTARG ;;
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

# --- measurement method -------------------------------------------------
TIMEBIN=
for c in /usr/bin/time /bin/time; do
    [ -z "$NATIVE_TEST_RUN_NO_TIME" ] || break
    if [ -x "$c" ] && "$c" -v true 2>&1 | grep -q 'Maximum resident'; then
        TIMEBIN=$c
        break
    fi
done
HAVE_TIMEOUT=0
command -v timeout >/dev/null 2>&1 && HAVE_TIMEOUT=1
METHOD="poll /proc/PID/status VmHWM"
USE_TIME=0
if [ -n "$TIMEBIN" ] && { [ -z "$TMO" ] || [ $HAVE_TIMEOUT -eq 1 ]; }; then
    USE_TIME=1
    METHOD="$TIMEBIN -v (Maximum resident set size)"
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
        rss=$(sed -n 's/.*Maximum resident set size (kbytes): *\([0-9][0-9]*\).*/\1/p' "$log" | tail -n 1)
    else
        (cd "$rd" && TMPDIR=$rd/tmp exec "$exe" "$@") >"$log" 2>&1 &
        pid=$!
        peak=0
        while kill -0 "$pid" 2>/dev/null; do
            v=$(rss_of "$pid")
            [ -n "$v" ] && [ "$v" -gt "$peak" ] && peak=$v
            if [ -n "$TMO" ]; then
                t=$(now)
                if awk -v a="$t0" -v b="$t" -v m="$TMO" 'BEGIN { exit !(b - a >= m) }'; then
                    kill -9 "$pid" 2>/dev/null
                    timedout=1
                fi
            fi
            sleep $NAP
        done
        wait "$pid"
        rc=$?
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
    names=$(sed -n 's/^test \(.*\) \.\.\. FAILED$/\1/p' "$log" | tr '\n' ' ')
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
echo "- Skipped: ${SKIP:-none}"
echo "- A \"NORESULT\" or \"TIMEOUT\" executable counts as 1 failed."
report t1 "threads=1 (--test-threads=1)"
report def "threads=default"
echo
for m in t1 def; do
    if [ $m = t1 ]; then lab=1; else lab=default; fi
    awk -F'\t' -v lab="$lab" '{ p += $2; f += $3; i += $4; l += $8 }
        END { printf "VERDICT threads=%s passed=%d failed=%d ignored=%d leaks=%d\n", lab, p, f, i, l }' "$OUT/rows.$m"
done
