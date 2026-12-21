#!/bin/bash
# Fast update of a tailvision card that sits in a microsd-ota bridge: instead
# of re-flashing the whole image (every image rebuild shuffles the ext4
# layout, so a delta flash still moves hundreds of MB over the 3 Mbaud
# link), expose the card over NBD and copy only the binary and unit files.
#
#   deploy/update-via-bridge.sh [-p /dev/ttyUSB1]
#
# The Pi must be powered OFF (the bridge cannot tell, so this takes the PC
# lock by force). Needs sudo for the loop/NBD mount.
set -euo pipefail

port=/dev/ttyUSB1
while [ $# -gt 0 ]; do
    case "$1" in
        -p) [ $# -ge 2 ] || { echo "usage: $0 [-p PORT]" >&2; exit 1; }
            port=$2; shift 2 ;;
        *) echo "usage: $0 [-p PORT]" >&2; exit 1 ;;
    esac
done

root="$(cd "$(dirname "$0")/.." && pwd)"
# Cargo puts the build under $CARGO_TARGET_DIR when set (relative to the
# directory cargo runs in, the repository root here).
target_dir="${CARGO_TARGET_DIR:-target}"
case "$target_dir" in /*) ;; *) target_dir="$root/$target_dir" ;; esac
bin="$target_dir/arm-unknown-linux-musleabihf/release/tailvision"
sdusb="$(command -v sdusb || ls "$root"/../microsd-ota/gateware/tools/sdusb/target/release/sdusb 2>/dev/null || true)"
[ -x "$bin" ] || { echo "build first: cargo build --release --target arm-unknown-linux-musleabihf" >&2; exit 1; }
[ -x "$sdusb" ] || { echo "sdusb not found (build microsd-ota/gateware/tools/sdusb)" >&2; exit 1; }

mnt="$(mktemp -d)"
bootmnt="$(mktemp -d)"
nbd_pid=
cleanup() {
    set +e
    sudo umount "$bootmnt" 2>/dev/null
    sudo umount "$mnt" 2>/dev/null
    # Stop the sdusb that serves the NBD device by its pid ($! is the sudo
    # wrapper, which relays the signal); a pkill -f pattern would also match
    # the sudo that runs pkill itself.
    [ -n "$nbd_pid" ] && sudo kill "$nbd_pid" 2>/dev/null
    sudo nbd-client -d /dev/nbd0 >/dev/null 2>&1
    sleep 1
    "$sdusb" -p "$port" unlock >/dev/null 2>&1
    rmdir "$mnt" "$bootmnt" 2>/dev/null
}
trap cleanup EXIT

sudo modprobe nbd max_part=8
sudo "$sdusb" -p "$port" --force nbd /dev/nbd0 &
nbd_pid=$!
sleep 4
sudo partprobe /dev/nbd0
sudo mount /dev/nbd0p1 "$bootmnt"
sudo mount /dev/nbd0p2 "$mnt"
echo ">> installing $(basename "$bin") and units"
# The same files, paths and modes as deploy/install.sh; the directories are
# created because an older image may lack them.
sudo install -m 755 "$bin" "$mnt/usr/local/bin/tailvision"
sudo install -m 644 "$root/deploy/tailvision.service" "$mnt/etc/systemd/system/tailvision.service"
sudo install -m 644 "$root/deploy/tailscale-firstboot.service" "$mnt/etc/systemd/system/tailscale-firstboot.service"
sudo install -d "$mnt/etc/NetworkManager/dnsmasq-shared.d"
sudo install -m 644 "$root/deploy/dnsmasq-hotspot.conf" "$mnt/etc/NetworkManager/dnsmasq-shared.d/tailvision.conf"
sudo install -d "$mnt/etc/systemd/journald.conf.d"
sudo install -m 644 "$root/deploy/journald-persistent.conf" "$mnt/etc/systemd/journald.conf.d/tailvision.conf"
sudo install -d "$mnt/etc/modules-load.d" "$mnt/etc/modprobe.d"
sudo install -m 644 "$root/deploy/modules-gadget.conf" "$mnt/etc/modules-load.d/tailvision-gadget.conf"
sudo install -m 644 "$root/deploy/modprobe-gadget.conf" "$mnt/etc/modprobe.d/tailvision-gadget.conf"
if ! grep -Eq '^[[:space:]]*dtoverlay=dwc2.*dr_mode=peripheral' "$bootmnt/config.txt"; then
    printf '\n# tailvision: USB gadget mode (touch screen and keyboard for the device under test)\n[all]\ndtoverlay=dwc2,dr_mode=peripheral\n' | sudo tee -a "$bootmnt/config.txt" >/dev/null
fi
sync
sudo umount "$bootmnt"
sudo umount "$mnt"
echo "done: power the Pi on"
