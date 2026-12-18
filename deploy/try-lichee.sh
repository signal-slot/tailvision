#!/bin/sh
# SPDX-License-Identifier: MIT
#
# Tries one locally built tailvision binary on a LicheeRV Nano that already
# runs tailvision, and puts the old one back afterwards:
#
#   deploy/try-lichee.sh root@licheervnano-xxxx    install the new binary
#   deploy/try-lichee.sh --restore root@...        put the kept original back
#
# Only the binary is touched: no cvi-still, no init scripts, no Tailscale and
# no settings. The unit's previous /usr/bin/tailvision is kept once, as
# /usr/bin/tailvision.orig, and that copy is never overwritten, so repeated
# trials always restore the same original. Unlike deploy/install-lichee.sh
# this installs nothing else and expects tailvision to be on the unit already.
#
# Builds nothing: run `cargo build --release --target riscv64gc-unknown-linux-musl`
# first. SSH and SCP can be overridden as in install-lichee.sh (e.g.
# SSH="sshpass -p root ssh" SCP="sshpass -p root scp" for a fresh board). The
# health check asks http://127.0.0.1/ on the unit, i.e. the default --bind; a
# unit started with another port has to be checked by hand.
set -eu

mode=install
case "${1:-}" in
    --restore) mode=restore; shift ;;
    -h | --help)
        echo "usage: $0 [--restore] root@host"
        exit 0
        ;;
esac
host="${1:-}"
if [ -z "$host" ] || [ "$#" -ne 1 ]; then
    echo "usage: $0 [--restore] root@host" >&2
    exit 2
fi

# Cargo puts the build under $CARGO_TARGET_DIR when set (relative to the
# directory cargo runs in, the repository root here).
dir="$(cd "$(dirname "$0")/.." && pwd)"
SSH="${SSH:-ssh}"
SCP="${SCP:-scp}"
target_dir="${CARGO_TARGET_DIR:-target}"
case "$target_dir" in /*) ;; *) target_dir="$dir/$target_dir" ;; esac
bin="$target_dir/riscv64gc-unknown-linux-musl/release/tailvision"

if [ "$mode" = install ] && [ ! -x "$bin" ]; then
    echo "$bin not built; run: cargo build --release --target riscv64gc-unknown-linux-musl" >&2
    exit 1
fi

# /tmp is a small RAM disk on the unit, so the binary waits in /root.
# shellcheck disable=SC2086
$SSH "$host" 'mkdir -p /root/.tv-install'

if [ "$mode" = restore ]; then
    # Copied, not moved: /usr/bin/tailvision.orig stays for the next restore.
    # shellcheck disable=SC2086
    $SSH "$host" 'set -eu
        [ -f /usr/bin/tailvision.orig ] || {
            echo "/usr/bin/tailvision.orig is missing; nothing to restore" >&2
            exit 1
        }
        cp -p /usr/bin/tailvision.orig /root/.tv-install/tailvision.new'
else
    echo ">> $bin -> $host:/root/.tv-install/tailvision.new"
    # shellcheck disable=SC2086
    $SCP "$bin" "$host:/root/.tv-install/tailvision.new"
fi

# The remote script is one single-quoted argument so that nothing in it is
# expanded here: $SSH may be a wrapper (SC2086), and its $name are the unit's
# own shell variables (SC2016).
# shellcheck disable=SC2086,SC2016
$SSH "$host" 'set -eu
    [ -f /usr/bin/tailvision ] || {
        echo "/usr/bin/tailvision is missing; use deploy/install-lichee.sh first" >&2
        exit 1
    }
    [ -x /etc/init.d/S96tailvision ] || {
        echo "/etc/init.d/S96tailvision is missing; use deploy/install-lichee.sh first" >&2
        exit 1
    }
    [ -f /root/.tv-install/tailvision.new ] || { echo "nothing staged in /root/.tv-install" >&2; exit 1; }
    cd /root/.tv-install
    # The kept original is made once and never replaced: the first copy is the
    # reference every later trial and every --restore goes back to.
    [ -e /usr/bin/tailvision.orig ] || cp -p /usr/bin/tailvision /usr/bin/tailvision.orig
    chmod 755 tailvision.new
    # mv is a rename inside one filesystem, so the running binary keeps its
    # inode and is not disturbed by the swap.
    mv -f tailvision.new /usr/bin/tailvision
    /etc/init.d/S96tailvision restart

    # One 30 s budget for both halves: the process is up and the web server
    # answers. / answers 403 to a client that is on neither the hotspot nor
    # the tailnet, so any reply at all means it is listening.
    have_curl=no
    if command -v curl >/dev/null 2>&1; then have_curl=yes; fi
    url=http://127.0.0.1/
    running=no
    code=
    n=0
    while [ "$n" -lt 30 ]; do
        if pidof tailvision >/dev/null 2>&1; then running=yes; fi
        if [ "$running" = yes ]; then
            if [ "$have_curl" = no ]; then
                break
            fi
            code=$(curl -s -o /dev/null -m 3 -w "%{http_code}" "$url" 2>/dev/null || true)
            if [ -n "$code" ] && [ "$code" != 000 ]; then
                break
            fi
        fi
        sleep 1
        n=$((n + 1))
    done
    healthy=no
    if [ "$running" = yes ] && [ "$have_curl" = no ]; then
        healthy=yes
    elif [ "$running" = yes ] && [ -n "$code" ] && [ "$code" != 000 ]; then
        healthy=yes
    fi

    if [ "$running" = yes ]; then
        echo ">> tailvision is running (pid $(pidof tailvision))"
    else
        echo ">> tailvision did not come up within 30 s"
    fi
    if [ "$have_curl" = no ]; then
        echo ">> curl is not on the unit; the HTTP check was skipped"
    elif [ -n "$code" ] && [ "$code" != 000 ]; then
        echo ">> $url answered HTTP $code"
    else
        echo ">> $url did not answer within 30 s"
    fi

    echo "--- files"
    ls -l /usr/bin/tailvision /usr/bin/tailvision.orig
    echo "--- sha256"
    sha256sum /usr/bin/tailvision /usr/bin/tailvision.orig
    # S96tailvision pipes the binary into logger -t tailvision, so the service
    # log is the syslog; /var/log/messages is where it lands on this image.
    echo "--- last 20 log lines"
    log=$(logread 2>/dev/null | grep tailvision | tail -20 || true)
    [ -n "$log" ] || log=$(tail -20 /var/log/messages 2>/dev/null || true)
    if [ -n "$log" ]; then
        echo "$log"
    else
        echo "(no tailvision lines in logread or /var/log/messages)"
    fi

    cd / && rm -rf /root/.tv-install
    [ "$healthy" = yes ]'