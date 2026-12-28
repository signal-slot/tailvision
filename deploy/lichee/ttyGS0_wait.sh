#!/bin/sh
# Run by the acm:: line of /etc/inittab before the getty on the USB console.
# Returns once the port exists and /boot/usb-console asks for a login on it:
# without that file the port is the tailvision setup console, which a getty
# must not take. Waiting here also keeps init from respawning a failing getty
# until it gives up on it for five minutes at a time.
# (A file of its own: sysvinit ignores an inittab line whose command is longer
# than 127 characters, and the loop written out in the line made it 149.)
while [ ! -e /dev/ttyGS0 ] || [ ! -e /boot/usb-console ]; do sleep 5; done
# Handover back to tailvision: tailvision decides once, at its start, whether
# the port is its setup console. If /boot/usb-console is moved aside later (and
# S96tailvision restarted), the getty started below would share ttyGS0 with
# it and split typed bytes (a root password) between the two readers. So a
# detached watcher ends the getty once the file is gone: $PPID is the `sh -c`
# of the inittab line, which execs getty, which execs /etc/ttyGS0_handler.sh,
# which execs /bin/login; the pid stays the same. It ends that pid and its
# direct children (a login's shell), TERM first, then KILL. A logged-in
# session on the port is ended too: removing the file means "no login here"
# (the farm's procedure removes it over ssh, not over this console). init
# respawns the line and the loop above waits again. The pid's start time is
# remembered, so a reused pid is never killed; the watcher ends with the pid.
# TTYGS0_POLL (seconds, default 2) is a test seam.
target=$PPID
stamp() {
    s=$(cat "/proc/$1/stat" 2>/dev/null) || return 1
    s=${s##*) }
    set -- $s
    echo "${20}"
}
start=$(stamp "$target") || exit 0
(
    kids() {
        for f in /proc/[0-9]*/stat; do
            s=$(cat "$f" 2>/dev/null) || continue
            p=${f#/proc/}
            p=${p%/stat}
            s=${s##*) }
            set -- $s
            [ "$2" = "$target" ] && echo "$p"
        done
    }
    while [ "$(stamp "$target")" = "$start" ]; do
        if [ ! -e /boot/usb-console ]; then
            all="$target $(kids)"
            kill -TERM $all 2>/dev/null
            sleep 1
            [ "$(stamp "$target")" = "$start" ] && kill -KILL $all 2>/dev/null
            exit 0
        fi
        sleep "${TTYGS0_POLL:-2}"
    done
) </dev/null >/dev/null 2>&1 &
