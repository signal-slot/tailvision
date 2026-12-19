#!/bin/sh
# Installs tailvision, cvi-still and their init scripts on a running LicheeRV
# Nano (Sipeed's image) and restarts tailvision. Tailscale is installed too
# when the board has none. Usage: deploy/install-lichee.sh root@licheervnano-xxxx
#
# Builds nothing: run `cargo build --release --target riscv64gc-unknown-linux-musl`
# and `make -C lichee/cvi-still` first. SSH and SCP can be overridden (e.g.
# SSH="sshpass -p root ssh" SCP="sshpass -p root scp" for a fresh board).
set -eu

host="${1:?usage: $0 root@host}"
dir="$(cd "$(dirname "$0")/.." && pwd)"
cache="${LICHEE_CACHE:-$HOME/.cache/tailvision-lichee}"
ts_dir="$cache/tailscale_${TAILSCALE_VERSION:-1.104.1}_riscv64"
SSH="${SSH:-ssh}"
SCP="${SCP:-scp}"
target_dir="${CARGO_TARGET_DIR:-target}"
case "$target_dir" in /*) ;; *) target_dir="$dir/$target_dir" ;; esac
bin="$target_dir/riscv64gc-unknown-linux-musl/release/tailvision"
still="$dir/lichee/cvi-still/cvi-still"

for f in "$bin" "$still"; do
    [ -x "$f" ] || { echo "$f not built" >&2; exit 1; }
done

# /tmp is a small RAM disk; Tailscale alone is 68 MB.
$SSH "$host" 'mkdir -p /root/.tv-install'
$SCP "$bin" "$still" "$dir/lichee/cvi-still/imx708.regs" \
    "$dir/deploy/lichee/S05tailvision-boot" "$dir/deploy/lichee/S24tailvision-aiclevel" "$dir/deploy/lichee/syslogd.default" "$dir/deploy/lichee/S26tailvision-wifilog" "$dir/deploy/lichee/S95tailscaled" \
    "$dir/deploy/lichee/S96tailvision" "$host:/root/.tv-install/"
if ! $SSH "$host" 'command -v tailscaled >/dev/null'; then
    [ -x "$ts_dir/tailscaled" ] || { echo "no $ts_dir; run deploy/build-image-lichee.sh once or fetch it" >&2; exit 1; }
    $SCP "$ts_dir/tailscale" "$ts_dir/tailscaled" "$host:/root/.tv-install/"
fi
$SSH "$host" 'set -e
    cd /root/.tv-install
    [ -x /etc/init.d/S96tailvision ] && /etc/init.d/S96tailvision stop || true
    install -m 755 tailvision cvi-still /usr/bin/
    mkdir -p /usr/share/cvi-still
    install -m 644 imx708.regs /usr/share/cvi-still/
    install -m 755 S05tailvision-boot S24tailvision-aiclevel S26tailvision-wifilog S95tailscaled S96tailvision /etc/init.d/
    # Larger RAM syslog (takes effect at the next boot / syslogd restart).
    mkdir -p /etc/default
    install -m 644 syslogd.default /etc/default/syslogd
    if [ -f tailscaled ]; then
        install -m 755 tailscale /usr/bin/
        install -m 755 tailscaled /usr/sbin/
        /etc/init.d/S95tailscaled start
    fi
    cd / && rm -rf /root/.tv-install
    # The USB console login waits for ttyGS0 (as in the SD image).
    if grep -q "^acm::respawn:/sbin/getty" /etc/inittab; then
        sed -i "s#^acm::respawn:.*#acm::respawn:/bin/sh -c \"while [ ! -e /dev/ttyGS0 ]; do sleep 5; done; exec /sbin/getty -L ttyGS0 0 vt100 -l /etc/ttyGS0_handler.sh\"#" /etc/inittab
        kill -HUP 1
    fi
    /etc/init.d/S96tailvision start
    sleep 3
    logread 2>/dev/null | grep tailvision | tail -5 || tail -5 /var/log/messages'
