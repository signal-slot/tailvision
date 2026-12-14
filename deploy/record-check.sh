#!/bin/sh
# End-to-end check of tailvision's recording feature from a host, over MCP and
# plain HTTP. Prints one "PASS <name>: ..." or "FAIL <name>: ..." line per step
# and exits non-zero when any step failed.
#
#   TAILVISION_KEY=... deploy/record-check.sh http://tailvision-02 [seconds]
#
# seconds defaults to 10. The key is sent as "Authorization: Bearer <key>".
# Needs: curl, ffprobe and ffmpeg (steps 3 and 4); python3 is used for the JSON
# checks when present, otherwise a sed/grep fallback does.
# Temp files go to ${TMPDIR:-.}.
set -u

if [ $# -lt 1 ] || [ $# -gt 2 ]; then
    echo "usage: $0 http://tailvision-02 [seconds]" >&2
    exit 2
fi
base="${1%/}"
secs="${2:-10}"
case "$secs" in
'' | *[!0-9]*)
    echo "seconds must be a whole number" >&2
    exit 2
    ;;
esac
key="${TAILVISION_KEY:-}"

tmp="$(mktemp -d "${TMPDIR:-.}/record-check.XXXXXX")" || exit 2
trap 'rm -rf "$tmp"' EXIT HUP INT TERM

rc=0
pass() { echo "PASS $1: $2"; }
fail() {
    echo "FAIL $1: $2"
    rc=1
}

auth=
[ -z "$key" ] || auth="Authorization: Bearer $key"
# curl with the key, the MCP Accept header, the session header once known.
mcp() { # mcp <body-file> <out-body> <out-headers>
    set -- "$1" "$2" "$3"
    if [ -n "$auth" ] && [ -n "${sid:-}" ]; then
        curl -sS --max-time 30 -D "$3" -o "$2" -H "$auth" -H "Mcp-Session-Id: $sid" \
            -H 'Content-Type: application/json' -H 'Accept: application/json, text/event-stream' \
            --data-binary "@$1" "$base/mcp"
    elif [ -n "$auth" ]; then
        curl -sS --max-time 30 -D "$3" -o "$2" -H "$auth" \
            -H 'Content-Type: application/json' -H 'Accept: application/json, text/event-stream' \
            --data-binary "@$1" "$base/mcp"
    elif [ -n "${sid:-}" ]; then
        curl -sS --max-time 30 -D "$3" -o "$2" -H "Mcp-Session-Id: $sid" \
            -H 'Content-Type: application/json' -H 'Accept: application/json, text/event-stream' \
            --data-binary "@$1" "$base/mcp"
    else
        curl -sS --max-time 30 -D "$3" -o "$2" \
            -H 'Content-Type: application/json' -H 'Accept: application/json, text/event-stream' \
            --data-binary "@$1" "$base/mcp"
    fi
}

# --- 1. MCP initialize + tools/list -----------------------------------------
sid=
step=mcp-tools
cat >"$tmp/init.json" <<'J'
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"record-check","version":"1"}}}
J
if ! mcp "$tmp/init.json" "$tmp/init.out" "$tmp/init.hdr" 2>"$tmp/err"; then
    fail $step "initialize failed: $(cat "$tmp/err")"
else
    sid="$(sed -n 's/^[Mm][Cc][Pp]-[Ss]ession-[Ii]d:[ ]*\([^\r]*\).*/\1/p' "$tmp/init.hdr" | tr -d '\r' | head -n 1)"
    echo '{"jsonrpc":"2.0","method":"notifications/initialized"}' >"$tmp/notif.json"
    mcp "$tmp/notif.json" "$tmp/notif.out" "$tmp/notif.hdr" 2>/dev/null || true
    echo '{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}' >"$tmp/list.json"
    if ! mcp "$tmp/list.json" "$tmp/list.out" "$tmp/list.hdr" 2>"$tmp/err"; then
        fail $step "tools/list failed: $(cat "$tmp/err")"
    else
        # The reply is JSON, or an SSE stream whose "data:" lines hold JSON.
        sed -n 's/^data:[ ]*//p' "$tmp/list.out" >"$tmp/list.json.out"
        [ -s "$tmp/list.json.out" ] || cp "$tmp/list.out" "$tmp/list.json.out"
        props="seconds fps crop screen region reuse_detection"
        if command -v python3 >/dev/null 2>&1; then
            res="$(python3 -I - "$tmp/list.json.out" $props <<'PY'
import json, sys
want = sys.argv[2:]
tools = None
for line in open(sys.argv[1], encoding="utf-8", errors="replace"):
    line = line.strip()
    if not line:
        continue
    try:
        msg = json.loads(line)
    except ValueError:
        continue
    if isinstance(msg, dict) and "result" in msg and "tools" in msg["result"]:
        tools = msg["result"]["tools"]
if tools is None:
    print("no tools/list result in the reply")
    sys.exit(1)
rec = [t for t in tools if t.get("name") == "record"]
if not rec:
    print("tool `record` is missing (have: %s)" % ", ".join(t.get("name", "?") for t in tools))
    sys.exit(1)
props = (rec[0].get("inputSchema") or {}).get("properties") or {}
miss = [p for p in want if p not in props]
if miss:
    print("record.inputSchema lacks: " + " ".join(miss))
    sys.exit(1)
print("tool `record` has %s (%d tools listed)" % (" ".join(want), len(tools)))
PY
            )" && pass $step "$res" || fail $step "$res"
        else
            if ! grep -q '"name"[ ]*:[ ]*"record"' "$tmp/list.json.out"; then
                fail $step "tool \`record\` is missing"
            else
                # Crude: everything after the record tool's name must mention each property.
                after="$(sed 's/.*"name"[ ]*:[ ]*"record"//' "$tmp/list.json.out")"
                miss=
                for p in $props; do
                    case "$after" in *"\"$p\""*) ;; *) miss="$miss $p" ;; esac
                done
                if [ -n "$miss" ]; then
                    fail $step "record.inputSchema lacks:$miss"
                else
                    pass $step "tool \`record\` has $props"
                fi
            fi
        fi
    fi
fi

# --- 2. GET /record.mp4 -------------------------------------------------------
step=http-record
mp4="$tmp/rec.mp4"
t0="$(date +%s)"
if [ -n "$auth" ]; then
    code="$(curl -sS --max-time $((secs + 90)) -D "$tmp/rec.hdr" -o "$mp4" -w '%{http_code}' \
        -H "$auth" "$base/record.mp4?seconds=$secs" 2>"$tmp/err")"
else
    code="$(curl -sS --max-time $((secs + 90)) -D "$tmp/rec.hdr" -o "$mp4" -w '%{http_code}' \
        "$base/record.mp4?seconds=$secs" 2>"$tmp/err")"
fi
curl_rc=$?
took=$(($(date +%s) - t0))
if [ $curl_rc -ne 0 ]; then
    fail $step "curl failed: $(cat "$tmp/err")"
    have=0
elif [ "$code" != 200 ]; then
    fail $step "HTTP $code: $(head -c 200 "$mp4" | tr '\n' ' ')"
    have=0
elif [ ! -s "$mp4" ]; then
    fail $step "empty body"
    have=0
else
    size="$(wc -c <"$mp4" | tr -d ' ')"
    pass $step "HTTP 200, $size bytes in ${took}s for seconds=$secs"
    have=1
fi

# --- 3. ffprobe ---------------------------------------------------------------
step=ffprobe
if [ "$have" != 1 ]; then
    fail $step "no recording to probe"
elif ! command -v ffprobe >/dev/null 2>&1; then
    fail $step "ffprobe not found on this host"
else
    if ! ffprobe -v error -show_entries stream=codec_name,width,height,avg_frame_rate,nb_frames:format=duration \
        -of default=noprint_wrappers=1 "$mp4" >"$tmp/probe" 2>"$tmp/err"; then
        fail $step "ffprobe failed: $(cat "$tmp/err")"
    else
        codec="$(sed -n 's/^codec_name=//p' "$tmp/probe" | head -n 1)"
        width="$(sed -n 's/^width=//p' "$tmp/probe" | head -n 1)"
        height="$(sed -n 's/^height=//p' "$tmp/probe" | head -n 1)"
        rate="$(sed -n 's/^avg_frame_rate=//p' "$tmp/probe" | head -n 1)"
        frames="$(sed -n 's/^nb_frames=//p' "$tmp/probe" | head -n 1)"
        dur="$(sed -n 's/^duration=//p' "$tmp/probe" | tail -n 1)"
        fps="$(echo "$rate" | awk -F/ '{ if ($2 + 0 > 0) printf "%.2f", $1 / $2; else print $1 }')"
        info="codec=$codec ${width}x${height} fps=$fps (avg_frame_rate=$rate) frames=${frames:-n/a} duration=${dur}s"
        bad=
        [ "$codec" = h264 ] || bad="codec_name is '$codec', not h264"
        if ! echo "$dur" | awk -v n="$secs" '{ d = $1 - n; if (d < 0) d = -d; exit !($1 != "" && d <= 1) }'; then
            bad="${bad:+$bad; }duration '$dur' not within 1 s of $secs"
        fi
        if [ -n "$bad" ]; then
            fail $step "$bad ($info)"
        else
            pass $step "$info"
        fi
    fi
fi

# --- 4. ffmpeg decodes it cleanly ----------------------------------------------
step=ffmpeg-decode
if [ "$have" != 1 ]; then
    fail $step "no recording to decode"
elif ! command -v ffmpeg >/dev/null 2>&1; then
    fail $step "ffmpeg not found on this host"
else
    ffmpeg -v error -i "$mp4" -f null - >"$tmp/dec" 2>&1
    dec_rc=$?
    if [ $dec_rc -ne 0 ] || [ -s "$tmp/dec" ]; then
        fail $step "ffmpeg printed errors (exit $dec_rc): $(head -n 3 "$tmp/dec" | tr '\n' ' ')"
    else
        pass $step "decodes without a message"
    fi
fi

# --- 5. reply headers ------------------------------------------------------------
step=headers
if [ ! -s "$tmp/rec.hdr" ]; then
    fail $step "no reply headers captured"
else
    sed 's/\r$//' "$tmp/rec.hdr" | sed -n '/^HTTP/p;/^[Cc]ontent-[Tt]ype/p;/^[Cc]ontent-[Ll]ength/p;/[Ff][Pp][Ss]/p;/[Ff]rames/p' |
        sed 's/^/  /'
    pass $step "reply headers shown above (fps/frames headers, when the unit sends any)"
fi

[ $rc -eq 0 ] && echo "ALL PASS" || echo "SOME STEPS FAILED"
exit $rc
