#!/bin/bash
# SPDX-License-Identifier: MIT
#
# tailvision's own gadget code end to end on dummy_udc (run prepare.sh
# first): builds the test binary (cargo test --no-run; the path is taken
# from cargo's JSON output) and runs the opt-in test
# gadget::e2e_tests::gadget_end_to_end_on_dummy_udc as root in the
# harness guest with TAILVISION_GADGET_E2E=1. The test calls
# Gadget::setup, which builds /sys/kernel/config/usb_gadget/tailvision
# and binds dummy_udc.0, drives tap/swipe/key/type_text, reads the host
# side with python-evdev, and re-runs the rebuild and teardown paths.
# Prints the test's PASS/FAIL/INFO lines; exits 0 only if the test passed
# and printed no FAIL.
#
#   tools/hid-gadget-qemu/e2e.sh [--log FILE]
#
# Emulation only: dummy_hcd is a software UDC + host controller in one
# kernel; no board, and the real UDCs (the Pi's dwc2, the SG2002's) are
# not exercised.
set -uo pipefail

HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
TEST=gadget::e2e_tests::gadget_end_to_end_on_dummy_udc
log=
[ "${1:-}" = --log ] && { log=${2:?--log needs a file}; shift 2; }

cd "$ROOT" || exit 1
# cargo/rustc/the linker put their temporary files in $TMPDIR, else /tmp:
# keep them in the harness directory unless TMPDIR points somewhere else.
# Only cargo gets it (run.sh keeps choosing its run directory as before).
cargo_tmp=${TMPDIR:-}
case $(realpath -m -- "${cargo_tmp:-/tmp}") in
/tmp | /tmp/* | /var/tmp | /var/tmp/*)
    hd=${HID_QEMU_DIR:-${CONNECTED_DEPS_DIR:+$CONNECTED_DEPS_DIR/tailvision-hid-qemu}}
    [ -n "$hd" ] || { echo "FAIL: set CONNECTED_DEPS_DIR (or HID_QEMU_DIR)"; exit 1; }
    cargo_tmp=$hd/tmp
    mkdir -p "$cargo_tmp" || exit 1
    ;;
esac
json=$(TMPDIR=$cargo_tmp cargo test --no-run --message-format=json) || { echo "FAIL: cargo test --no-run"; exit 1; }
bin=$(printf '%s\n' "$json" | python3 -c '
import json, sys
for line in sys.stdin:
    try:
        m = json.loads(line)
    except ValueError:
        continue
    if m.get("reason") == "compiler-artifact" and m.get("executable") \
            and m.get("target", {}).get("name") == "tailvision" \
            and "bin" in m["target"].get("kind", []) and m.get("profile", {}).get("test"):
        print(m["executable"])
')
if [ -z "$bin" ] || [ ! -x "$bin" ]; then echo "FAIL: no test executable in cargo's output"; exit 1; fi
echo "info: test binary $bin"

# The test must not see a faked board (it would take the LicheeRV path).
unset TAILVISION_DT_MODEL
out=$(TAILVISION_GADGET_E2E=1 "$HERE/run.sh" \
    "$bin" --ignored --exact "$TEST" --nocapture --test-threads=1 2>&1)
st=$?
[ -n "$log" ] && printf '%s\n' "$out" > "$log"
printf '%s\n' "$out" | grep -E '^(PASS|FAIL|INFO|e2e:|test |thread |  )' || true

npass=$(printf '%s\n' "$out" | grep -c '^PASS:')
nfail=$(printf '%s\n' "$out" | grep -c '^FAIL:')
ran=$(printf '%s\n' "$out" | grep -c '^test result: ok\. 1 passed')
if [ "$st" = 0 ] && [ "$nfail" = 0 ] && [ "$ran" = 1 ] && [ "$npass" -gt 0 ]; then
    echo "e2e.sh: PASS ($npass checks)"
    exit 0
fi
[ "$ran" = 1 ] || printf '%s\n' "$out" | tail -n 40
echo "e2e.sh: FAIL (exit $st, $npass PASS, $nfail FAIL, test ran ok: $ran)"
exit 1
