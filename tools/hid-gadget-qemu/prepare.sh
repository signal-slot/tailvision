#!/bin/bash
# SPDX-License-Identifier: MIT
#
# Fetches and builds everything the HID gadget qemu harness needs, into
# $CONNECTED_DEPS_DIR/tailvision-hid-qemu (or $HID_QEMU_DIR):
#
#   - a kernel.org stable kernel (pinned version and sha256), built from
#     x86_64_defconfig + kernel.config (configfs, libcomposite, f_hid,
#     f_acm, f_ecm, dummy_hcd, usbhid, hid-generic, hid-multitouch, evdev,
#     virtio-9p), everything built in;
#   - an initramfs (static busybox + init) that mounts the host's root file
#     system read-only over virtio-9p and runs the command run.sh gives it;
#   - from Ubuntu's archive (apt-get download, extracted without root, only
#     what the host lacks): qemu-system-x86, evtest, python3-evdev,
#     busybox-static, and the kernel's build tools (flex, bison, m4,
#     libelf-dev, libssl-dev).
#
# Idempotent: what is already there is reused. Nothing goes under /tmp.
# Prints what it built at the end.
set -euo pipefail

HERE=$(cd "$(dirname "$0")" && pwd)
D=${HID_QEMU_DIR:-${CONNECTED_DEPS_DIR:?set CONNECTED_DEPS_DIR (or HID_QEMU_DIR)}/tailvision-hid-qemu}
under_tmp() { case $(realpath -m -- "$1") in /tmp | /tmp/* | /var/tmp | /var/tmp/*) return 0 ;; esac; return 1; }
if under_tmp "$D"; then echo "refusing to build under $D" >&2; exit 1; fi
SYSROOT=$D/sysroot
# gcc, make, curl and apt-get put temporary files in $TMPDIR, else /tmp.
if [ -z "${TMPDIR:-}" ] || under_tmp "$TMPDIR"; then export TMPDIR=$D/tmp; fi

KVER=6.12.122
KSHA256=9996dbb27157f37ead16b49d64fef540a5a49e87165aeb129dd088d1dfc18f3a
KURL=https://cdn.kernel.org/pub/linux/kernel/v6.x/linux-$KVER.tar.xz
KBUILD=$D/build/linux-$KVER

mkdir -p "$D" "$D/debs" "$D/src" "$D/build" "$TMPDIR"
log() { printf '[prepare] %s\n' "$*" >&2; }

# ---------------------------------------------------------------- Ubuntu debs
# Downloads $@ and every dependency the host has not installed, and
# extracts them into $SYSROOT (dpkg-deb -x, no root, no maintainer scripts).
#
# The sysroot only ever holds what the host lacks, and comes after the host
# wherever the search order allows it (PATH appended, headers via
# -idirafter). Where it cannot (-L, LD_LIBRARY_PATH), what it holds is kept
# from mattering: the host's toolchain (libc, gcc, binutils, ...) is never
# extracted, and a package the host has installed is removed again. So a
# package that dpkg reports as not installed for a moment (apt upgrading it
# while this runs) never shadows the host's copy later.
installed() { dpkg-query -W -f='${Status}' "$1" 2>/dev/null | grep -q 'install ok installed'; }
# The host's toolchain: never extracted, whatever dpkg says at the moment.
host_toolchain() {
    case $1 in
    libc6 | libc6-dev | libc6-i386 | libc6-dev-* | libc-bin | libc-dev-bin | libc-dev | \
        linux-libc-dev | libcrypt1 | libcrypt-dev | libgcc* | gcc | gcc-* | cpp | cpp-* | \
        g++ | g++-* | libstdc++* | binutils | binutils-* | libbinutils | libctf* | \
        libsframe* | libgprofng* | libasan* | liblsan* | libtsan* | libubsan* | \
        libhwasan* | libitm* | libatomic* | libquadmath* | libgomp* | libcc1-* | \
        libisl* | libmpc* | libmpfr* | libgmp* | rpcsvc-proto | libnsl* | libtirpc*) return 0 ;;
    esac
    return 1
}
# Removes an extracted package's files from $SYSROOT (the marker holds the
# list dpkg-deb -x wrote; an empty marker from an older prepare.sh falls back
# to the .deb's own listing).
purge_deb() {
    local p=$1 m=$D/debs/.extracted.$1 deb f
    if [ -s "$m" ]; then
        cat "$m"
    else
        # shellcheck disable=SC2012 # newest by mtime; apt names debs <pkg>_<ver>_<arch>.deb
        deb=$(ls -t "$D/debs/${p}_"*.deb 2>/dev/null | head -n1) || true
        [ -n "$deb" ] && dpkg-deb --fsys-tarfile "$deb" | tar -t | grep -v '/$'
    fi | while IFS= read -r f; do
        f=${f#./}
        [ -n "$f" ] || continue
        if [ -L "$SYSROOT/$f" ] || [ -f "$SYSROOT/$f" ]; then rm -f "$SYSROOT/$f"; fi
    done || true
    rm -f "$m"
}
fetch_debs() {
    local want=() p m
    # Stale extractions first: a host toolchain package, or one the host has
    # installed since (it was only missing while apt was busy), goes away, so
    # nothing in the sysroot shadows the host's copy.
    for m in "$D"/debs/.extracted.*; do
        [ -e "$m" ] || continue
        p=${m##*/.extracted.}
        [[ " $* " == *" $p "* ]] && continue
        if host_toolchain "$p" || installed "$p"; then
            log "removing $p from the sysroot (host package)"
            purge_deb "$p"
        fi
    done
    while read -r p; do
        [ -n "$p" ] || continue
        host_toolchain "$p" && continue
        installed "$p" && continue
        [ -e "$D/debs/.extracted.$p" ] && continue
        want+=("$p")
    done < <(apt-cache depends --recurse --no-recommends --no-suggests \
        --no-conflicts --no-breaks --no-replaces --no-enhances "$@" |
        grep -v '^[ <]' | sort -u)
    # The packages asked for by name are always extracted, even when the
    # host has them (busybox-static: the initramfs needs the static binary).
    for p in "$@"; do
        [ -e "$D/debs/.extracted.$p" ] || [[ " ${want[*]-} " == *" $p "* ]] || want+=("$p")
    done
    [ ${#want[@]} -gt 0 ] || return 0
    log "apt-get download ${want[*]}"
    (cd "$D/debs" && apt-get download "${want[@]}")
    mkdir -p "$SYSROOT"
    for p in "${want[@]}"; do
        local deb
        # shellcheck disable=SC2012 # newest by mtime; apt names debs <pkg>_<ver>_<arch>.deb
        deb=$(ls -t "$D/debs/${p}_"*.deb | head -n1)
        dpkg-deb -x "$deb" "$SYSROOT"
        # Record the regular files and links it brought (for purge_deb).
        dpkg-deb --fsys-tarfile "$deb" | tar -t | grep -v '/$' > "$D/debs/.extracted.$p.part"
        mv "$D/debs/.extracted.$p.part" "$D/debs/.extracted.$p"
    done
    # Absolute symlinks (e.g. /usr/share/qemu/bios.bin -> /usr/share/seabios/
    # bios.bin) point at the host; re-point the ones the sysroot can satisfy.
    local l t
    while IFS= read -r -d '' l; do
        t=$(readlink "$l")
        if [[ $t == /* ]] && [ -e "$SYSROOT$t" ]; then ln -sfn "$SYSROOT$t" "$l"; fi
    done < <(find "$SYSROOT" -type l -print0)
}

debs=(busybox-static)
command -v flex >/dev/null || debs+=(flex)
command -v bison >/dev/null || debs+=(bison)
command -v m4 >/dev/null || debs+=(m4)
[ -e /usr/include/libelf.h ] || debs+=(libelf-dev)
[ -e /usr/include/openssl/ssl.h ] || debs+=(libssl-dev)
command -v qemu-system-x86_64 >/dev/null || debs+=(qemu-system-x86)
command -v evtest >/dev/null || debs+=(evtest)
python3 -c 'import evdev' 2>/dev/null || debs+=(python3-evdev)
fetch_debs "${debs[@]}"

# Development libraries (dangling .so links to the host's runtime libraries
# are fine: the host has libelf1, libssl3, zlib1g, libzstd1 installed).
for so in "$SYSROOT"/usr/lib/x86_64-linux-gnu/*.so; do
    [ -L "$so" ] && [ ! -e "$so" ] && ln -sfn "/usr/lib/x86_64-linux-gnu/$(readlink "$so")" "$so"
done
true

# python-evdev: only the evdev package, on a PYTHONPATH of its own
rm -rf "$D/pylib"
if [ -d "$SYSROOT/usr/lib/python3/dist-packages/evdev" ]; then
    mkdir -p "$D/pylib"
    ln -sfn "$SYSROOT/usr/lib/python3/dist-packages/evdev" "$D/pylib/evdev"
fi

# --------------------------------------------------------------------- kernel
tarball=$D/src/linux-$KVER.tar.xz
if ! [ -e "$tarball.ok" ]; then
    log "fetching $KURL"
    curl -fsSL --retry 3 -o "$tarball.part" "$KURL"
    echo "$KSHA256  $tarball.part" | sha256sum -c --quiet
    mv "$tarball.part" "$tarball"
    touch "$tarball.ok"
fi
src=$D/src/linux-$KVER
if ! [ -e "$src/.extracted" ]; then
    log "extracting linux-$KVER"
    rm -rf "$src"
    tar -C "$D/src" -xf "$tarball"
    touch "$src/.extracted"
fi

# The sysroot comes after the host everywhere: PATH appended, headers with
# -idirafter (after the host's system headers, never ahead of glibc's).
export PATH="$PATH:$SYSROOT/usr/bin:$SYSROOT/bin"
[ -d "$SYSROOT/usr/share/bison" ] && export BISON_PKGDATADIR="$SYSROOT/usr/share/bison"
[ -x "$SYSROOT/usr/bin/m4" ] && export M4="$SYSROOT/usr/bin/m4"
hostcc="gcc -idirafter $SYSROOT/usr/include -idirafter $SYSROOT/usr/include/x86_64-linux-gnu -L$SYSROOT/usr/lib/x86_64-linux-gnu"
kmake() { make -C "$src" O="$KBUILD" HOSTCC="$hostcc" "$@"; }

frag=$HERE/kernel.config
fragsum=$(sha256sum "$frag" | cut -d' ' -f1)
if [ "$(cat "$KBUILD/.hidq-fragment" 2>/dev/null)" != "$fragsum" ]; then
    log "configuring linux-$KVER (x86_64_defconfig + kernel.config)"
    mkdir -p "$KBUILD"
    kmake -s x86_64_defconfig
    "$src/scripts/kconfig/merge_config.sh" -m -O "$KBUILD" "$KBUILD/.config" "$frag" >/dev/null
    kmake -s olddefconfig
    bad=0
    while IFS= read -r line; do
        case $line in
        CONFIG_*=y) grep -qx "$line" "$KBUILD/.config" || { log "missing in .config: $line"; bad=1; } ;;
        "# CONFIG_"*" is not set") grep -q "^${line#\# }" "$KBUILD/.config" || grep -qx "$line" "$KBUILD/.config" || { log "not unset: $line"; bad=1; } ;;
        esac
    done < "$frag"
    [ $bad = 0 ] || { log "kernel.config did not apply"; exit 1; }
    echo "$fragsum" > "$KBUILD/.hidq-fragment"
fi
log "building linux-$KVER bzImage (make -j$(nproc))"
kmake -s -j"$(nproc)" bzImage
cp "$KBUILD/arch/x86/boot/bzImage" "$D/bzImage"

# ------------------------------------------------------------------ initramfs
busybox=$SYSROOT/usr/bin/busybox
[ -x "$busybox" ] || busybox=$SYSROOT/bin/busybox
initdir=$D/initramfs
rm -rf "$initdir"
mkdir -p "$initdir"
cp "$busybox" "$initdir/busybox"
cat > "$initdir/init" <<'EOF'
#!/bin/busybox sh
# SPDX-License-Identifier: MIT
# Init of the tailvision HID gadget harness (generated by prepare.sh).
# Mounts the host's / read-only (9p tag hostroot) at /host and the run
# directory read-write (9p tag hidqrun) over the same path inside it,
# chroots into it, runs <run dir>/cmd.sh, writes its exit status to
# <run dir>/status and powers off.
bb=/bin/busybox
$bb mount -t proc proc /proc
$bb mount -t sysfs sys /sys
$bb mount -t devtmpfs dev /dev
run=
for a in $($bb cat /proc/cmdline); do
    case $a in hidq.run=*) run=${a#hidq.run=} ;; esac
done
o=trans=virtio,version=9p2000.L,msize=262144
die() { echo "hidq-init: $*"; $bb sync; $bb reboot -f; }
[ -n "$run" ] || die "no hidq.run= on the command line"
$bb mount -t 9p -o $o,ro hostroot /host || die "mount hostroot"
$bb mount -t 9p -o $o,rw hidqrun "/host$run" || die "mount hidqrun"
$bb mount -t proc proc /host/proc
$bb mount -t sysfs sys /host/sys
$bb mount -t configfs configfs /host/sys/kernel/config
$bb mount -t devtmpfs dev /host/dev
$bb mkdir -p /host/dev/pts /host/dev/shm
$bb mount -t devpts devpts /host/dev/pts
$bb mount -t tmpfs shm /host/dev/shm
for d in /tmp /run /var/tmp /root; do
    [ -d "/host$d" ] && $bb mount -t tmpfs tmpfs "/host$d"
done
$bb chmod 1777 /host/tmp /host/var/tmp
$bb hostname hidq
$bb chroot /host /bin/sh "$run/cmd.sh" </dev/console >/dev/console 2>&1
echo $? > "/host$run/status"
$bb sync
$bb reboot -f
EOF
cat > "$D/initramfs.list" <<EOF
dir /dev 0755 0 0
nod /dev/console 0600 0 0 c 5 1
dir /bin 0755 0 0
file /bin/busybox $initdir/busybox 0755 0 0
dir /proc 0755 0 0
dir /sys 0755 0 0
dir /host 0755 0 0
file /init $initdir/init 0755 0 0
EOF
"$KBUILD/usr/gen_init_cpio" "$D/initramfs.list" | gzip -9 > "$D/initramfs.cpio.gz"

# --------------------------------------------------------------------- report
qemu=$(command -v qemu-system-x86_64)
qemu_ver() {
    # Only the sysroot's own qemu gets the sysroot's libraries.
    if [ "$qemu" = "$SYSROOT/usr/bin/qemu-system-x86_64" ]; then
        LD_LIBRARY_PATH="$SYSROOT/usr/lib/x86_64-linux-gnu${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}" "$qemu" --version
    else
        "$qemu" --version
    fi | head -n1
}
{
    echo "harness dir:  $D"
    echo "kernel:       linux-$KVER -> $D/bzImage"
    echo "kernel cfg:   $KBUILD/.config (x86_64_defconfig + $frag)"
    echo "initramfs:    $D/initramfs.cpio.gz ($(basename "$busybox") from busybox-static)"
    echo "qemu:         $qemu ($(qemu_ver))"
    echo "evtest:       $(command -v evtest)"
    echo "python-evdev: $(PYTHONPATH="$D/pylib" python3 -c 'import evdev,os; print(os.path.dirname(evdev.__file__))')"
    if [ -r /dev/kvm ] && [ -w /dev/kvm ]; then echo "accel:        kvm"; else echo "accel:        tcg (/dev/kvm not usable by $(id -un))"; fi
} | tee "$D/prepared.txt"
