#!/bin/bash
# SPDX-License-Identifier: MIT
#
# Proves the harness (run prepare.sh first): on the host it checks that
# run.sh passes the guest command's exit status through, then boots the
# guest and, inside it, builds a USB HID touchscreen gadget by hand in
# configfs, binds it to dummy_udc.0 and reads it back through the same
# kernel's USB host side: the /dev/input/event* device's ABS ranges and a
# written report, with evtest and with python-evdev. Prints PASS/FAIL lines;
# exits 0 only if every check passed.
#
# Emulation only: dummy_hcd is a software UDC + host controller in one
# kernel; no board, no real UDC (dwc2, the SG2002's) and no USB cable.
set -uo pipefail

HERE=$(cd "$(dirname "$0")" && pwd)
fails=0
pass() { echo "PASS: $*"; }
fail() { echo "FAIL: $*"; fails=$((fails + 1)); }
check() { local what=$1; shift; if "$@"; then pass "$what"; else fail "$what"; fi; }

if [ "${1:-}" != --in-guest ]; then
    # ------------------------------------------------------------- host side
    for c in true false "exit 7"; do
        want=0; [ "$c" = false ] && want=1; [ "$c" = "exit 7" ] && want=7
        "$HERE/run.sh" sh -c "$c" >/dev/null
        got=$?
        check "run.sh '$c' exits $want (got $got)" [ "$got" = "$want" ]
    done
    "$HERE/run.sh" "$HERE/smoke.sh" --in-guest
    got=$?
    check "guest smoke (exit $got)" [ "$got" = 0 ]
    [ $fails = 0 ] && echo "smoke: all PASS" || echo "smoke: $fails FAIL"
    [ $fails = 0 ]
    exit
fi

# ---------------------------------------------------------------- guest side
[ "${HID_QEMU_IN_GUEST:-}" = 1 ] || { echo "--in-guest is for run.sh's guest" >&2; exit 2; }

G=/sys/kernel/config/usb_gadget/hidq_smoke
UDC=dummy_udc.0
PRODUCT="HIDQ Smoke Touch"
# The guest's /root is a tmpfs of its own (run.sh sets HOME=/root)
evlog=${HOME:-/root}/evtest.log

check "UDC $UDC present" [ -e /sys/class/udc/$UDC ]

# Touchscreen: 1-bit tip switch + 7 bits padding, X and Y 16-bit 0..32767.
# 5-byte input report: [tip, x lo, x hi, y lo, y hi].
desc='\x05\x0d\x09\x04\xa1\x01\x09\x22\xa1\x02\x09\x42\x15\x00\x25\x01\x75\x01\x95\x01\x81\x02\x95\x07\x81\x03\x05\x01\x09\x30\x26\xff\x7f\x75\x10\x95\x01\x81\x02\x09\x31\x81\x02\xc0\xc0'

make_gadget() {
    mkdir "$G" || return 1
    echo 0x1d6b > "$G/idVendor"     # Linux Foundation
    echo 0x0104 > "$G/idProduct"    # Multifunction Composite Gadget
    mkdir "$G/strings/0x409"
    echo hidq > "$G/strings/0x409/manufacturer"
    echo "$PRODUCT" > "$G/strings/0x409/product"
    echo 0001 > "$G/strings/0x409/serialnumber"
    mkdir "$G/configs/c.1"
    mkdir "$G/functions/hid.touch"
    echo 0 > "$G/functions/hid.touch/protocol"
    echo 0 > "$G/functions/hid.touch/subclass"
    echo 5 > "$G/functions/hid.touch/report_length"
    # shellcheck disable=SC2059 # $desc is a constant of \xHH escapes for printf to expand
    printf "$desc" > "$G/functions/hid.touch/report_desc"
    ln -s "$G/functions/hid.touch" "$G/configs/c.1/"
    echo $UDC > "$G/UDC"
}
check "configfs HID gadget built and bound to $UDC" make_gadget
check "report_desc written (45 bytes)" [ "$(wc -c < "$G/functions/hid.touch/report_desc")" = 45 ]

hidg=
for _ in $(seq 50); do
    [ -c /dev/hidg0 ] && { hidg=/dev/hidg0; break; }
    sleep 0.1
done
check "gadget side: /dev/hidg0" [ -n "$hidg" ]

# Host side: the input device the HID class driver made for our product
ev=
for _ in $(seq 100); do
    for n in /sys/class/input/event*; do
        [ -e "$n/device/name" ] || continue
        case $(cat "$n/device/name") in *"$PRODUCT"*) ev=/dev/input/$(basename "$n") ;; esac
    done
    [ -n "$ev" ] && [ -c "$ev" ] && break
    sleep 0.1
done
check "host side: input device for \"$PRODUCT\" (${ev:-none})" [ -n "$ev" ]
if [ -z "$ev" ] || [ -z "$hidg" ]; then
    echo "--- dmesg"; dmesg | tail -n 30
    exit 1
fi
drv=$(basename "$(readlink -f "/sys/class/input/${ev#/dev/input/}/device/../../driver")")
echo "info: $ev, HID driver: $drv"

# --- evtest: capabilities (ABS ranges) and events from two written reports
evtest "$ev" > "$evlog" 2>&1 &
evpid=$!
sleep 1
printf '\x01\x00\x40\x00\x20' > "$hidg"    # tip down at (16384, 8192)
sleep 0.3
printf '\x00\x00\x40\x00\x20' > "$hidg"    # tip up
sleep 0.5
kill $evpid 2>/dev/null; wait $evpid 2>/dev/null
echo "--- evtest $ev"; cat "$evlog"; echo "---"
for axis in ABS_X ABS_Y; do
    check "evtest: $axis Min 0 Max 32767" \
        sh -c "grep -A6 '($axis)' '$evlog' | grep -q 'Min *0\$' && grep -A6 '($axis)' '$evlog' | grep -q 'Max *32767\$'"
done
check "evtest: BTN_TOUCH capability" grep -q '(BTN_TOUCH)$' "$evlog"
check "evtest: ABS_X 16384" grep -q 'code 0 (ABS_X), value 16384$' "$evlog"
check "evtest: ABS_Y 8192" grep -q 'code 1 (ABS_Y), value 8192$' "$evlog"
check "evtest: BTN_TOUCH down" grep -q 'code 330 (BTN_TOUCH), value 1$' "$evlog"
check "evtest: BTN_TOUCH up" grep -q 'code 330 (BTN_TOUCH), value 0$' "$evlog"

# --- python-evdev: the same through the Python reader
python3 - "$ev" "$hidg" <<'EOF' || fails=$((fails + 1))
import select, sys, time
import evdev
from evdev import ecodes as e

dev = evdev.InputDevice(sys.argv[1])
bad = 0
def check(what, ok):
    global bad
    print(("PASS" if ok else "FAIL") + ": python-evdev: " + what)
    bad += not ok

caps = dev.capabilities(absinfo=True)
absinfo = dict(caps.get(e.EV_ABS, []))
for code, name in ((e.ABS_X, "ABS_X"), (e.ABS_Y, "ABS_Y")):
    a = absinfo.get(code)
    check(f"{name} range {a and (a.min, a.max)} == (0, 32767)", a is not None and (a.min, a.max) == (0, 32767))
check("BTN_TOUCH capability", e.BTN_TOUCH in caps.get(e.EV_KEY, []))

with open(sys.argv[2], "wb", buffering=0) as g:
    g.write(bytes([1, 0xff, 0x7f, 0x00, 0x00]))  # tip down at (32767, 0)
    time.sleep(0.2)
    g.write(bytes([0, 0xff, 0x7f, 0x00, 0x00]))  # tip up
seen = []
end = time.time() + 3
while time.time() < end and not (seen and seen[-1] == ("BTN_TOUCH", 0)):
    if select.select([dev], [], [], 0.5)[0]:
        for ev in dev.read():
            if ev.type == e.EV_ABS:
                seen.append((e.ABS[ev.code], ev.value))
            elif ev.type == e.EV_KEY:
                seen.append((e.BTN[ev.code] if ev.code in e.BTN else e.KEY[ev.code], ev.value))
print("info: python-evdev events:", seen)
check("ABS_X 32767", ("ABS_X", 32767) in seen)
check("ABS_Y 0", ("ABS_Y", 0) in seen)
check("BTN_TOUCH down then up", ("BTN_TOUCH", 1) in seen and seen[-1] == ("BTN_TOUCH", 0)
      and seen.index(("BTN_TOUCH", 1)) < len(seen) - 1)
sys.exit(1 if bad else 0)
EOF

# --- teardown: unbind and remove, the way a gadget is taken down
teardown() {
    echo "" > "$G/UDC" &&
        rm "$G/configs/c.1/hid.touch" &&
        rmdir "$G/strings/0x409" "$G/configs/c.1" "$G/functions/hid.touch" "$G"
}
check "teardown: unbind + rmdir" teardown
sleep 0.5
check "teardown: $ev gone" [ ! -e "$ev" ]
check "teardown: /dev/hidg0 gone" [ ! -e /dev/hidg0 ]

[ $fails = 0 ] && echo "guest smoke: all PASS" || echo "guest smoke: $fails FAIL"
[ $fails = 0 ]
