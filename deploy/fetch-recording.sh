#!/bin/sh
# SPDX-License-Identifier: MIT
# Downloads a tailvision recording and checks it with ffprobe and ffmpeg.
#
#   deploy/fetch-recording.sh --url URL [--key KEY] [-o out.mp4]
#
# URL is /record.mp4?seconds=N or /recordings/<name> on a tailvision unit.
# KEY is sent as "Authorization: Bearer KEY" (through curl's stdin, so it does
# not show up in the process list). Without -o the file is named after the
# last part of the URL path (recording.mp4 when there is none).
#
# Prints, as key=value lines: codec, width, height, avg_frame_rate,
# r_frame_rate, nb_frames, duration; a "WARN" line when avg_frame_rate and
# r_frame_rate differ (variable frame timing: dropped frames); every
# X-Tailvision-* response header seen; and "PASS decode" or
# "FAIL decode: <first error>" from a full decode with ffmpeg.
# Exit status: 0 when the file downloaded and decodes, 1 when the download or
# the decode failed, 2 for bad usage.
#
# Needs: curl, ffprobe, ffmpeg.
set -eu

usage() {
    echo "usage: ${0##*/} --url URL [--key KEY] [-o out.mp4]" >&2
    exit 2
}

url=
key=
out=
while [ $# -gt 0 ]; do
    case "$1" in
        --url) [ $# -ge 2 ] || usage; url=$2; shift ;;
        --key) [ $# -ge 2 ] || usage; key=$2; shift ;;
        -o) [ $# -ge 2 ] || usage; out=$2; shift ;;
        -h|--help) usage ;;
        *) usage ;;
    esac
    shift
done
[ -n "$url" ] || usage

if [ -z "$out" ]; then
    out=${url%%[?#]*}
    out=${out##*/}
    case "$out" in
        ''|*:*) out=recording.mp4 ;;
    esac
fi

work=$(mktemp -d "${TMPDIR:-/tmp}/fetch-recording.XXXXXX")
trap 'rm -rf "$work"' EXIT HUP INT TERM
hdrs=$work/headers
part=$work/download

# -f: an HTTP error status is a failure (and no body is kept).
if [ -n "$key" ]; then
    if ! printf 'header = "Authorization: Bearer %s"\n' "$key" |
        curl -sS -f -L -K - -D "$hdrs" -o "$part" "$url"; then
        echo "FAIL download: $url" >&2
        exit 1
    fi
else
    if ! curl -sS -f -L -D "$hdrs" -o "$part" "$url"; then
        echo "FAIL download: $url" >&2
        exit 1
    fi
fi
mv "$part" "$out"
echo "file=$out"

# X-Tailvision-* headers (all responses of a redirect chain; CR removed).
tr -d '\r' < "$hdrs" | grep -i '^x-tailvision-' || true

probe=$(ffprobe -v error -select_streams v:0 \
    -show_entries stream=codec_name,width,height,avg_frame_rate,r_frame_rate,nb_frames:format=duration \
    -of default=noprint_wrappers=1 "$out" 2>&1) || {
    echo "FAIL probe: $(printf '%s\n' "$probe" | head -n 1)"
    probe=
}
printf '%s\n' "$probe" | sed 's/^codec_name=/codec=/'

avg=$(printf '%s\n' "$probe" | sed -n 's/^avg_frame_rate=//p' | head -n 1)
r=$(printf '%s\n' "$probe" | sed -n 's/^r_frame_rate=//p' | head -n 1)
if [ -n "$avg" ] && [ -n "$r" ]; then
    differ=$(awk -v a="$avg" -v r="$r" 'function v(s,  p) {
        n = split(s, p, "/"); if (n == 2) return (p[2] + 0 == 0) ? 0 : p[1] / p[2]; return s + 0 }
        BEGIN { x = v(a); y = v(r); d = x - y; if (d < 0) d = -d
            print (d > 0.001 * (y > x ? y : x)) ? 1 : 0 }')
    if [ "$differ" = 1 ]; then
        echo "WARN avg_frame_rate=$avg differs from r_frame_rate=$r: variable frame timing (dropped frames)"
    fi
fi

dec=$(ffmpeg -v error -i "$out" -f null - 2>&1 </dev/null) && rc=0 || rc=$?
if [ "$rc" -ne 0 ] || [ -n "$dec" ]; then
    echo "FAIL decode: $(printf '%s\n' "$dec" | head -n 1)"
    exit 1
fi
echo "PASS decode"
