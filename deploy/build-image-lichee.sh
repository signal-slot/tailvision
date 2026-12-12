#!/bin/bash
# Builds a ready-to-flash SD card image for a LicheeRV Nano W with a
# Raspberry Pi Camera Module 3: Sipeed's official image + tailvision,
# cvi-still and Tailscale. Edits the image file directly (debugfs), so it
# needs no root.
#
#   deploy/build-image-lichee.sh     # -> build/<HOSTNAME>-lichee.img
#
# Settings come from deploy/image.env like deploy/build-image.sh (HOSTNAME,
# WIFI_*, TAILSCALE_AUTHKEY, HOTSPOT_PASSWORD, USB_ETHERNET, USB_CONSOLE, SSH_PUBKEY_FILE,
# PASSWORD; USERNAME and TIMEZONE do not apply: the image has root only).
# Set LICHEE_USB_NETWORK=1 to keep Sipeed's USB networking (RNDIS/NCM to a
# PC) instead of tailvision's touch screen and keyboard, for bench work.
#
# Needs: git, curl, xz, debugfs, e2fsck, sfdisk, openssl, cargo with the
# riscv64gc-unknown-linux-musl target. Downloads go to ~/.cache/tailvision-lichee.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
build="$root/build"
env_file="${IMAGE_ENV:-$root/deploy/image.env}"
cache="${LICHEE_CACHE:-$HOME/.cache/tailvision-lichee}"
image_name="${LICHEE_IMAGE:-2026-11-09-10-23-a4d862}"
TAILSCALE_VERSION="${TAILSCALE_VERSION:-1.104.1}"

# ---------------------------------------------------------------- settings
[[ "$(declare -p HOSTNAME 2>/dev/null)" == "declare -x"* ]] || unset HOSTNAME
if [ -f "$env_file" ]; then
    # shellcheck disable=SC1090
    . "$env_file"
fi
HOSTNAME="${HOSTNAME:-tailvision}"
WIFI_COUNTRY="${WIFI_COUNTRY:-JP}"
WIFI_SSID="${WIFI_SSID:-}"
WIFI_PSK="${WIFI_PSK:-}"
TAILSCALE_AUTHKEY="${TAILSCALE_AUTHKEY:-}"
HOTSPOT_PASSWORD="${HOTSPOT_PASSWORD:-}"
SSH_PUBKEY_FILE="${SSH_PUBKEY_FILE:-}"
SSH_PUBKEY_FILE="${SSH_PUBKEY_FILE/#\$HOME/$HOME}"
PASSWORD="${PASSWORD:-}"
LICHEE_USB_NETWORK="${LICHEE_USB_NETWORK:-}"

case "$HOSTNAME" in
    *[!A-Za-z0-9-]* | -* | *-) echo "HOSTNAME must be letters, digits and hyphens" >&2; exit 1 ;;
esac
if [ -n "$WIFI_PSK" ] && { [ ${#WIFI_PSK} -lt 8 ] || [ ${#WIFI_PSK} -gt 63 ]; }; then
    echo "WIFI_PSK must have 8 to 63 characters" >&2
    exit 1
fi
ssh_pubkey=""
if [ -n "$SSH_PUBKEY_FILE" ] && [ -f "$SSH_PUBKEY_FILE" ]; then
    ssh_pubkey="$(cat "$SSH_PUBKEY_FILE")"
fi

mkdir -p "$build"
out="$build/$HOSTNAME-lichee.img"

# ---------------------------------------------------------------- inputs
"$root/lichee/fetch-sdk.sh"
base_img="$cache/image/$image_name.img"

ts_dir="$cache/tailscale_${TAILSCALE_VERSION}_riscv64"
if [ ! -x "$ts_dir/tailscaled" ]; then
    echo ">> downloading tailscale $TAILSCALE_VERSION (riscv64)"
    curl -L --progress-bar -o "$ts_dir.tgz" \
        "https://pkgs.tailscale.com/stable/tailscale_${TAILSCALE_VERSION}_riscv64.tgz"
    tar xzf "$ts_dir.tgz" -C "$cache"
fi

target_dir="${CARGO_TARGET_DIR:-target}"
case "$target_dir" in /*) ;; *) target_dir="$root/$target_dir" ;; esac
bin="$target_dir/riscv64gc-unknown-linux-musl/release/tailvision"
if [ ! -x "$bin" ] || [ -n "$(find "$root/src" "$root/Cargo.toml" -newer "$bin" -print -quit)" ]; then
    echo ">> building tailvision for riscv64"
    (cd "$root" && cargo build --release --target riscv64gc-unknown-linux-musl)
fi
echo ">> building cvi-still"
make -s -C "$root/lichee/cvi-still"

# ---------------------------------------------------------------- staging
stage="$(mktemp -d)"
finished=0
cleanup() {
    rm -rf "$stage"
    if [ "$finished" = 0 ]; then
        echo "!! build failed, removing the half-built $out" >&2
        rm -f "$out"
    fi
}
trap cleanup EXIT

# Files for the boot partition, copied there on first boot by
# S05tailvision-boot (the FAT partition is left untouched here).
mkdir -p "$stage/boot"
printf '%s\n' "$HOSTNAME" > "$stage/boot/hostname"
printf '%s\n' "$WIFI_COUNTRY" > "$stage/boot/wifi-country"
[ -n "$HOTSPOT_PASSWORD" ] && printf '%s\n' "$HOTSPOT_PASSWORD" > "$stage/boot/hotspot-password"
[ -n "$TAILSCALE_AUTHKEY" ] && printf '%s\n' "$TAILSCALE_AUTHKEY" > "$stage/boot/tailscale-authkey"
[ -n "${USB_ETHERNET:-}" ] && : > "$stage/boot/usb-ethernet"
[ -n "${USB_CONSOLE:-}" ] && : > "$stage/boot/usb-console"
{
    # The image's own copy of the Wi-Fi settings would replace ours at boot.
    echo wpa_supplicant.conf
    # Sipeed's USB gadget (RNDIS/NCM) would hold the port tailvision's touch
    # screen and keyboard need.
    if [ -z "$LICHEE_USB_NETWORK" ]; then
        echo usb.dev
        echo usb.rndis
        echo usb.ncm
    fi
    [ -z "${USB_ETHERNET:-}" ] && echo usb-ethernet
    [ -z "${USB_CONSOLE:-}" ] && echo usb-console
} > "$stage/boot.remove"

# wpa_supplicant's config: S30wifi starts it at boot (the image's boot
# partition has wifi.sta), tailvision adds networks joined from its setup page.
{
    echo "ctrl_interface=/var/run/wpa_supplicant"
    echo "country=$WIFI_COUNTRY"
    if [ -n "$WIFI_SSID" ]; then
        echo
        echo "network={"
        printf '\tssid="%s"\n\tscan_ssid=1\n' "$WIFI_SSID"
        if [ -n "$WIFI_PSK" ]; then
            printf '\tpsk="%s"\n' "$WIFI_PSK"
        else
            printf '\tkey_mgmt=NONE\n'
        fi
        echo "}"
    fi
} > "$stage/wpa_supplicant.conf"

# root: Sipeed's image ships the password "root" with SSH open on every
# network. Here root has the given password, or none (locked).
rootfs_offset() {
    local start
    start=$(sfdisk -d "$1" | awk -F'[=,]' '/img2 :/ { gsub(/ /, "", $2); print $2 }')
    echo $((start * 512))
}
cp --reflink=auto "$base_img" "$out"
fs="$out?offset=$(rootfs_offset "$out")"
debugfs -R "cat /etc/shadow" "$fs" 2>/dev/null > "$stage/shadow"
if [ -n "$PASSWORD" ]; then
    hash="$(openssl passwd -5 "$PASSWORD")"
else
    hash='*'
    [ -n "${USB_CONSOLE:-}" ] && echo "warning: USB_CONSOLE without PASSWORD: root cannot log in on the console" >&2
fi
awk -F: -v OFS=: -v h="$hash" '$1 == "root" { $2 = h } { print }' "$stage/shadow" > "$stage/shadow.new"

debugfs -R "cat /etc/ssh/sshd_config" "$fs" 2>/dev/null |
    sed -e 's/^#\?PermitRootLogin.*/PermitRootLogin prohibit-password/' \
        -e 's/^#\?PasswordAuthentication.*/PasswordAuthentication no/' > "$stage/sshd_config"
grep -q '^PasswordAuthentication' "$stage/sshd_config" || echo 'PasswordAuthentication no' >> "$stage/sshd_config"
[ -n "$ssh_pubkey" ] && printf '%s\n' "$ssh_pubkey" > "$stage/authorized_keys"

# The login on the USB console (ttyGS0, tailvision's --usb-console) waits for
# the port instead of failing every 10 s until init gives up on it for five
# minutes at a time.
acm_line='acm::respawn:/bin/sh -c "while [ ! -e /dev/ttyGS0 ]; do sleep 5; done; exec /sbin/getty -L ttyGS0 0 vt100 -l /etc/ttyGS0_handler.sh"'
debugfs -R "cat /etc/inittab" "$fs" 2>/dev/null |
    awk -v l="$acm_line" '/^acm::respawn:/ { print l; next } { print }' > "$stage/inittab"
grep -q '^acm::respawn:/bin/sh' "$stage/inittab" || { echo "inittab: no acm line to change" >&2; exit 1; }

# ---------------------------------------------------------------- root filesystem
echo ">> writing $out"
cmds="$stage/debugfs.cmds"
put() { # put SRC DEST MODE: replace DEST with SRC, owned by root
    printf 'rm %s\nwrite %s %s\nsif %s uid 0\nsif %s gid 0\nsif %s mode 0100%s\n' \
        "$2" "$1" "$2" "$2" "$2" "$2" "$3" >> "$cmds"
}
dir() { # dir PATH MODE
    printf 'mkdir %s\nsif %s uid 0\nsif %s gid 0\nsif %s mode 040%s\n' "$1" "$1" "$1" "$1" "$2" >> "$cmds"
}
: > "$cmds"
put "$bin" /usr/bin/tailvision 755
put "$root/lichee/cvi-still/cvi-still" /usr/bin/cvi-still 755
dir /usr/share/cvi-still 755
put "$root/lichee/cvi-still/imx708.regs" /usr/share/cvi-still/imx708.regs 644
put "$ts_dir/tailscale" /usr/bin/tailscale 755
put "$ts_dir/tailscaled" /usr/sbin/tailscaled 755
for s in S05tailvision-boot S95tailscaled S96tailvision; do
    put "$root/deploy/lichee/$s" "/etc/init.d/$s" 755
done
dir /etc/tailvision 755
dir /etc/tailvision/boot 755
for f in "$stage"/boot/*; do
    put "$f" "/etc/tailvision/boot/$(basename "$f")" 600
done
put "$stage/boot.remove" /etc/tailvision/boot.remove 644
put "$stage/wpa_supplicant.conf" /etc/wpa_supplicant.conf 600
put "$stage/shadow.new" /etc/shadow 600
put "$stage/sshd_config" /etc/ssh/sshd_config 644
put "$stage/inittab" /etc/inittab 644
if [ -n "$ssh_pubkey" ]; then
    dir /root/.ssh 700
    put "$stage/authorized_keys" /root/.ssh/authorized_keys 600
else
    # No key: no SSH on the LAN at all. Tailscale SSH remains, gated by the
    # tailnet's ACL.
    echo "rm /etc/init.d/S50sshd" >> "$cmds"
fi
# Sipeed's FTP server lets root in with the password.
echo "rm /etc/init.d/S70vsftpd" >> "$cmds"

debugfs -w -f "$cmds" "$fs" > "$stage/debugfs.log" 2>&1
if grep -E "^(write|mkdir|sif|rm):|: (No such|Could not|File exists)" "$stage/debugfs.log" |
    grep -v "rm: File not found by ext2_lookup" | grep -q .; then
    grep -E "^(write|mkdir|sif|rm):|: (No such|Could not|File exists)" "$stage/debugfs.log" >&2
    exit 1
fi
# Read back what matters.
for f in /usr/bin/tailvision /usr/bin/cvi-still /usr/sbin/tailscaled /etc/init.d/S96tailvision; do
    debugfs -R "stat $f" "$fs" 2>/dev/null | grep -q "User:     0   Group:     0" ||
        { echo "!! $f missing or not owned by root in the image" >&2; exit 1; }
done
e2fsck -fn "$fs" > "$stage/fsck.log" 2>&1 ||
    { cat "$stage/fsck.log" >&2; echo "!! the root filesystem does not check clean" >&2; exit 1; }

finished=1
echo
echo "image ready: $out"
echo "flash it with:  sudo dd if=$out of=/dev/sdX bs=4M status=progress conv=fsync"
# A unit called "tailvision" names itself tailvision-xxxx (last digits of its
# Wi-Fi MAC) on first boot; any other name is kept as it is.
name="$HOSTNAME"
[ "$HOSTNAME" = tailvision ] && name="tailvision-xxxx"
if [ -z "$WIFI_SSID" ]; then
    echo "no Wi-Fi configured: about two minutes after power-on, join the Wi-Fi \"$name-setup\" (password: ${HOTSPOT_PASSWORD:-tailvision-setup}) and open http://10.42.0.1/"
elif [ -z "$TAILSCALE_AUTHKEY" ]; then
    echo "no Tailscale auth key: open http://$name.local/ after first boot to log in"
fi
