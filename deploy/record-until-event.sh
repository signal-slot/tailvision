#!/bin/sh
# SPDX-License-Identifier: MIT
# Keeps recording until tailvision's glitch finder reports events. For an
# intermittent flicker (once every 2 s, or once in 14 min): GET /record.mp4
# again and again and stop at the first recording whose
# X-Tailvision-Glitch-Events header is >= 1.
#
#   deploy/record-until-event.sh --url http://unit --key KEY [--seconds 20]
#       [--region x0,y0,x1,y1] [--max-tries N] [--max-minutes M]
#       [--out DIR] [--keep-all]
#
# Needs curl; ffprobe is optional (a one-line summary of the saved file).
# Only the HTTP API is used; the watched device is never touched.
# Prints one `try N/M: ...` line per try and a last line, either
#   RESULT events=N tries=T file=PATH     (exit 0)
#   RESULT none tries=T                   (exit 1, limits reached)
#   RESULT error tries=T reason=...       (exit 2, auth failure or server down)
set -eu

usage() {
    cat <<USAGE
usage: $0 --url URL --key KEY [--seconds S] [--region X0,Y0,X1,Y1]
          [--max-tries N] [--max-minutes M] [--out DIR] [--keep-all]

  --url URL         tailvision base URL, e.g. http://tailvision-01
  --key KEY         bearer key
  --seconds S       length of each recording (default 20)
  --region BOX      box around the screen, as the record tool takes it:
                    x0,y0,x1,y1 in capture_debug pixels (default: none)
  --max-tries N     stop after N recordings (default 30; 0 = no limit,
                    then --max-minutes is required)
  --max-minutes M   stop starting new recordings after M minutes (default: no limit)
  --out DIR         where recordings and headers go (default ./record-until-event)
  --keep-all        also keep the MP4 of tries without events (default: only
                    the headers are kept for those, to save disk)
USAGE
}

die() { echo "$0: $*" >&2; usage >&2; exit 2; }

url= key= seconds=20 region= max_tries=30 max_min=0 out=record-until-event keep_all=0
while [ $# -gt 0 ]; do
    case "$1" in
        -h|--help) usage; exit 0 ;;
        --keep-all) keep_all=1; shift; continue ;;
        --url|--key|--seconds|--region|--max-tries|--max-minutes|--out)
            [ $# -ge 2 ] || die "$1 needs a value" ;;
    esac
    case "$1" in
        --url) url=$2 ;;
        --key) key=$2 ;;
        --seconds) seconds=$2 ;;
        --region) region=$2 ;;
        --max-tries) max_tries=$2 ;;
        --max-minutes) max_min=$2 ;;
        --out) out=$2 ;;
        *) die "unknown argument: $1" ;;
    esac
    shift 2
done
[ -n "$url" ] || die "--url is required"
[ -n "$key" ] || die "--key is required"
for n in "$seconds" "$max_tries" "$max_min"; do
    case "$n" in ''|*[!0-9]*) die "not a whole number: $n" ;; esac
done
[ "$seconds" -ge 1 ] || die "--seconds must be at least 1"
[ "$max_tries" -gt 0 ] || [ "$max_min" -gt 0 ] || die "give --max-tries or --max-minutes"
case "$region" in
    *[!0-9.,-]*) die "region must be four comma-separated numbers: $region" ;;
esac
command -v curl >/dev/null 2>&1 || die "curl not found"
mkdir -p "$out"

url=${url%/}
query="seconds=$seconds"
[ -z "$region" ] || query="$query&region=$region"
total=$max_tries
[ "$total" -gt 0 ] || total="?"

start=$(date +%s)
tries=0 bad=0
reason=
while :; do
    if [ "$max_tries" -gt 0 ] && [ "$tries" -ge "$max_tries" ]; then break; fi
    if [ "$max_min" -gt 0 ] && [ $(($(date +%s) - start)) -ge $((max_min * 60)) ]; then break; fi
    tries=$((tries + 1))
    f="$out/try-$tries.mp4"
    h="$out/try-$tries.headers"
    # The key goes through curl's stdin config, not the command line.
    code=$(printf 'header = "Authorization: Bearer %s"\n' "$key" |
        curl -sS -K - --max-time $((seconds + 60)) -D "$h" -o "$f" \
            -w '%{http_code}' "$url/record.mp4?$query" 2>"$out/curl.err") || code=000
    case "$code" in
        200)
            bad=0
            ev=$(tr -d '\r' <"$h" | sed -n 's/^[Xx]-[Tt]ailvision-[Gg]litch-[Ee]vents:[ \t]*//p' | tail -n 1)
            case "$ev" in ''|*[!0-9]*)
                echo "try $tries/$total: no usable x-tailvision-glitch-events header (got '${ev}')"
                rm -f "$f"
                echo "RESULT error tries=$tries reason=no-glitch-events-header"
                exit 2 ;;
            esac
            info=
            if [ -n "$(command -v ffprobe 2>/dev/null)" ]; then
                info=$(ffprobe -v error -select_streams v:0 \
                    -show_entries stream=codec_name:format=duration \
                    -of csv=p=0 "$f" 2>/dev/null | tr '\n' ' ') || info=
                [ -z "$info" ] || info=" ffprobe=${info% }"
            fi
            if [ "$ev" -ge 1 ]; then
                echo "try $tries/$total: events=$ev file=$f$info"
                echo "RESULT events=$ev tries=$tries file=$f"
                exit 0
            fi
            echo "try $tries/$total: events=0$info"
            [ "$keep_all" -eq 1 ] || rm -f "$f" ;;
        401|403)
            echo "try $tries/$total: auth failed (HTTP $code); check --key"
            rm -f "$f"
            echo "RESULT error tries=$tries reason=auth-failed"
            exit 2 ;;
        *)
            bad=$((bad + 1))
            rm -f "$f"
            reason=$(tr '\n' ' ' <"$out/curl.err")
            [ "$code" = 000 ] || reason="HTTP $code $reason"
            echo "try $tries/$total: failed ($bad in a row): ${reason:-no answer}"
            if [ "$bad" -ge 3 ]; then
                echo "RESULT error tries=$tries reason=server-unreachable"
                exit 2
            fi
            sleep "${RECORD_UNTIL_EVENT_RETRY_SLEEP:-5}" ;;
    esac
done
echo "RESULT none tries=$tries"
exit 1
