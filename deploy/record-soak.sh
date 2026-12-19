#!/bin/sh
# SPDX-License-Identifier: MIT
# Soak test for tailvision's recording: N recordings back to back from a host,
# each checked with ffprobe, with memory and disk sampled on the unit between
# runs (the LicheeRV Nano has about 56 MB of free RAM, so a leak shows fast).
#
#   deploy/record-soak.sh --url http://unit --key KEY [--count 10]
#       [--seconds 10] [--ssh root@unit] [--max-mem-drop-mb 8]
#       [--max-disk-growth-mb 64] [--tolerance 1]
#
# Needs curl and ffprobe on the host; ssh is optional (without it only the
# downloads and the files are checked). Prints one `PASS|FAIL soak: ...` line
# per run, then per check, then a summary; exits 1 if any line is FAIL.
set -eu

usage() {
    cat <<USAGE
usage: $0 --url URL --key KEY [--count N] [--seconds S] [--ssh USER@HOST]
          [--max-mem-drop-mb MB] [--max-disk-growth-mb MB] [--tolerance S]

  --url URL              tailvision base URL, e.g. http://tailvision-02
  --key KEY              bearer key
  --count N              recordings to make (default 10)
  --seconds S            length of each recording (default 10)
  --ssh USER@HOST        sample MemAvailable, tailvision RSS and df /root
  --max-mem-drop-mb MB   FAIL if MemAvailable falls by more than this between
                         the first and last sample (default 8)
  --max-disk-growth-mb MB  FAIL if /root use grows by more than this, i.e.
                         retention is not holding (default 64)
  --tolerance S          allowed difference of ffprobe duration (default 1)
USAGE
}

die() { echo "$0: $*" >&2; usage >&2; exit 2; }

url= key= count=10 seconds=10 ssh_target= mem_mb=8 disk_mb=64 tol=1
while [ $# -gt 0 ]; do
    case "$1" in
        -h|--help) usage; exit 0 ;;
        --url|--key|--count|--seconds|--ssh|--max-mem-drop-mb|--max-disk-growth-mb|--tolerance)
            [ $# -ge 2 ] || die "$1 needs a value" ;;
    esac
    case "$1" in
        --url) url=$2 ;;
        --key) key=$2 ;;
        --count) count=$2 ;;
        --seconds) seconds=$2 ;;
        --ssh) ssh_target=$2 ;;
        --max-mem-drop-mb) mem_mb=$2 ;;
        --max-disk-growth-mb) disk_mb=$2 ;;
        --tolerance) tol=$2 ;;
        *) die "unknown argument: $1" ;;
    esac
    shift 2
done
[ -n "$url" ] || die "--url is required"
[ -n "$key" ] || die "--key is required"
for n in "$count" "$seconds" "$mem_mb" "$disk_mb" "$tol"; do
    case "$n" in ''|*[!0-9.]*) die "not a number: $n" ;; esac
done
case "$count" in *.*|0) die "--count must be a positive integer" ;; esac
command -v curl >/dev/null 2>&1 || die "curl not found"
command -v ffprobe >/dev/null 2>&1 || die "ffprobe not found"

work="$(mktemp -d "${TMPDIR:-/tmp}/record-soak.XXXXXX")"
trap 'rm -rf "$work"' EXIT INT TERM

# Prints "MemAvailable_kB RSS_kB RootUsed_kB" for the unit.
sample() {
    ssh -o BatchMode=yes -o ConnectTimeout=10 "$ssh_target" '
        mem=$(awk "/^MemAvailable:/{print \$2}" /proc/meminfo)
        pid=$(pidof tailvision | cut -d" " -f1)
        rss=0
        [ -z "$pid" ] || rss=$(awk "/^VmRSS:/{print \$2}" /proc/$pid/status)
        used=$(df -k /root | awk "NR==2{print \$3}")
        echo "${mem:-0} ${rss:-0} ${used:-0}"
    ' 2>/dev/null
}

fails=0
dl_fail=0
first_mem= first_used= last_mem= last_used=
sample_line=

take() { # $1 = label; sets sample_line, first_*/last_*
    sample_line=
    [ -n "$ssh_target" ] || return 0
    s=$(sample) || s=
    set -- $s
    if [ $# -ne 3 ]; then
        sample_line=" sample=unavailable"
        return 0
    fi
    [ -n "$first_mem" ] || { first_mem=$1; first_used=$3; }
    last_mem=$1 last_used=$3
    sample_line=" mem_avail_kb=$1 rss_kb=$2 root_used_kb=$3"
}

take start
for i in $(seq 1 "$count" 2>/dev/null || awk -v n="$count" 'BEGIN{for(i=1;i<=n;i++)print i}'); do
    f="$work/rec-$i.mp4"
    ok=1 why=
    if ! curl -fsS --max-time $((seconds + 60)) \
        -H "Authorization: Bearer $key" \
        -o "$f" "$url/record.mp4?seconds=$seconds" 2>"$work/curl.err"; then
        ok=0 dl_fail=$((dl_fail + 1))
        why="download failed: $(tr '\n' ' ' <"$work/curl.err")"
    else
        probe=$(ffprobe -v error -select_streams v:0 \
            -show_entries stream=codec_name:format=duration \
            -of default=noprint_wrappers=1 "$f" 2>&1) || probe=
        codec=$(echo "$probe" | sed -n 's/^codec_name=//p' | head -n 1)
        dur=$(echo "$probe" | sed -n 's/^duration=//p' | head -n 1)
        if [ "$codec" != h264 ]; then
            ok=0 why="codec=${codec:-none}"
        elif ! awk -v d="${dur:-x}" -v s="$seconds" -v t="$tol" \
            'BEGIN{if (d !~ /^[0-9.]+$/) exit 1; x=d-s; if (x<0) x=-x; exit !(x<=t)}'; then
            ok=0 why="duration=${dur:-none}s, wanted $seconds+-$tol"
        fi
    fi
    size=$(wc -c <"$f" 2>/dev/null || echo 0)
    rm -f "$f"
    take "run $i"
    if [ $ok -eq 1 ]; then
        echo "PASS soak: run $i/$count h264 duration=${dur}s bytes=$size$sample_line"
    else
        fails=$((fails + 1))
        echo "FAIL soak: run $i/$count $why$sample_line"
    fi
done

if [ -n "$ssh_target" ] && [ -n "$first_mem" ] && [ -n "$last_mem" ]; then
    drop=$(( (first_mem - last_mem) / 1024 ))
    if [ "$drop" -gt "$mem_mb" ]; then
        fails=$((fails + 1))
        echo "FAIL soak: memory MemAvailable fell ${drop} MB (first ${first_mem} kB, last ${last_mem} kB, limit ${mem_mb} MB)"
    else
        echo "PASS soak: memory MemAvailable drift $((0 - drop)) MB (first ${first_mem} kB, last ${last_mem} kB, limit -${mem_mb} MB)"
    fi
    grow=$(( (last_used - first_used) / 1024 ))
    if [ "$grow" -gt "$disk_mb" ]; then
        fails=$((fails + 1))
        echo "FAIL soak: disk /root grew ${grow} MB (limit ${disk_mb} MB): retention is not holding"
    else
        echo "PASS soak: disk /root change ${grow} MB (limit ${disk_mb} MB)"
    fi
elif [ -n "$ssh_target" ]; then
    fails=$((fails + 1))
    echo "FAIL soak: memory/disk no sample could be taken over ssh $ssh_target"
else
    echo "PASS soak: memory/disk not sampled (no --ssh)"
fi

if [ "$dl_fail" -gt 0 ]; then
    echo "FAIL soak: downloads $dl_fail of $count failed"
else
    echo "PASS soak: downloads all $count succeeded"
fi

if [ "$fails" -gt 0 ]; then
    echo "FAIL soak: summary $fails check(s) failed in $count run(s)"
    exit 1
fi
echo "PASS soak: summary $count run(s) ok"
