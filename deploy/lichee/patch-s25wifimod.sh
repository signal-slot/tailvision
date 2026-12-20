#!/bin/sh
# SPDX-License-Identifier: MIT
# patch-s25wifimod.sh FILE: make the vendor S25wifimod load aic8800_fdrv.ko
# with aicwf_dbg_level=3, so the driver does not flood /var/log/messages while
# it is inserted (S26tailvision-wifilog is too late for that).
#
# On every non-comment line that runs insmod on a path ending in
# aic8800_fdrv.ko and does not mention aicwf_dbg_level yet, " aicwf_dbg_level=3"
# is appended. Idempotent. A missing file or no such line: nothing is touched,
# exit 0. The file is replaced (keeping its mode) only when it changed.
f=${1:-}
[ -n "$f" ] || { echo "usage: $0 S25wifimod" >&2; exit 2; }
if [ ! -f "$f" ]; then
    echo "patch-s25wifimod: $f not found, nothing to do"
    exit 0
fi
tmp="$f.tv-patch.$$"
trap 'rm -f "$tmp"' EXIT
awk '
    /^[ \t]*#/ { print; next }
    /insmod[ \t]/ && /aic8800_fdrv\.ko/ && !/aicwf_dbg_level/ {
        # the path must END in aic8800_fdrv.ko (a whole word)
        ok = 0
        for (i = 1; i <= NF; i++) if ($i ~ /aic8800_fdrv\.ko$/) ok = 1
        if (ok) { print $0 " aicwf_dbg_level=3"; next }
    }
    { print }
' "$f" > "$tmp" || { echo "patch-s25wifimod: awk failed on $f" >&2; exit 1; }
if cmp -s "$f" "$tmp"; then
    echo "patch-s25wifimod: $f needs no change"
    exit 0
fi
# Keep the mode: copy it onto the temp file, then rename over the original.
chmod --reference="$f" "$tmp" 2>/dev/null || chmod "$(stat -c %a "$f" 2>/dev/null || echo 755)" "$tmp"
mv "$tmp" "$f"
echo "patch-s25wifimod: $f now loads aic8800_fdrv.ko with aicwf_dbg_level=3"
