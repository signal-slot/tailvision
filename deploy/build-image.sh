#!/bin/bash
# Builds a ready-to-flash SD card image for a Raspberry Pi Zero W:
# official Raspberry Pi OS Lite (32-bit, Trixie) + tailvision + Tailscale,
# with hostname / user / Wi-Fi / SSH pre-configured through cloud-init.
#
#   deploy/build-image.sh            # -> build/<hostname>.img (default tailvision.img)
#   TV_HOSTNAME=tv-03 deploy/build-image.sh   # one unit, overriding image.env
#   BUILD_DIR=/srv/tv-images deploy/build-image.sh   # downloads and image there
#
# BUILD_DIR names the directory for the downloads and the image (default
# build/ in this repository; a relative path counts from the repository root,
# like a relative CARGO_TARGET_DIR). It is a build-host setting, not a
# per-unit one, so it is not in deploy/image.env.example.
#
# Defaults (hostname tailvision, user pi, no SSH key or password, JP,
# Asia/Tokyo) can be overridden in deploy/image.env, or the file named by
# IMAGE_ENV (see image.env.example). On a terminal the script asks for Wi-Fi
# and a Tailscale auth key when the file has none; without a terminal those
# stay empty. An invalid value stops the build before anything is downloaded.
#
# Needs: sudo (loop-mounting the image), xz, curl, openssl, losetup, parted,
# e2fsck, resize2fs, and cargo with the arm-unknown-linux-musleabihf target (built every run, incrementally).
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
# BUILD_DIR puts the downloads and the image elsewhere than build/ here. A
# relative path is relative to the repository root, not to the caller's
# directory (the same rule cargo applies to a relative CARGO_TARGET_DIR).
build="${BUILD_DIR:-build}"
case "$build" in /*) ;; *) build="$root/$build" ;; esac
env_file="${IMAGE_ENV:-$root/deploy/image.env}"

BASE_IMAGE_URL="${BASE_IMAGE_URL:-https://downloads.raspberrypi.com/raspios_lite_armhf/images/raspios_lite_armhf-2026-10-06/2026-10-06-raspios-trixie-armhf-lite.img.xz}"
TAILSCALE_VERSION="${TAILSCALE_VERSION:-1.104.1}"

die() { echo "build-image: $*" >&2; exit 1; }
on() { # on VALUE: a switch is off when empty, 0, false, no or off
    case "${1:-}" in "" | 0 | false | no | off | FALSE | NO | OFF | False | No | Off) return 1 ;; *) return 0 ;; esac
}

# ---------------------------------------------------------------- settings
# The hostname comes from TV_HOSTNAME on the command line, else from image.env
# (TV_HOSTNAME, or HOSTNAME as the older alias), else "tailvision". The
# HOSTNAME of the calling shell is never used: bash sets it to the build
# machine's name and Docker/CI containers export their container ID in it.
cli_hostname="${TV_HOSTNAME:-}"
unset HOSTNAME TV_HOSTNAME
if [ -f "$env_file" ]; then
    # shellcheck disable=SC1090
    . "$env_file"
elif [ -n "${IMAGE_ENV:-}" ]; then
    # A settings file named explicitly must not be skipped silently: the
    # image would come out with the defaults instead of this unit's values.
    die "IMAGE_ENV=$IMAGE_ENV does not exist"
fi
HOSTNAME="${cli_hostname:-${TV_HOSTNAME:-${HOSTNAME:-tailvision}}}"
TV_HOSTNAME="$HOSTNAME"
USERNAME="${USERNAME:-pi}"
WIFI_COUNTRY="${WIFI_COUNTRY:-JP}"
WIFI_COUNTRY="${WIFI_COUNTRY^^}"
TIMEZONE="${TIMEZONE:-Asia/Tokyo}"

# These end up in a file name, YAML, sed and the kernel command line. The
# hostname rule is tailvision's own (netmgr::set_hostname).
[[ "$HOSTNAME" =~ ^[A-Za-z0-9]([A-Za-z0-9-]{0,61}[A-Za-z0-9])?$ ]] ||
    die "HOSTNAME '$HOSTNAME' must be 1-63 letters, digits and hyphens, not starting or ending with a hyphen"
[[ "$USERNAME" =~ ^[a-z_][a-z0-9_-]{0,31}$ ]] ||
    die "USERNAME '$USERNAME' is not a valid Linux user name"
[[ "$WIFI_COUNTRY" =~ ^[A-Z]{2}$ ]] ||
    die "WIFI_COUNTRY '$WIFI_COUNTRY' must be a two-letter ISO 3166-1 code such as JP"
[[ "$TIMEZONE" =~ ^[A-Za-z0-9_+/-]+$ ]] ||
    die "TIMEZONE '$TIMEZONE' is not a time zone name such as Asia/Tokyo"

# Wi-Fi is optional: without it the unit is set up over its USB cable from a
# PC (name, Wi-Fi, Tailscale; see First boot in README.md). Secrets are read without echo and
# never written to disk outside the image itself.
if [ -t 0 ] && [ -z "${WIFI_SSID:-}" ]; then
    read -rp "Wi-Fi SSID (Enter to skip and set up over the USB cable): " WIFI_SSID
fi
WIFI_SSID="${WIFI_SSID:-}"
WIFI_PSK="${WIFI_PSK:-}"
if [ -n "$WIFI_SSID" ] && [ -z "$WIFI_PSK" ] && [ -t 0 ]; then
    read -rsp "Wi-Fi password (Enter for an open network): " WIFI_PSK; echo
fi
# WPA2-PSK: a passphrase of 8-63 printable ASCII characters, or exactly 64 hex
# digits (the raw key). Anything else builds an image that never joins.
if [ -n "$WIFI_PSK" ]; then
    psk_ok=
    old_lc="${LC_ALL-}"
    LC_ALL=C
    [[ "$WIFI_PSK" =~ ^[\ -~]{8,63}$ || "$WIFI_PSK" =~ ^[0-9A-Fa-f]{64}$ ]] && psk_ok=1
    LC_ALL="$old_lc"
    [ -n "$psk_ok" ] ||
        die "WIFI_PSK must be 8-63 printable ASCII characters or exactly 64 hex digits (it has ${#WIFI_PSK} characters)"
fi
if [ -t 0 ] && [ -z "${TAILSCALE_AUTHKEY:-}" ]; then
    read -rsp "Tailscale auth key (optional, Enter to skip): " TAILSCALE_AUTHKEY; echo
fi
TAILSCALE_AUTHKEY="${TAILSCALE_AUTHKEY:-}"
# No SSH key or password is baked in by default: the image may be handed to
# others. Shell access comes through Tailscale SSH once the unit is logged in.
SSH_PUBKEY_FILE="${SSH_PUBKEY_FILE:-}"
SSH_PUBKEY_FILE="${SSH_PUBKEY_FILE/#\$HOME/$HOME}"
SSH_PUBKEY_FILE="${SSH_PUBKEY_FILE/#\~/$HOME}"
PASSWORD="${PASSWORD:-}"
HOTSPOT_PASSWORD="${HOTSPOT_PASSWORD:-}"

# tailvision refuses to start with a hotspot password under 8 characters, and
# WPA2 takes at most 63: either way the unit would never raise its hotspot.
if [ -n "$HOTSPOT_PASSWORD" ] && { [ "${#HOTSPOT_PASSWORD}" -lt 8 ] || [ "${#HOTSPOT_PASSWORD}" -gt 63 ]; }; then
    die "HOTSPOT_PASSWORD must be 8 to 63 characters"
fi

ssh_pubkey=""
if [ -n "$SSH_PUBKEY_FILE" ]; then
    # A key file that was asked for but is not there would silently give a
    # unit without LAN SSH. One key per line; blank lines and comments go.
    [ -f "$SSH_PUBKEY_FILE" ] || die "SSH_PUBKEY_FILE $SSH_PUBKEY_FILE does not exist"
    ssh_pubkey="$(grep -v -e '^[[:space:]]*$' -e '^[[:space:]]*#' "$SSH_PUBKEY_FILE" || true)"
    [ -n "$ssh_pubkey" ] || die "SSH_PUBKEY_FILE $SSH_PUBKEY_FILE holds no key"
fi

# A YAML double-quoted scalar: backslashes and double quotes escaped, so a
# Wi-Fi name or password with either cannot break network-config.
yaml_str() {
    local s="${1//\\/\\\\}"
    printf '"%s"' "${s//\"/\\\"}"
}

mkdir -p "$build"
out="$build/$HOSTNAME.img"

# ---------------------------------------------------------------- inputs
base_xz="$build/$(basename "$BASE_IMAGE_URL")"
base_img="${base_xz%.xz}"
if [ ! -f "$base_img" ]; then
    if [ ! -f "$base_xz" ]; then
        # Downloaded under a temporary name and kept only once its checksum
        # matched: an interrupted or failed download (an HTML error page)
        # would otherwise be taken for the image on every later run.
        echo ">> downloading $(basename "$base_xz")"
        rm -f "$base_xz.part" "$base_xz.sha256"
        curl -fL --progress-bar -o "$base_xz.part" "$BASE_IMAGE_URL"
        curl -fsSL -o "$base_xz.sha256" "$BASE_IMAGE_URL.sha256"
        want="$(awk 'NR == 1 { print $1 }' "$base_xz.sha256")"
        got="$(sha256sum "$base_xz.part" | awk '{ print $1 }')"
        if [ -z "$want" ] || [ "$want" != "$got" ]; then
            rm -f "$base_xz.part"
            die "checksum mismatch for $(basename "$base_xz"): expected '$want', got '$got'"
        fi
        mv "$base_xz.part" "$base_xz"
    fi
    # Same for the extraction: an interrupted one must not leave a truncated
    # base image behind.
    echo ">> extracting $(basename "$base_xz")"
    xz -dc "$base_xz" > "$base_img.part"
    mv "$base_img.part" "$base_img"
fi

ts_tgz="$build/tailscale_${TAILSCALE_VERSION}_arm.tgz"
ts_dir="$build/tailscale_${TAILSCALE_VERSION}_arm"
if [ ! -x "$ts_dir/tailscaled" ]; then
    if [ ! -f "$ts_tgz" ]; then
        echo ">> downloading tailscale $TAILSCALE_VERSION"
        curl -fL --progress-bar -o "$ts_tgz.part" "https://pkgs.tailscale.com/stable/$(basename "$ts_tgz")"
        mv "$ts_tgz.part" "$ts_tgz"
    fi
    tar xzf "$ts_tgz" -C "$build"
    [ -x "$ts_dir/tailscaled" ] || die "$(basename "$ts_tgz") holds no tailscaled"
fi

# Cargo puts the build under $CARGO_TARGET_DIR when set (relative to the
# directory cargo runs in, the repository root here).
target_dir="${CARGO_TARGET_DIR:-target}"
case "$target_dir" in /*) ;; *) target_dir="$root/$target_dir" ;; esac
bin="$target_dir/arm-unknown-linux-musleabihf/release/tailvision"
# Always run cargo: it is incremental, and a binary left from an older
# checkout must not go into the image.
echo ">> building tailvision for ARMv6"
(cd "$root" && cargo build --release --target arm-unknown-linux-musleabihf)
[ -x "$bin" ] || die "cargo did not produce $bin"

# ---------------------------------------------------------------- image
# The image is built under a temporary name and moved to $out when it is
# done, so a failed rebuild leaves an earlier good image in place (as in
# build-image-lichee.sh). The trap is set before anything is written, so a
# failure in any step below (copy, resize, loop device, mount) removes the
# half-built $part and nothing else.
part="$out.part"
loop=""
bootmnt=""
rootmnt=""
finished=0
cleanup() {
    set +e
    [ -n "$bootmnt" ] && sudo umount "$bootmnt" 2>/dev/null
    [ -n "$rootmnt" ] && sudo umount "$rootmnt" 2>/dev/null
    [ -n "$loop" ] && sudo losetup -d "$loop" 2>/dev/null
    [ -n "$bootmnt" ] && rmdir "$bootmnt" 2>/dev/null
    [ -n "$rootmnt" ] && rmdir "$rootmnt" 2>/dev/null
    if [ "$finished" = 0 ]; then
        echo "!! build failed, removing the half-built $part" >&2
        rm -f "$part"
    fi
}
trap cleanup EXIT

# Never build on a leftover $part from a run that was killed before its
# trap: cp must create a fresh file (reflink included).
rm -f "$part"
echo ">> copying base image to $part"
cp --reflink=auto "$base_img" "$part"
# The image ends up holding secrets (Tailscale auth key, PSK, hotspot
# password, password hash): owner only. mv keeps the mode.
chmod 600 "$part"

# Make sure the root filesystem has room for Tailscale (~60 MB) and friends.
# Raspberry Pi OS expands the root partition to the card on first boot anyway.
echo ">> growing root partition by 256 MB"
truncate -s +256M "$part"
parted -s "$part" resizepart 2 100%

loop="$(sudo losetup -Pf --show "$part")"
[ -n "$loop" ] || die "losetup gave no loop device"
bootmnt="$(mktemp -d)"
rootmnt="$(mktemp -d)"

sudo e2fsck -fp "${loop}p2" >/dev/null
sudo resize2fs "${loop}p2" >/dev/null 2>&1
sudo mount "${loop}p1" "$bootmnt"
sudo mount "${loop}p2" "$rootmnt"

# ---------------------------------------------------------------- cloud-init (boot partition)
echo ">> writing cloud-init user-data / network-config"
passwd_lines=""
if [ -n "$PASSWORD" ]; then
    # On stdin, so the password does not show in the process list.
    hash="$(printf '%s\n' "$PASSWORD" | openssl passwd -6 -stdin)"
    passwd_lines="    lock_passwd: false
    passwd: \"$hash\""
else
    passwd_lines="    lock_passwd: true"
fi
key_lines=""
if [ -n "$ssh_pubkey" ]; then
    key_lines="    ssh_authorized_keys:"
    while IFS= read -r key; do
        key_lines+=$'\n'"      - $(yaml_str "$key")"
    done <<< "$ssh_pubkey"
fi

# adm is left out of the user's groups: cloud-init logs its config, Wi-Fi PSK
# included, to /var/log/cloud-init.log, which group adm can read.
# There is no enable_ssh key: it is not in upstream cloud-init's schema
# (`cloud-init schema` rejects it). sshd is enabled by the boot partition's
# `ssh` flag file below, not by cloud-init.
sudo tee "$bootmnt/user-data" >/dev/null <<EOF
#cloud-config

hostname: $HOSTNAME
manage_etc_hosts: true
timezone: $TIMEZONE

users:
  - name: $USERNAME
    groups: users,dialout,audio,netdev,video,plugdev,input,gpio,spi,i2c,render,sudo
    shell: /bin/bash
    sudo: ALL=(ALL) NOPASSWD:ALL
$passwd_lines
$key_lines

ssh_pwauth: false

runcmd:
  # Belt and braces for the Wi-Fi regulatory domain / rfkill on first boot.
  - [ sh, -c, "raspi-config nonint do_wifi_country $WIFI_COUNTRY || true" ]
  - [ sh, -c, "rfkill unblock wifi || true" ]
EOF

{
    cat <<EOF
network:
  version: 2
  ethernets:
    eth0:
      dhcp4: true
      optional: true
EOF
    if [ -n "$WIFI_SSID" ]; then
        cat <<EOF
  wifis:
    renderer: NetworkManager
    wlan0:
      dhcp4: true
      regulatory-domain: "$WIFI_COUNTRY"
      access-points:
        $(yaml_str "$WIFI_SSID"):
EOF
        if [ -n "$WIFI_PSK" ]; then echo "          password: $(yaml_str "$WIFI_PSK")"; fi
        echo "      optional: true"
    fi
} | sudo tee "$bootmnt/network-config" >/dev/null

if [ -n "$TAILSCALE_AUTHKEY" ]; then
    printf '%s\n' "$TAILSCALE_AUTHKEY" | sudo tee "$bootmnt/tailscale-authkey" >/dev/null
fi
if [ -n "$HOTSPOT_PASSWORD" ]; then
    # Per-unit hotspot password (print it on the label). Without this file the
    # binary's default applies.
    printf '%s\n' "$HOTSPOT_PASSWORD" | sudo tee "$bootmnt/hotspot-password" >/dev/null
fi
if on "${USB_ETHERNET:-}"; then
    # Debugging: tailvision adds a USB Ethernet function to the gadget while
    # this marker exists.
    sudo touch "$bootmnt/usb-ethernet"
else
    sudo rm -f "$bootmnt/usb-ethernet"
fi
if on "${USB_CONSOLE:-}"; then
    # tailvision adds a USB serial console (login on ttyGS0) while this
    # marker exists.
    sudo touch "$bootmnt/usb-console"
else
    sudo rm -f "$bootmnt/usb-console"
fi
# sshd is enabled by this flag file, not by cloud-init (see user-data above).
# sshd listens on LAN only when the builder supplied a key
# (development units). Everything else uses Tailscale SSH, which is gated by
# the tailnet's ACL, or the setup page. Raspberry Pi OS enables sshd when
# this marker file exists, so it is created only in that case.
if [ -n "$ssh_pubkey" ]; then
    sudo touch "$bootmnt/ssh"
else
    sudo rm -f "$bootmnt/ssh"
fi
# USB port in peripheral (gadget) mode: touch screen + keyboard for
# the device under test, which also powers the unit. Comment this out to use a
# USB webcam on the port instead.
# Only an active line counts: a commented-out one must not suppress it.
if ! grep -Eq '^[[:space:]]*dtoverlay=dwc2,dr_mode=peripheral' "$bootmnt/config.txt"; then
    printf '\n# tailvision: USB gadget mode (touch screen and keyboard for the device under test)\n[all]\ndtoverlay=dwc2,dr_mode=peripheral\n' | sudo tee -a "$bootmnt/config.txt" >/dev/null
fi
# dwc2 must stay unbound until tailvision loads it. The blacklist file in the
# root fs is not in the base image's initramfs, whose udev would load dwc2
# before systemd starts. modprobe.blacklist= on the kernel command line is read
# by kmod in the initramfs and the root fs alike (modprobe(8); kmod
# libkmod/libkmod-config.c, kcmdline_parse_result: each listed module goes
# through kmod_config_add_blacklist, as a `blacklist` line in modprobe.d(5)
# does). A blacklist only stops alias lookups such as udev's (modprobe.d(5);
# tools/modprobe.c always sets KMOD_PROBE_APPLY_BLACKLIST_ALIAS_ONLY and adds
# the by-name check only with -b), so tailvision's `modprobe dwc2` still works.
# Merge into an existing parameter rather than adding a second one; do nothing
# when dwc2 is already listed.
if ! grep -Eq '(^|[[:space:]])modprobe\.blacklist=([^[:space:]]*,)?dwc2(,|[[:space:]]|$)' "$bootmnt/cmdline.txt"; then
    if grep -Eq '(^|[[:space:]])modprobe\.blacklist=' "$bootmnt/cmdline.txt"; then
        # An empty list gets "dwc2", a filled one ",dwc2".
        sudo sed -i -E \
            -e 's/(^|[[:space:]])modprobe\.blacklist=([[:space:]]|$)/\1modprobe.blacklist=dwc2\2/' -e t \
            -e 's/(^|[[:space:]])(modprobe\.blacklist=[^[:space:]]+)/\1\2,dwc2/' "$bootmnt/cmdline.txt"
    else
        sudo sed -i -e 's/[[:space:]]*$/ modprobe.blacklist=dwc2/' "$bootmnt/cmdline.txt"
    fi
fi
# Wi-Fi regulatory domain: the kernel parameter is what raspi-config sets, and
# the file lets tailvision re-apply it and lift the rfkill block itself.
printf '%s\n' "$WIFI_COUNTRY" | sudo tee "$bootmnt/wifi-country" >/dev/null
sudo sed -i -e "s/\s*cfg80211.ieee80211_regdom=\S*//" -e "s/\$/ cfg80211.ieee80211_regdom=$WIFI_COUNTRY/" "$bootmnt/cmdline.txt"

# ---------------------------------------------------------------- root filesystem
echo ">> installing tailvision and tailscale into the root filesystem"
sudo install -m 755 "$bin" "$rootmnt/usr/local/bin/tailvision"
sudo install -m 644 "$root/deploy/tailvision.service" "$rootmnt/etc/systemd/system/tailvision.service"

sudo install -m 755 "$ts_dir/tailscaled" "$rootmnt/usr/sbin/tailscaled"
sudo install -m 755 "$ts_dir/tailscale" "$rootmnt/usr/bin/tailscale"
sudo install -m 644 "$ts_dir/systemd/tailscaled.service" "$rootmnt/etc/systemd/system/tailscaled.service"
sudo install -m 644 "$ts_dir/systemd/tailscaled.defaults" "$rootmnt/etc/default/tailscaled"
sudo install -m 644 "$root/deploy/tailscale-firstboot.service" "$rootmnt/etc/systemd/system/tailscale-firstboot.service"
sudo install -m 644 "$root/deploy/modules-gadget.conf" "$rootmnt/etc/modules-load.d/tailvision-gadget.conf"
sudo install -m 644 "$root/deploy/modprobe-gadget.conf" "$rootmnt/etc/modprobe.d/tailvision-gadget.conf"
# The boot partition holds user-data with the same secrets. vfat has no
# owners, so restrict it by mount mask: only root may read it. That is enough:
# tailvision, tailscale-firstboot, cloud-init and raspi-config all run as root.
# The whole options field is replaced, so a rerun yields the same line; the
# device, fs type and dump/pass fields and every other line stay as they are.
sudo sed -i -E 's|^([^#[:space:]]+[[:space:]]+/boot/firmware[[:space:]]+[^[:space:]]+[[:space:]]+)[^[:space:]]+|\1defaults,fmask=0077,dmask=0077|' \
    "$rootmnt/etc/fstab"
sudo install -d "$rootmnt/etc/systemd/journald.conf.d"
sudo install -m 644 "$root/deploy/journald-persistent.conf" "$rootmnt/etc/systemd/journald.conf.d/tailvision.conf"
sudo install -d "$rootmnt/etc/NetworkManager/dnsmasq-shared.d"
# The file names the unit; write this image's hostname into it, as tailvision
# itself does on start (netmgr::write_local_dns), so the first boot agrees.
# The hostname is letters, digits and hyphens only (checked above).
dns_conf="$rootmnt/etc/NetworkManager/dnsmasq-shared.d/tailvision.conf"
sed -e "s/^interface-name=tailvision,/interface-name=$HOSTNAME,/" \
    -e "s/^interface-name=tailvision\.local,/interface-name=$HOSTNAME.local,/" \
    "$root/deploy/dnsmasq-hotspot.conf" | sudo tee "$dns_conf" >/dev/null
sudo chmod 644 "$dns_conf"

# Equivalent of `systemctl enable` without booting the image.
wants="$rootmnt/etc/systemd/system/multi-user.target.wants"
sudo mkdir -p "$wants"
for unit in tailvision.service tailscaled.service tailscale-firstboot.service; do
    sudo ln -sf "/etc/systemd/system/$unit" "$wants/$unit"
done

sync
# Only now the image is complete: move it into place (same directory, atomic
# rename; a rebuild replaces the old image here and not before).
mv -f "$part" "$out"
finished=1
cleanup
trap - EXIT

echo
echo "image ready: $out"
echo "flash it with Raspberry Pi Imager (choose 'Use custom', skip OS customisation) or:"
echo "  sudo dd if=$out of=/dev/sdX bs=4M status=progress conv=fsync"
# A unit left at the default name renames itself tailvision-xxxx (the end of
# its Wi-Fi MAC) on first start: supervisor::ensure_unique_hostname.
unit_name="$HOSTNAME"
if [ "$HOSTNAME" = tailvision ]; then
    unit_name="tailvision-xxxx"
    echo "the unit names itself tailvision-xxxx on first boot (xxxx: the last digits of its Wi-Fi MAC address)"
fi
if [ -z "$WIFI_SSID" ]; then
    if on "${USB_CONSOLE:-}"; then
        echo "no Wi-Fi configured, and the USB serial port carries a login (USB_CONSOLE), not the setup console: set WIFI_SSID, or remove usb-console from the boot partition to get the setup console over the USB cable"
    else
        echo "no Wi-Fi configured: after the first boot, plug $unit_name into a PC with a USB data cable and open https://signal-slot.github.io/tailvision/ in Chrome or Edge (or the serial port in a terminal, then Enter)"
    fi
elif [ -z "$TAILSCALE_AUTHKEY" ]; then
    echo "no Tailscale auth key: open http://$unit_name.local/ after first boot to log in"
fi
