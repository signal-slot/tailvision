#!/bin/sh
# Installs tailvision, cvi-still and their init scripts on a running LicheeRV
# Nano (Sipeed's image) and restarts tailvision. Tailscale is installed too
# when the board has none.
#
# Usage: deploy/install-lichee.sh [--refresh-orig] root@licheervnano-xxxx
#        deploy/install-lichee.sh --restore root@licheervnano-xxxx
#
# Before replacing them, the previous /usr/bin/tailvision, /usr/bin/cvi-still
# and /usr/share/cvi-still/imx708.regs are kept as <file>.orig. An existing
# .orig is never overwritten (so the known-good original survives repeated
# installs) unless --refresh-orig is given. --restore puts the .orig files
# back and restarts /etc/init.d/S96tailvision; it installs nothing.
#
# The init scripts are backed up too, but never inside /etc/init.d: BusyBox
# rcS runs every S??* file there, so S96tailvision.orig would start a second
# tailvision. Backups go to /etc/init.d.orig/<name> (same keep/refresh rules);
# any *.orig an earlier install left in /etc/init.d is moved there.
#
# Test-only overrides: TV_ROOT (prefix for every unit-side path; service
# actions are logged to $TV_ROOT/service.log instead of run) and CVI_STILL
# (path of the cvi-still binary).
#
# Builds nothing: run `cargo build --release --target riscv64gc-unknown-linux-musl`
# and `make -C lichee/cvi-still` first. SSH and SCP can be overridden (e.g.
# SSH="sshpass -p root ssh" SCP="sshpass -p root scp" for a fresh board).
set -eu

refresh=0
restore=0
host=
for a in "$@"; do
    case "$a" in
        --refresh-orig) refresh=1 ;;
        --restore) restore=1 ;;
        -*) echo "unknown option $a" >&2; exit 2 ;;
        *) host="$a" ;;
    esac
done
[ -n "$host" ] || { echo "usage: $0 [--refresh-orig|--restore] root@host" >&2; exit 2; }
root="${TV_ROOT:-}"
dir="$(cd "$(dirname "$0")/.." && pwd)"
cache="${LICHEE_CACHE:-$HOME/.cache/tailvision-lichee}"
ts_dir="$cache/tailscale_${TAILSCALE_VERSION:-1.104.1}_riscv64"
SSH="${SSH:-ssh}"
SCP="${SCP:-scp}"
target_dir="${CARGO_TARGET_DIR:-target}"
case "$target_dir" in /*) ;; *) target_dir="$dir/$target_dir" ;; esac
bin="$target_dir/riscv64gc-unknown-linux-musl/release/tailvision"
still="${CVI_STILL:-$dir/lichee/cvi-still/cvi-still}"

# Unit-side helpers, shared by both remote scripts. $R is the test-only root.
helpers="R='$root'"'
svc() { # svc <action>
    if [ -n "$R" ]; then echo "$1" >> "$R/service.log"
    elif [ -x /etc/init.d/S96tailvision ]; then /etc/init.d/S96tailvision "$1" || true; fi
}
files="usr/bin/tailvision usr/bin/cvi-still usr/share/cvi-still/imx708.regs"
'

if [ "$restore" = 1 ]; then
    $SSH "$host" "$helpers"'
    set -e
    n=0
    for f in $files; do [ -e "$R/$f.orig" ] && n=$((n + 1)); done
    [ "$n" -gt 0 ] || { echo "no .orig backups to restore" >&2; exit 1; }
    svc stop
    for f in $files; do
        if [ -e "$R/$f.orig" ]; then cp -p "$R/$f.orig" "$R/$f.new" && mv "$R/$f.new" "$R/$f"; echo "restored /$f"
        else echo "no /$f.orig, left as is"; fi
    done
    svc start'
    exit 0
fi

for f in "$bin" "$still"; do
    [ -x "$f" ] || { echo "$f not built" >&2; exit 1; }
done

# /tmp is a small RAM disk; Tailscale alone is 68 MB.
$SSH "$host" "mkdir -p '$root/root/.tv-install'"
$SCP "$bin" "$still" "$dir/lichee/cvi-still/imx708.regs" \
    "$dir/deploy/lichee/S05tailvision-boot" "$dir/deploy/lichee/S24tailvision-aiclevel" "$dir/deploy/lichee/syslogd.default" "$dir/deploy/lichee/S26tailvision-wifilog" "$dir/deploy/lichee/patch-s25wifimod" "$dir/deploy/lichee/S95tailscaled" \
    "$dir/deploy/lichee/S96tailvision" "$host:/root/.tv-install/"
$SCP "$dir/deploy/lichee/ttyGS0_handler.sh" "$dir/deploy/lichee/ttyGS0_wait.sh" "$host:/root/.tv-install/"
if ! $SSH "$host" 'command -v tailscaled >/dev/null'; then
    [ -x "$ts_dir/tailscaled" ] || { echo "no $ts_dir; run deploy/build-image-lichee.sh once or fetch it" >&2; exit 1; }
    $SCP "$ts_dir/tailscale" "$ts_dir/tailscaled" "$host:/root/.tv-install/"
fi
$SSH "$host" "$helpers
refresh=$refresh"'
    set -e
    cd "$R/root/.tv-install"
    svc stop
    # Keep the previous files as .orig; never overwrite one unless asked.
    for f in $files; do
        if [ -e "$R/$f" ] && { [ "$refresh" = 1 ] || [ ! -e "$R/$f.orig" ]; }; then
            cp -p "$R/$f" "$R/$f.orig"
        fi
    done
    # Init-script backups live in /etc/init.d.orig, not /etc/init.d (rcS would run them).
    ibak="$R/etc/init.d.orig"
    mkdir -p "$ibak"
    for o in "$R"/etc/init.d/*.orig; do
        [ -e "$o" ] || continue
        n=${o##*/}; n=${n%.orig}
        if [ -e "$ibak/$n" ]; then mv "$o" "$ibak/$n.stray"; else mv "$o" "$ibak/$n"; fi
    done
    for f in S05tailvision-boot S24tailvision-aiclevel S26tailvision-wifilog S95tailscaled S96tailvision; do
        if [ -e "$R/etc/init.d/$f" ] && { [ "$refresh" = 1 ] || [ ! -e "$ibak/$f" ]; }; then
            cp -p "$R/etc/init.d/$f" "$ibak/$f"
        fi
    done
    # The vendor S25wifimod loads the driver with aicwf_dbg_level=1 (original kept in init.d.orig: rcS would run a .orig in init.d).
    if [ -f "$R/etc/init.d/S25wifimod" ]; then
        [ -e "$ibak/S25wifimod" ] || cp -p "$R/etc/init.d/S25wifimod" "$ibak/S25wifimod"
        sh patch-s25wifimod "$R/etc/init.d/S25wifimod" 1
    fi
    mkdir -p "$R/usr/bin" "$R/usr/sbin" "$R/usr/share/cvi-still" "$R/etc/init.d"
    install -m 755 tailvision cvi-still "$R/usr/bin/"
    install -m 644 imx708.regs "$R/usr/share/cvi-still/"
    install -m 755 S05tailvision-boot S24tailvision-aiclevel S26tailvision-wifilog S95tailscaled S96tailvision "$R/etc/init.d/"
    # Larger RAM syslog (takes effect at the next boot / syslogd restart).
    mkdir -p "$R/etc/default"
    install -m 644 syslogd.default "$R/etc/default/syslogd"
    if [ -f tailscaled ]; then
        install -m 755 tailscale "$R/usr/bin/"
        install -m 755 tailscaled "$R/usr/sbin/"
        if [ -n "$R" ]; then echo "start S95tailscaled" >> "$R/service.log"; else /etc/init.d/S95tailscaled start; fi
    fi
    # The USB console handler ends in login (the stock one is kept as .orig).
    if [ -e "$R/etc/ttyGS0_handler.sh" ] && [ ! -e "$R/etc/ttyGS0_handler.sh.orig" ]; then
        cp -p "$R/etc/ttyGS0_handler.sh" "$R/etc/ttyGS0_handler.sh.orig"
    fi
    install -m 755 ttyGS0_handler.sh "$R/etc/ttyGS0_handler.sh"
    install -m 755 ttyGS0_wait.sh "$R/etc/ttyGS0_wait.sh"
    cd / && rm -rf "$R/root/.tv-install"
    # The USB console login waits for ttyGS0 and /boot/usb-console (as in the
    # SD image); without the file the port is the tailvision setup console.
    # The wait is /etc/ttyGS0_wait.sh: sysvinit ignores a line whose command
    # is longer than 127 characters, which an earlier install wrote here. The
    # marker is tested again right before the getty starts (the two ampersands
    # are escaped: in a sed replacement a bare one stands for the old line).
    # (No apostrophe in this block: it is inside a single-quoted string.)
    # upgrade_inittab FILE: replaces the old acm line (no marker test) in place
    # with the new one; returns 1 and leaves FILE alone when it has no acm line
    # or already has the new one.
    upgrade_inittab() {
        grep -q "^acm::respawn:" "$1" || return 1
        ! grep "^acm::respawn:" "$1" | grep -q "test -e /boot/usb-console" || return 1
        sed -i "s#^acm::respawn:.*#acm::respawn:/bin/sh -c \"/etc/ttyGS0_wait.sh; test -e /boot/usb-console \&\& exec /sbin/getty -L ttyGS0 0 vt100 -l /etc/ttyGS0_handler.sh\"#" "$1"
    }
    if [ -z "$R" ] && upgrade_inittab /etc/inittab; then
        kill -HUP 1
    fi
    svc start
    if [ -z "$R" ]; then
        sleep 3
        logread 2>/dev/null | grep tailvision | tail -5 || tail -5 /var/log/messages
    fi'
