# Raspberry Pi Zero W / Zero 2 W image build check (host, no device)

Date: 2026-12-19. Commit: b1dd22d (main, `deploy/build-image.sh` unchanged).
Host: x86_64, Ubuntu 24.04.5 LTS, Linux 6.8.0, 8 CPUs, 7939 MB RAM, no swap
(`free -m`: 7338 MB available before the build).
Tools: rustc 1.100.1 / cargo 1.100.1 (target arm-unknown-linux-musleabihf, linked with rust-lld
per `.cargo/config.toml`), e2fsck/debugfs 1.47.0, GNU parted 3.6, mtools 4.0.43, xz 5.4.5,
OpenSSL 3.0.13, util-linux losetup/sfdisk, python3 with PyYAML.
Inputs: Raspberry Pi OS Lite **2026-10-06 trixie armhf**
(`2026-10-06-raspios-trixie-armhf-lite.img.xz`, sha256 `2c302771…12e1632`, equal to the
published `.sha256`), **Tailscale 1.104.1** arm (`tailscale_1.104.1_arm.tgz`).

**The image was not booted on a board, not run in an emulator, and not flashed or written to
any device.** It was only built and read back on the host (read-only loop mount, e2fsck -fn).
Nothing here says anything about behaviour on a Pi Zero.

## Setup
`IMAGE_ENV` = throwaway file in `$TMPDIR` (fake values only):
TV_HOSTNAME=tv-imagecheck, USERNAME=pi, PASSWORD=throwaway-pass, WIFI_COUNTRY=JP,
WIFI_SSID=test-ssid, WIFI_PSK=not-a-real-psk-123, TAILSCALE_AUTHKEY=tskey-auth-FAKE-not-real,
HOTSPOT_PASSWORD=hotspot-test-123, SSH_PUBKEY_FILE = a fresh `ssh-keygen -t ed25519 -N ''`
key made in `$TMPDIR` (comment `imagecheck-throwaway`), USB_ETHERNET= and USB_CONSOLE= (empty,
the defaults of `deploy/image.env.example`), TIMEZONE=Asia/Tokyo. stdin was `/dev/null`, so the
script asked nothing.

`build-image.sh` hard-codes `build="$root/build"`, so it ran from a git worktree of b1dd22d
under `$TMPDIR` (`git worktree add --detach $TMPDIR/pi-wt b1dd22d`, removed afterwards); its
`build/` was therefore under `$TMPDIR`. The `.img.xz` and the Tailscale tgz were downloaded
once (cold, ~55 s and ~5 s) into `$CONNECTED_DEPS_DIR/tailvision-pi`, the checksum compared
against the published `.sha256`, and both symlinked into the worktree's `build/`; the script
then skipped its own download and only extracted. `CARGO_TARGET_DIR=$TMPDIR/target` (cold).
The script's `mktemp -d` mount dirs follow `TMPDIR`, so they were under `$TMPDIR` too.
Nothing was put in `/tmp` or `/var/tmp`.

Tool check: `sudo -n true` works (passwordless sudo), so the script ran normally and the
no-sudo fallback was not needed. losetup, parted, e2fsck, resize2fs, xz, curl, openssl,
sfdisk, mdir/mcopy/mtype, debugfs, file, readelf present; rustup target
arm-unknown-linux-musleabihf already installed. Missing: qemu-system-arm (only needed by the
separate qemu item).

## Steps
| Step | Ran | Result |
|---|---|---|
| Download base image + `.sha256`, Tailscale tgz into `$CONNECTED_DEPS_DIR/tailvision-pi` | ran (cold) | ok, sha256 matches |
| Extract `.img.xz` (script) | ran | ok, 2785017856 B |
| `cargo build --release --target arm-unknown-linux-musleabihf` (script) | ran (cold target dir) | ok, 2m46s; no OOM. Peak RSS of the whole run 2216228 KB (2.1 GiB), which is why a 1.7 GB host was killed |
| copy, `truncate +256M`, `parted resizepart 2 100%`, losetup, e2fsck -fp, resize2fs, mount, writes | ran (sudo) | ok |
| Whole first run | ran | **rc 0, 3m59s** (downloads pre-placed; cold extraction and cold cargo) |
| Leftovers after run 1 | checked | `losetup -a` empty, mount table equal to before, no `tmp.*` mount dirs, no `.part` files, worktree `git status` clean |
| Second run over the same output | ran | **rc 0, 25 s**; extraction and download skipped, cargo 1.4 s, image rebuilt from the base image and overwritten in place (same inode, same size, new mtime) |
| Leftovers after run 2 | checked | `losetup -a` empty, mounts unchanged, no `tmp.*` dirs, no `.part`; `build/` holds only the base `.img`, the two symlinks, `tailscale_1.104.1_arm/` and `tv-imagecheck.img` |
| Secrets in script output | checked | none of the four fake secrets appear in the stdout/stderr of either run |
| Boot / flash / emulation / any board | **not run** (out of scope) | – |

Image: `tv-imagecheck.img`, 3053453312 B. `sfdisk -d`: p1 start 16384 (offset 8388608),
1048576 sectors, type c (FAT32); p2 start 1064960 (offset 545259520), 4898816 sectors, type 83.
The base image's p2 is 4374528 sectors: grown by exactly 524288 sectors = 256 MiB. Ext4 block
count after resize2fs: 612352 × 4 KiB = the whole grown partition. Disk label 0x4c032286
unchanged, so `root=PARTUUID=4c032286-02` in cmdline.txt and the fstab still match.

## Inspection (second-run image, `losetup -r`, mounted `ro` / `ro,noload`)
FAT has no Unix owner or modes; boot rows give the size and content. Root-fs rows: mode, owner, size.

| Item | Found | OK |
|---|---|---|
| boot `user-data` | 759 B. `hostname: tv-imagecheck`, `manage_etc_hosts: true`, `timezone: Asia/Tokyo`; user `pi`, groups incl. sudo, `sudo: ALL=(ALL) NOPASSWD:ALL`, `lock_passwd: false`, `passwd: "$6$IH.EcClLTAhZDxKZ$…"`: `openssl passwd -6 -salt IH.EcClLTAhZDxKZ throwaway-pass` gives the same hash; `ssh_authorized_keys` holds exactly the generated key; `enable_ssh: true`, `ssh_pwauth: false`; runcmd regdom JP + rfkill. Parses with PyYAML | yes |
| boot `network-config` | 285 B. Parses with PyYAML: eth0 dhcp4 optional; `wifis.renderer: NetworkManager`, wlan0 dhcp4, `regulatory-domain: "JP"`, access point `"test-ssid"` with `password: "not-a-real-psk-123"` (both quoted), optional. Replaces the base image's all-comment file | yes |
| boot `config.txt` | base content kept; ends with `# tailvision: USB gadget mode …` / `[all]` / `dtoverlay=dwc2,dr_mode=peripheral`; `dr_mode=peripheral` occurs exactly once after two runs (the base's own trailing empty `[all]` stays, harmless) | yes |
| boot `cmdline.txt` | one line: `console=serial0,115200 console=tty1 root=PARTUUID=4c032286-02 rootfstype=ext4 fsck.repair=yes rootwait resize cfg80211.ieee80211_regdom=JP`; one regdom. No `modules-load=` is expected: the deploy files use `/etc/modules-load.d` (libcomposite) and blacklist dwc2, which tailvision loads itself (src/gadget.rs) | yes |
| boot `wifi-country` | `JP\n` | yes |
| boot `tailscale-authkey` | `tskey-auth-FAKE-not-real\n` (read by deploy/tailscale-firstboot.service via `tr -d '[:space:]'`) | yes |
| boot `hotspot-password` | `hotspot-test-123\n` (src/main.rs trims) | yes |
| boot flags | `ssh` present (empty; key given); `usb-ethernet` and `usb-console` absent (switches empty) | yes |
| boot paths vs src | `board::boot_file` → `/boot/firmware/{hotspot-password,wifi-country,usb-ethernet,usb-console,tailvision-status.txt}`; the fstab mounts p1 at `/boot/firmware`; tailvision.service has `ReadWritePaths=-/boot/firmware -/etc/NetworkManager/dnsmasq-shared.d …`. No mismatch | yes |
| `/usr/local/bin/tailvision` | 0755 root:root, 6996416 B, `cmp`-identical to the cargo output; `file`: ELF 32-bit LSB executable, ARM, EABI5, statically linked, stripped; `readelf -A`: Tag_CPU_arch v6, Tag_FP_arch VFPv2, hard-float ABI. Matches `ExecStart=/usr/local/bin/tailvision --device /dev/video0` | yes |
| `/etc/systemd/system/tailvision.service` | 0644 root:root, 1388 B, `cmp` = deploy/tailvision.service | yes |
| `/usr/sbin/tailscaled`, `/usr/bin/tailscale` | 0755 root:root, 37537315 / 32001424 B, `cmp` = tgz contents; ELF 32-bit ARM static | yes |
| `/etc/systemd/system/tailscaled.service`, `/etc/default/tailscaled` | 0644 root:root, 634 / 287 B, `cmp` = tgz `systemd/`; ExecStart `/usr/sbin/tailscaled` matches | yes |
| `/etc/systemd/system/tailscale-firstboot.service` | 0644 root:root, 538 B, `cmp` = deploy/tailscale-firstboot.service; it calls `tailscale` (in `/usr/bin`) and reads `/boot/firmware/tailscale-authkey` | yes |
| `/etc/modules-load.d/tailvision-gadget.conf` | 0644 root:root, 259 B, `cmp` = deploy/modules-gadget.conf (`libcomposite`) | yes |
| `/etc/modprobe.d/tailvision-gadget.conf` | 0644 root:root, 401 B, `cmp` = deploy/modprobe-gadget.conf (`blacklist dwc2`) | yes |
| `/etc/systemd/journald.conf.d/tailvision.conf` | dir 0755, file 0644 root:root, 203 B, `cmp` = deploy/journald-persistent.conf | yes |
| `/etc/NetworkManager/dnsmasq-shared.d/tailvision.conf` | dir 0755, file 0644 root:root, 1019 B; `diff` against deploy/dnsmasq-hotspot.conf differs only in `interface-name=tv-imagecheck,wlan0` and `interface-name=tv-imagecheck.local,wlan0`; the 11 probe names equal `web::CAPTIVE_PROBE_HOSTS`; path equals `netmgr::LOCAL_DNS_CONF` | yes |
| `multi-user.target.wants/` links | tailvision.service, tailscaled.service, tailscale-firstboot.service → `/etc/systemd/system/<unit>`, all three targets exist | yes |
| Secrets in the root fs | `grep -rF` for the four fake secrets over the whole root fs: no match. They are only on the boot partition (network-config, tailscale-authkey, hotspot-password) | yes |
| Secret readability after boot | `/etc/fstab`: `PARTUUID=4c032286-01 /boot/firmware vfat defaults 0 2`, no `fmask`/`dmask`/`umask`. vfat then takes the mounting process's umask (0022 for systemd mount units), so files show 0755 root:root: **`tailscale-authkey` (until the first successful `tailscale up` deletes it), `hotspot-password`, the Wi-Fi PSK in `network-config` and the password hash in `user-data` would be readable by every local account** (inferred from fstab and vfat defaults, not observed on a board). The host read-only mount showed 0755 for all of them | **no** (fault 1) |
| `e2fsck -fn` on p2 | exit 0, all 5 passes, `rootfs: 74432/152912 files (0.1% non-contiguous), 473603/612352 blocks` | yes |
| `fsck.vfat -n` on p1 | exit 0, `450 files, 185935/1032408 clusters` | yes |

## Faults
1. The secrets on the FAT boot partition are world-readable after boot (see the table). This
   comes from the base image's fstab, which the script leaves unchanged.
2. No override for the build directory: `build="$root/build"` is fixed. This run needed a git
   worktree to keep the 5.8 GB of images out of the checkout's filesystem. Usability only.
3. The second run overwrites `build/<hostname>.img` in place (`cp` onto the same inode), and
   the trap removes `$out` on failure. So a failed rebuild also deletes the last good image.
   This did not happen here (both runs rc 0). Minor.

Not covered: runtime behaviour (cloud-init on first boot, Wi-Fi, gadget, Tailscale login,
the vfat modes actually applied), since nothing was booted.

## Handoffs
- **deploy/build-image.sh**: boot-partition secrets world-readable (fault 1).
  Evidence: `/etc/fstab` line `vfat defaults`; boot files hold the auth key, hotspot password,
  PSK and password hash. Possible fix: rewrite the `/boot/firmware` line in the image's
  `$rootmnt/etc/fstab` to `defaults,fmask=0077,dmask=0077`. tailvision and
  tailscale-firstboot run as root, so they keep access. Check first that cloud-init and
  raspi-config still work (they run as root too).
  Failing-test sketch (tests/pi_build_image.rs, stubbed rig): seed the fake root fs with
  `etc/fstab` holding the base line `PARTUUID=x-01  /boot/firmware  vfat  defaults  0  2`,
  run with `TAILSCALE_AUTHKEY` set, then
  `assert!(r.read_root("etc/fstab").lines().any(|l| l.contains("/boot/firmware") && l.contains("fmask=0077")))`.
  It fails today because the script never touches fstab.
- **deploy/build-image.sh** (usability): no `BUILD_DIR` (or similar) override for
  `build="$root/build"` (fault 2). Failing-test sketch: `rig.set("BUILD_DIR", other)`, run, and
  assert that `other/tv-x.img` exists and `rig.build()` holds no image. It fails today because
  the image lands in `$root/build`.
- **deploy/build-image.sh** (minor): a failed rebuild deletes the previous good image
  (fault 3). Possible fix: build into `$out.part` and `mv` it to `$out` at the end; the trap
  removes only `.part`. Failing-test sketch: run once ok, then run again with `FAKE_FAIL=resize2fs`;
  assert that the run fails and that `build/tv-x.img` still exists with its first-run content.
  It fails today because the trap does `rm -f "$out"`.

No fault found in src/ or in the deploy/ unit and config files: paths, modes and contents
agree with what tailvision and the units expect. These go to the owner of
deploy/build-image.sh (plan #474 has a build-image.sh item in review). Nothing was changed here.

## Gate note
This item changed no code (only this file). On the workspace at b1dd22d:
`cargo fmt --check` ok, `cargo clippy --all-targets -- -D warnings` ok, `cargo test` ok
(231 unit tests pass, 5 ignored; every integration test binary passes, including
tests/pi_build_image.rs). Both release cross builds ran on this 7.9 GB host:
arm-unknown-linux-musleabihf inside the script (2m46s, cold), and
riscv64gc-unknown-linux-musl separately (2m06s, peak RSS 2.1 GiB). No `-j1` retry was needed.
Clean-up: the read-only loop device detached, the mounts and mount dirs removed, the worktree
removed (its `build/` was moved first to `$TMPDIR/pi-build`, where the images stay). The downloads stay in
`$CONNECTED_DEPS_DIR/tailvision-pi`.
