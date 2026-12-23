#!/bin/sh
# Copies the cross-compiled binary and the systemd unit to a Raspberry Pi and
# starts the service. Usage: deploy/install.sh pi@zero1
set -eu

host="${1:?usage: $0 user@host}"
dir="$(cd "$(dirname "$0")/.." && pwd)"
# Cargo puts the build under $CARGO_TARGET_DIR when set (relative to the
# directory cargo runs in, the repository root here).
target_dir="${CARGO_TARGET_DIR:-target}"
case "$target_dir" in /*) ;; *) target_dir="$dir/$target_dir" ;; esac
bin="$target_dir/arm-unknown-linux-musleabihf/release/tailvision"

if [ ! -x "$bin" ]; then
    echo "binary not found; run: cargo build --release --target arm-unknown-linux-musleabihf" >&2
    exit 1
fi

scp "$bin" "$dir/deploy/tailvision.service" "$dir/deploy/dnsmasq-hotspot.conf" "$dir/deploy/journald-persistent.conf" "$dir/deploy/modules-gadget.conf" "$dir/deploy/modprobe-gadget.conf" "$host:/tmp/"
ssh "$host" 'set -e
    trap "rm -f /tmp/tailvision /tmp/tailvision.service /tmp/dnsmasq-hotspot.conf /tmp/journald-persistent.conf /tmp/modules-gadget.conf /tmp/modprobe-gadget.conf" EXIT
    sudo install -m 755 /tmp/tailvision /usr/local/bin/tailvision
    sudo install -m 644 /tmp/tailvision.service /etc/systemd/system/tailvision.service
    sudo install -d /etc/NetworkManager/dnsmasq-shared.d
    sudo install -m 644 /tmp/dnsmasq-hotspot.conf /etc/NetworkManager/dnsmasq-shared.d/tailvision.conf
    sudo install -d /etc/systemd/journald.conf.d
    sudo install -m 644 /tmp/journald-persistent.conf /etc/systemd/journald.conf.d/tailvision.conf
    sudo install -m 644 /tmp/modules-gadget.conf /etc/modules-load.d/tailvision-gadget.conf
    sudo install -m 644 /tmp/modprobe-gadget.conf /etc/modprobe.d/tailvision-gadget.conf
    grep -Eq "^[[:space:]]*dtoverlay=dwc2.*dr_mode=peripheral" /boot/firmware/config.txt || printf "\n[all]\ndtoverlay=dwc2,dr_mode=peripheral\n" | sudo tee -a /boot/firmware/config.txt >/dev/null
    # dwc2 must stay unbound until tailvision loads it: the initramfs loads it
    # before modprobe.d applies, so also blacklist it on the kernel command
    # line (same edit as build-image.sh). Bookworm and later keep cmdline.txt
    # in /boot/firmware, older releases in /boot. Single line, edited once.
    for cl in /boot/firmware/cmdline.txt /boot/cmdline.txt; do [ -f "$cl" ] && break; done
    if [ -f "$cl" ] && ! grep -Eq "(^|[[:space:]])modprobe\.blacklist=([^[:space:]]*,)?dwc2(,|[[:space:]]|\$)" "$cl"; then
        if grep -Eq "(^|[[:space:]])modprobe\.blacklist=" "$cl"; then
            sudo sed -i -E -e "s/(^|[[:space:]])modprobe\.blacklist=([[:space:]]|\$)/\1modprobe.blacklist=dwc2\2/" -e t -e "s/(^|[[:space:]])(modprobe\.blacklist=[^[:space:]]+)/\1\2,dwc2/" "$cl"
        else
            sudo sed -i -e "s/[[:space:]]*\$/ modprobe.blacklist=dwc2/" "$cl"
        fi
    fi
    sudo systemctl daemon-reload
    sudo systemctl enable tailvision
    sudo systemctl restart tailvision
    sleep 1
    systemctl --no-pager --lines=5 status tailvision'
