#!/bin/bash
# Builds a ready-to-flash SD card image for a LicheeRV Nano W with a
# Raspberry Pi Camera Module 3: Sipeed's official image + tailvision,
# cvi-still and Tailscale. Edits the image file directly (debugfs), so it
# needs no root.
#
#   deploy/build-image-lichee.sh     # -> build/<HOSTNAME>-lichee.img
#
# Settings come from deploy/image.env like deploy/build-image.sh (TV_HOSTNAME,
# WIFI_*, TAILSCALE_AUTHKEY, HOTSPOT_PASSWORD, USB_ETHERNET, USB_CONSOLE, SSH_PUBKEY_FILE,
# PASSWORD; USERNAME and TIMEZONE do not apply: the image has root only).
# The file is $IMAGE_ENV when set. The hostname is TV_HOSTNAME on the command
# line, else TV_HOSTNAME in the file, else HOSTNAME in the file (older alias),
# else tailvision; the calling shell's own HOSTNAME is never used. It is 1 to
# 63 letters, digits and hyphens.
# The switches USB_ETHERNET, USB_CONSOLE and LICHEE_USB_NETWORK are on for any
# value except empty, 0, false, no and off: USB_CONSOLE=1 is on, USB_CONSOLE=0
# is off.
# Set LICHEE_USB_NETWORK=1 to keep Sipeed's USB networking (RNDIS/NCM to a
# PC) instead of tailvision's touch screen and keyboard, for bench work.
# WIFI_SSID may hold any 1 to 32 bytes (one with " or \ is written as hex),
# WIFI_PSK and HOTSPOT_PASSWORD 8 to 63 printable ASCII characters; WIFI_PSK
# cannot hold " or \. No value may hold a newline or other control character.
# A SSH_PUBKEY_FILE that is set must exist and hold a key.
#
# Environment: LICHEE_BUILD_DIR   where the image goes (default: build/ in the
#                                 repository)
#              LICHEE_CACHE       downloads (default ~/.cache/tailvision-lichee)
#              LICHEE_IMAGE, TAILSCALE_VERSION, CARGO_TARGET_DIR
# The image is built under a temporary name and moved to its place when it is
# done, so a failed run leaves an earlier image alone.
#
# Needs: git, curl, xz, debugfs, e2fsck, sfdisk, openssl, cargo with the
# riscv64gc-unknown-linux-musl target. Downloads go to ~/.cache/tailvision-lichee.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
build="${LICHEE_BUILD_DIR:-$root/build}"
env_file="${IMAGE_ENV:-$root/deploy/image.env}"
cache="${LICHEE_CACHE:-$HOME/.cache/tailvision-lichee}"
image_name="${LICHEE_IMAGE:-2026-11-09-10-23-a4d862}"
TAILSCALE_VERSION="${TAILSCALE_VERSION:-1.104.1}"

die() { echo "$*" >&2; exit 1; }
on() { # on VALUE: a switch is off when empty, 0, false, no or off
    case "${1:-}" in "" | 0 | false | no | off | FALSE | NO | OFF | False | No | Off) return 1 ;; *) return 0 ;; esac
}
# no_control NAME VALUE: a newline or other control character would end the
# line it is written into
no_control() {
    case "$2" in *[[:cntrl:]]*) die "$1 must not contain a newline or other control character" ;; esac
}
# no_quote NAME VALUE: the debugfs command file quotes paths with "
no_quote() {
    case "$2" in *'"'*) die "$1 must not contain a double quote: $2" ;; esac
    no_control "$1" "$2"
}

# ---------------------------------------------------------------- settings
# The hostname comes from TV_HOSTNAME on the command line, else from the env
# file (TV_HOSTNAME, or HOSTNAME as the older alias), else "tailvision", like
# deploy/build-image.sh. The calling shell's own HOSTNAME is never used.
cli_hostname="${TV_HOSTNAME:-}"
unset HOSTNAME TV_HOSTNAME
if [ -f "$env_file" ]; then
    # shellcheck disable=SC1090
    . "$env_file"
fi
HOSTNAME="${cli_hostname:-${TV_HOSTNAME:-${HOSTNAME:-tailvision}}}"
TV_HOSTNAME="$HOSTNAME"
USB_ETHERNET="${USB_ETHERNET:-}"
USB_CONSOLE="${USB_CONSOLE:-}"
WIFI_COUNTRY="${WIFI_COUNTRY:-JP}"
WIFI_SSID="${WIFI_SSID:-}"
WIFI_PSK="${WIFI_PSK:-}"
TAILSCALE_AUTHKEY="${TAILSCALE_AUTHKEY:-}"
HOTSPOT_PASSWORD="${HOTSPOT_PASSWORD:-}"
SSH_PUBKEY_FILE="${SSH_PUBKEY_FILE:-}"
SSH_PUBKEY_FILE="${SSH_PUBKEY_FILE/#\$HOME/$HOME}"
SSH_PUBKEY_FILE="${SSH_PUBKEY_FILE/#\~/$HOME}"
PASSWORD="${PASSWORD:-}"
LICHEE_USB_NETWORK="${LICHEE_USB_NETWORK:-}"

# Lengths are in bytes, not characters.
export LC_ALL=C
case "$HOSTNAME" in
    *[!A-Za-z0-9-]* | -* | *-) die "HOSTNAME must be letters, digits and hyphens" ;;
esac
[ ${#HOSTNAME} -le 63 ] || die "HOSTNAME must have at most 63 characters"
for v in WIFI_COUNTRY WIFI_SSID WIFI_PSK TAILSCALE_AUTHKEY HOTSPOT_PASSWORD PASSWORD; do
    no_control "$v" "${!v}"
done
case "$WIFI_COUNTRY" in
    [A-Za-z][A-Za-z]) ;;
    *) die "WIFI_COUNTRY must be a two-letter country code" ;;
esac
if [ -n "$WIFI_SSID" ] && [ ${#WIFI_SSID} -gt 32 ]; then
    die "WIFI_SSID must have at most 32 bytes"
fi
if [ -n "$WIFI_PSK" ]; then
    { [ ${#WIFI_PSK} -ge 8 ] && [ ${#WIFI_PSK} -le 63 ]; } || die "WIFI_PSK must have 8 to 63 characters"
    case "$WIFI_PSK" in *'"'* | *\\*) die "WIFI_PSK must not contain a double quote or a backslash" ;; esac
fi
if [ -n "$HOTSPOT_PASSWORD" ]; then
    { [ ${#HOTSPOT_PASSWORD} -ge 8 ] && [ ${#HOTSPOT_PASSWORD} -le 63 ]; } ||
        die "HOTSPOT_PASSWORD must have 8 to 63 characters (WPA2)"
fi
ssh_pubkey=""
if [ -n "$SSH_PUBKEY_FILE" ]; then
    [ -f "$SSH_PUBKEY_FILE" ] || die "SSH_PUBKEY_FILE $SSH_PUBKEY_FILE does not exist"
    ssh_pubkey="$(cat "$SSH_PUBKEY_FILE")"
    [ -n "$ssh_pubkey" ] || die "SSH_PUBKEY_FILE $SSH_PUBKEY_FILE is empty"
    no_control SSH_PUBKEY_FILE "${ssh_pubkey//$'\n'/}"
fi
for v in root build cache; do
    no_quote "$v path" "${!v}"
done

mkdir -p "$build"
out="$build/$HOSTNAME-lichee.img"
part="$out.part"

# ---------------------------------------------------------------- inputs
LICHEE_CACHE="$cache" LICHEE_IMAGE="$image_name" "$root/lichee/fetch-sdk.sh"
base_img="$cache/image/$image_name.img"
[ -f "$base_img" ] || die "no Sipeed image at $base_img"

ts_dir="$cache/tailscale_${TAILSCALE_VERSION}_riscv64"
if [ ! -x "$ts_dir/tailscaled" ] || [ ! -x "$ts_dir/tailscale" ]; then
    echo ">> downloading tailscale $TAILSCALE_VERSION (riscv64)"
    mkdir -p "$cache"
    rm -f "$ts_dir.tgz.part"
    curl -fL --progress-bar -o "$ts_dir.tgz.part" \
        "https://pkgs.tailscale.com/stable/tailscale_${TAILSCALE_VERSION}_riscv64.tgz" ||
        { rm -f "$ts_dir.tgz.part"; die "downloading tailscale $TAILSCALE_VERSION failed"; }
    ts_tmp="$(mktemp -d "$cache/.tailscale.XXXXXX")"
    if ! tar xzf "$ts_dir.tgz.part" -C "$ts_tmp" ||
        [ ! -f "$ts_tmp/tailscale_${TAILSCALE_VERSION}_riscv64/tailscale" ] ||
        [ ! -f "$ts_tmp/tailscale_${TAILSCALE_VERSION}_riscv64/tailscaled" ]; then
        rm -rf "$ts_tmp" "$ts_dir.tgz.part"
        die "the tailscale $TAILSCALE_VERSION download is not a tarball with tailscale and tailscaled"
    fi
    rm -rf "$ts_dir"
    mv "$ts_tmp/tailscale_${TAILSCALE_VERSION}_riscv64" "$ts_dir"
    rm -rf "$ts_tmp"
    mv "$ts_dir.tgz.part" "$ts_dir.tgz"
    chmod +x "$ts_dir/tailscale" "$ts_dir/tailscaled"
fi

target_dir="${CARGO_TARGET_DIR:-target}"
case "$target_dir" in /*) ;; *) target_dir="$root/$target_dir" ;; esac
bin="$target_dir/riscv64gc-unknown-linux-musl/release/tailvision"
if [ ! -x "$bin" ] || [ -n "$(find "$root/src" "$root/Cargo.toml" "$root/Cargo.lock" -newer "$bin" -print -quit)" ]; then
    echo ">> building tailvision for riscv64"
    (cd "$root" && cargo build --release --target riscv64gc-unknown-linux-musl)
fi
echo ">> building cvi-still"
make -s -C "$root/lichee/cvi-still"

# ---------------------------------------------------------------- staging
stage="$(mktemp -d)"
no_quote "staging path" "$stage"
finished=0
cleanup() {
    rm -rf "$stage"
    if [ "$finished" = 0 ]; then
        echo "!! build failed, removing the half-built $part" >&2
        rm -f "$part"
    fi
}
trap cleanup EXIT

# Files for the boot partition, copied there on first boot by
# S05tailvision-boot (the FAT partition is left untouched here).
mkdir -p "$stage/boot"
printf '%s\n' "$HOSTNAME" > "$stage/boot/hostname"
printf '%s\n' "$WIFI_COUNTRY" > "$stage/boot/wifi-country"
if [ -n "$HOTSPOT_PASSWORD" ]; then printf '%s\n' "$HOTSPOT_PASSWORD" > "$stage/boot/hotspot-password"; fi
if [ -n "$TAILSCALE_AUTHKEY" ]; then printf '%s\n' "$TAILSCALE_AUTHKEY" > "$stage/boot/tailscale-authkey"; fi
if on "$USB_ETHERNET"; then : > "$stage/boot/usb-ethernet"; fi
if on "$USB_CONSOLE"; then : > "$stage/boot/usb-console"; fi
{
    # The image's own copy of the Wi-Fi settings would replace ours at boot.
    echo wpa_supplicant.conf
    # Sipeed's USB gadget (RNDIS/NCM) would hold the port tailvision's touch
    # screen and keyboard need.
    if ! on "$LICHEE_USB_NETWORK"; then
        echo usb.dev
        echo usb.rndis
        echo usb.ncm
    fi
    if ! on "$USB_ETHERNET"; then echo usb-ethernet; fi
    if ! on "$USB_CONSOLE"; then echo usb-console; fi
} > "$stage/boot.remove"

# wpa_supplicant's config: S30wifi starts it at boot (the image's boot
# partition has wifi.sta), tailvision adds networks joined from its setup page.
{
    echo "ctrl_interface=/var/run/wpa_supplicant"
    echo "country=$WIFI_COUNTRY"
    if [ -n "$WIFI_SSID" ]; then
        echo
        echo "network={"
        case "$WIFI_SSID" in
            # wpa_supplicant has no escape for these inside quotes: use hex.
            *'"'* | *\\*) printf '\tssid=%s\n\tscan_ssid=1\n' "$(printf '%s' "$WIFI_SSID" | od -An -v -tx1 | tr -d ' \n')" ;;
            *) printf '\tssid="%s"\n\tscan_ssid=1\n' "$WIFI_SSID" ;;
        esac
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
    start=$(sfdisk -d "$1" | awk -F'[=,]' '/2 : *start=/ { gsub(/ /, "", $2); print $2 }')
    case "$start" in "" | *[!0-9]* | 0) die "no root partition (img2) in $1" ;; esac
    echo $((start * 512))
}
read_file() { # read_file PATH: a file of the image, which must not be empty
    debugfs -R "cat $1" "$fs" 2>/dev/null > "$stage/read.tmp"
    [ -s "$stage/read.tmp" ] || die "$1 is missing or empty in the base image"
    cat "$stage/read.tmp"
}
rm -f "$part"
cp --reflink=auto "$base_img" "$part"
offset="$(rootfs_offset "$part")"
fs="$part?offset=$offset"
read_file /etc/shadow > "$stage/shadow"
grep -q '^root:' "$stage/shadow" || die "/etc/shadow in the base image has no root line"
if [ -n "$PASSWORD" ]; then
    hash="$(printf '%s' "$PASSWORD" | openssl passwd -5 -stdin)"
    [ -n "$hash" ] || die "openssl passwd failed"
else
    hash='*'
    if on "$USB_CONSOLE"; then echo "warning: USB_CONSOLE without PASSWORD: root cannot log in on the console" >&2; fi
fi
awk -F: -v OFS=: -v h="$hash" '$1 == "root" { $2 = h } { print }' "$stage/shadow" > "$stage/shadow.new"

read_file /etc/ssh/sshd_config |
    sed -e 's/^#\?PermitRootLogin.*/PermitRootLogin prohibit-password/' \
        -e 's/^#\?PasswordAuthentication.*/PasswordAuthentication no/' > "$stage/sshd_config"
grep -q '^PasswordAuthentication' "$stage/sshd_config" || echo 'PasswordAuthentication no' >> "$stage/sshd_config"
if [ -n "$ssh_pubkey" ]; then printf '%s\n' "$ssh_pubkey" > "$stage/authorized_keys"; fi

# The login on the USB console (ttyGS0, tailvision's --usb-console) waits for
# the port instead of failing every 10 s until init gives up on it for five
# minutes at a time, and for /boot/usb-console: without that file the port is
# tailvision's setup console, which a getty must not take. The wait is
# /etc/ttyGS0_wait.sh: sysvinit ignores a line whose command is longer than
# 127 characters. The line tests the marker again right before the getty
# starts: no marker, no getty (the wait script then waits for it again).
acm_line='acm::respawn:/bin/sh -c "/etc/ttyGS0_wait.sh; test -e /boot/usb-console && exec /sbin/getty -L ttyGS0 0 vt100 -l /etc/ttyGS0_handler.sh"'
read_file /etc/inittab |
    awk -v l="$acm_line" '/^acm::respawn:/ { print l; next } { print }' > "$stage/inittab"
grep -q '^acm::respawn:/bin/sh' "$stage/inittab" || { echo "inittab: no acm line to change" >&2; exit 1; }

# ---------------------------------------------------------------- root filesystem
echo ">> writing $out"
q() { printf '"%s"' "$1"; } # debugfs takes double-quoted arguments
cmds="$stage/debugfs.cmds"
put() { # put SRC DEST MODE: replace DEST with SRC, owned by root
    local src dst
    src="$(q "$1")"
    dst="$(q "$2")"
    printf 'rm %s\nwrite %s %s\nsif %s uid 0\nsif %s gid 0\nsif %s mode 0100%s\n' \
        "$dst" "$src" "$dst" "$dst" "$dst" "$dst" "$3" >> "$cmds"
}
dir() { # dir PATH MODE
    local d
    d="$(q "$1")"
    printf 'mkdir %s\nsif %s uid 0\nsif %s gid 0\nsif %s mode 040%s\n' "$d" "$d" "$d" "$d" "$2" >> "$cmds"
}
: > "$cmds"
put "$bin" /usr/bin/tailvision 755
put "$root/lichee/cvi-still/cvi-still" /usr/bin/cvi-still 755
dir /usr/share/cvi-still 755
put "$root/lichee/cvi-still/imx708.regs" /usr/share/cvi-still/imx708.regs 644
put "$ts_dir/tailscale" /usr/bin/tailscale 755
put "$ts_dir/tailscaled" /usr/sbin/tailscaled 755
for s in S05tailvision-boot S24tailvision-aiclevel S26tailvision-wifilog S95tailscaled S96tailvision; do
    put "$root/deploy/lichee/$s" "/etc/init.d/$s" 755
done
# The vendor S25wifimod loads the Wi-Fi driver; make it do so with
# aicwf_dbg_level=1 (the driver floods the boot log otherwise).
debugfs -R "cat /etc/init.d/S25wifimod" "$fs" 2>/dev/null > "$stage/S25wifimod"
if [ -s "$stage/S25wifimod" ]; then
    sh "$root/deploy/lichee/patch-s25wifimod" "$stage/S25wifimod" 1
    put "$stage/S25wifimod" /etc/init.d/S25wifimod 755
else
    echo "warning: no /etc/init.d/S25wifimod in the base image; Wi-Fi driver log level not set at load" >&2
fi
put "$root/deploy/lichee/ttyGS0_handler.sh" /etc/ttyGS0_handler.sh 755
put "$root/deploy/lichee/ttyGS0_wait.sh" /etc/ttyGS0_wait.sh 755
# The helper stays in the image so a unit can re-run it:
# patch-s25wifimod /etc/init.d/S25wifimod [level]
put "$root/deploy/lichee/patch-s25wifimod" /usr/bin/patch-s25wifimod 755
dir /etc/tailvision 755
dir /etc/tailvision/boot 755
for f in "$stage"/boot/*; do
    no_quote "boot file name" "$f"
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
# A directory the base image has already (/root/.ssh) is not an error, nor is
# an rm of a file that is not there.
err_re="^(write|mkdir|sif|rm):|: (No such|Could not|File exists)"
if grep -E "$err_re" "$stage/debugfs.log" |
    grep -v -e "^rm: File not found by ext2_lookup" -e "^mkdir: Ext2 directory already exists" | grep -q .; then
    grep -E "$err_re" "$stage/debugfs.log" | grep -v -e "^rm: File not found by ext2_lookup" -e "^mkdir: Ext2 directory already exists" >&2
    exit 1
fi
# Read back what matters.
for f in /usr/bin/tailvision /usr/bin/cvi-still /usr/sbin/tailscaled /usr/bin/patch-s25wifimod /etc/init.d/S24tailvision-aiclevel /etc/init.d/S26tailvision-wifilog /etc/init.d/S96tailvision; do
    debugfs -R "stat \"$f\"" "$fs" 2>/dev/null | grep -q "User:     0   Group:     0" ||
        { echo "!! $f missing or not owned by root in the image" >&2; exit 1; }
done
if [ -s "$stage/S25wifimod" ]; then
    debugfs -R "cat /etc/init.d/S25wifimod" "$fs" 2>/dev/null | grep -q 'aicwf_dbg_level=' ||
        { echo "!! /etc/init.d/S25wifimod in the image does not set aicwf_dbg_level" >&2; exit 1; }
fi
e2fsck -fn "$fs" > "$stage/fsck.log" 2>&1 ||
    { cat "$stage/fsck.log" >&2; echo "!! the root filesystem does not check clean" >&2; exit 1; }
mv -f "$part" "$out"

finished=1
echo
echo "image ready: $out"
echo "flash it with:  sudo dd if=$out of=/dev/sdX bs=4M status=progress conv=fsync"
# A unit called "tailvision" names itself tailvision-xxxx (last digits of its
# Wi-Fi MAC) on first boot; any other name is kept as it is.
name="$HOSTNAME"
[ "$HOSTNAME" = tailvision ] && name="tailvision-xxxx"
if [ -z "$WIFI_SSID" ]; then
    if on "$USB_CONSOLE"; then
        echo "no Wi-Fi configured, and the USB serial port carries a login (USB_CONSOLE), not the setup console: set WIFI_SSID, or remove usb-console from the boot partition to get the setup console over the USB cable"
    elif on "$LICHEE_USB_NETWORK"; then
        echo "no Wi-Fi configured, and this image keeps Sipeed's USB networking (LICHEE_USB_NETWORK), so there is no USB setup console: set WIFI_SSID, or use the USB network to reach the board"
    else
        echo "no Wi-Fi configured: about a minute after power-on, plug $name into a PC with a USB data cable and open https://signal-slot.github.io/tailvision/ in Chrome or Edge (or the serial port in a terminal, then Enter)"
    fi
elif [ -z "$TAILSCALE_AUTHKEY" ]; then
    echo "no Tailscale auth key: open http://$name.local/ after first boot to log in"
fi
