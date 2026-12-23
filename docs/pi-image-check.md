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

**The image was not booted on a board, and not flashed or written to any device.** It was
built and read back on the host (read-only loop mount, e2fsck -fn). A copy was booted in
qemu-system-arm `-M raspi0` (**emulation only**, see "Emulation only: qemu raspi0 boot"
below). Nothing here says anything about behaviour on a Pi Zero.

Second pass (2026-12-20, item pi-image-qemu): the image was rebuilt on another worker to
settle the probe findings listed under "Findings from the probes". That rebuild ran at main
d9e3bcd, because the workspace starts at the main tip. Since b1dd22d, `deploy/build-image.sh`
gained only the early `WIFI_PSK` format check (`git diff b1dd22d d9e3bcd -- deploy/build-image.sh`:
11 added lines, no change to what is written into the image). Inputs were the same pinned
2026-10-06 trixie armhf image (re-downloaded into `$CONNECTED_DEPS_DIR/tailvision-pi`,
`sha256sum -c` → `OK`) and Tailscale 1.104.1. The IMAGE_ENV was the same throwaway set as
below, with a fresh ed25519 key. Run 1: rc 0 in 10m10s (cold cargo, 7m36s). Run 2 over the
same output: rc 0 in 1m40s. The partition layout and sizes matched the first pass. This
rebuild was not written to any device either.

## Setup
`IMAGE_ENV` = throwaway file in `$TMPDIR` (fake values only):
TV_HOSTNAME=tv-imagecheck, USERNAME=pi, PASSWORD=<throwaway password>, WIFI_COUNTRY=JP,
WIFI_SSID=test-ssid, WIFI_PSK=<fake 18-character PSK>, TAILSCALE_AUTHKEY=<fake `tskey-auth-` string>,
HOTSPOT_PASSWORD=<throwaway password>, SSH_PUBKEY_FILE = a fresh `ssh-keygen -t ed25519 -N ''`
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
| Boot / flash / any board | **not run** (out of scope) | – |
| qemu raspi0 emulation (second pass) | ran, emulation only | reached cloud-init local and network stages, 15-min cap hit (see the emulation section) |

Image: `tv-imagecheck.img`, 3053453312 B. `sfdisk -d`: p1 start 16384 (offset 8388608),
1048576 sectors, type c (FAT32); p2 start 1064960 (offset 545259520), 4898816 sectors, type 83.
The base image's p2 is 4374528 sectors: grown by exactly 524288 sectors = 256 MiB. Ext4 block
count after resize2fs: 612352 × 4 KiB = the whole grown partition. Disk label 0x4c032286
unchanged, so `root=PARTUUID=4c032286-02` in cmdline.txt and the fstab still match.

## Inspection (second-run image, `losetup -r`, mounted `ro` / `ro,noload`)
FAT has no Unix owner or modes; boot rows give the size and content. Root-fs rows: mode, owner, size.

| Item | Found | OK |
|---|---|---|
| boot `user-data` | 759 B. `hostname: tv-imagecheck`, `manage_etc_hosts: true`, `timezone: Asia/Tokyo`; user `pi`, groups incl. sudo, `sudo: ALL=(ALL) NOPASSWD:ALL`, `lock_passwd: false`, `passwd: "$6$<salt>$…"`: `openssl passwd -6 -salt <salt> <throwaway password>` gives the same hash; `ssh_authorized_keys` holds exactly the generated key; `enable_ssh: true`, `ssh_pwauth: false`; runcmd regdom JP + rfkill. Parses with PyYAML | yes |
| boot `network-config` | 285 B. Parses with PyYAML: eth0 dhcp4 optional; `wifis.renderer: NetworkManager`, wlan0 dhcp4, `regulatory-domain: "JP"`, access point `"test-ssid"` with `password: "<the fake PSK>"` (both quoted), optional. Replaces the base image's all-comment file | yes |
| boot `config.txt` | base content kept; ends with `# tailvision: USB gadget mode …` / `[all]` / `dtoverlay=dwc2,dr_mode=peripheral`; `dr_mode=peripheral` occurs exactly once after two runs (the base's own trailing empty `[all]` stays, harmless) | yes |
| boot `cmdline.txt` | one line: `console=serial0,115200 console=tty1 root=PARTUUID=4c032286-02 rootfstype=ext4 fsck.repair=yes rootwait resize cfg80211.ieee80211_regdom=JP`; one regdom. No `modules-load=` is expected: the deploy files use `/etc/modules-load.d` (libcomposite) and blacklist dwc2, which tailvision loads itself (src/gadget.rs) | yes |
| boot `wifi-country` | `JP\n` | yes |
| boot `tailscale-authkey` | the fake `tskey-auth-…` key plus `\n` (read by deploy/tailscale-firstboot.service via `tr -d '[:space:]'`) | yes |
| boot `hotspot-password` | the throwaway hotspot password plus `\n` (src/main.rs trims) | yes |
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

## Findings from the probes (second pass, rebuilt image at d9e3bcd)
The image was read without mounting, except for one read-only vfat mount to see the modes
vfat gives: `sfdisk -d`, mtools on the FAT boot partition
(`mdir/mattrib/mcopy -i tv-imagecheck.img@@8388608`, i.e. sector 16384), and `debugfs` and
`e2fsck` on the ext4 root at `tv-imagecheck.img?offset=545259520` (sector 1064960). The root
was also `rdump`ed to `$TMPDIR/rootx` for `systemd-analyze` and `readelf`. No secret value is
quoted below: secrets are named, or counted with `grep -c`.

1. **cloud-init user-data and `enable_ssh`.** On the host,
   `cloud-init schema -c user-data` (cloud-init 26.1-0ubuntu1~24.04.1, upstream schema) says:
   `Error: Cloud config schema errors: enable_ssh: Additional properties are not allowed
   ('enable_ssh' was unexpected)` / `Invalid user-data`. **user-data is therefore not
   schema-clean against upstream cloud-init.** The image ships Raspberry Pi's cloud-init 25.2
   (`usr/lib/python3/dist-packages/cloud_init-25.2.egg-info`). Its
   `schema-cloud-config-v1.json` defines `cc_ssh.enable_ssh` (`type: boolean`, "Whether to
   enable and start the distribution's SSH service"), and its `cc_ssh.py:256` reads it
   (`util.get_cfg_option_bool(cfg, "enable_ssh", False)`). Validating the same user-data
   against that schema with `jsonschema.Draft4Validator` gives 0 errors. So the key works for
   the cloud-init in this image and fails only against upstream. The emulated first boot's
   `/var/log/cloud-init.log` has no schema warning in the part that was flushed to disk (see
   the emulation section). `network-config`: `cloud-init schema -t network-config` →
   `Valid schema`.
   Boot `ssh` flag: present (`mdir`: `SSH 0 … ssh`, 0 bytes), as expected with
   `SSH_PUBKEY_FILE` set. `user-data` (759 B, holds the SHA-512 password hash) and
   `network-config` (285 B, holds the PSK; `grep -c` = 1) are on FAT, which stores no
   per-file mode (`mattrib`: only `A`). Under the image's fstab (`vfat defaults`, no
   `fmask`), a read-only host mount shows `755 root:root` for both. **They would be readable
   by everyone after boot** (inferred from fstab and vfat defaults, not observed on a board).
   This is fault 1.
2. **`/boot/firmware/tailscale-authkey`**: 25 B, one `tskey-auth-` line, FAT attribute `A`
   only. FAT cannot hold a Unix mode or owner. The host's read-only vfat mount with default
   options shows `755 root:root`, as do `hotspot-password` and `ssh`. With the image's fstab
   line `PARTUUID=4c032286-01  /boot/firmware  vfat  defaults  0  2`, **the auth key can be
   read by every local account** until tailscale-firstboot deletes it. That deletion never
   happened in the emulated boot, because the unit was skipped (fault 5). Fault 1.
3. **CapabilityBoundingSet and dwc2.** The installed `/etc/systemd/system/tailvision.service`
   (0644 root:root) has line 27
   `CapabilityBoundingSet=CAP_NET_BIND_SERVICE CAP_DAC_OVERRIDE CAP_NET_ADMIN`, with no
   `CAP_SYS_MODULE`. Line 26 says "modprobe dwc2 is not needed (modules-load.d loads it at
   boot)". But `/etc/modules-load.d/tailvision-gadget.conf` loads only `libcomposite`,
   `/etc/modprobe.d/tailvision-gadget.conf` says `blacklist dwc2`, and `src/gadget.rs:123`
   runs `modprobe dwc2`. In the image's root, dwc2 is a **module** for both 32-bit kernels:
   `lib/modules/6.18.50+rpt-rpi-v6/kernel/drivers/usb/dwc2/dwc2.ko.xz` (Zero W) and
   `…-rpi-v7/…/dwc2.ko.xz` (Zero 2 W on armhf). `modules.builtin` has no dwc2 for v6 or v7.
   It is built in only for `-rpi-v8` (`kernel/drivers/usb/dwc2/dwc2.ko` in modules.builtin).
   So on v6/v7 the unit's `modprobe dwc2` needs CAP_SYS_MODULE, which the bounding set
   removes. docs/pi-image-qemu-boot.md (emulation, earlier image) shows the resulting
   `could not insert 'dwc2': Operation not permitted`. This boot did not get as far as
   tailvision. Fault 6.
4. **tailscaled.service from the real 1.104.1 tarball**: installed 0644 root:root. Its
   `ExecStart=/usr/sbin/tailscaled --state=… --socket=… --port=${PORT} $FLAGS`,
   `EnvironmentFile=/etc/default/tailscaled`, `Type=notify`, `WantedBy=multi-user.target`.
   `systemd-analyze verify --root=$TMPDIR/rootx --man=no` (host systemd 255.4, the image has
   257) on `tailscaled.service`, `tailscale-firstboot.service` and `tailvision.service`:
   rc 0 for each. The only messages are about base-image units:
   `systemd-timesyncd.service:34: Failed to parse boolean value, ignoring: disconnected` and
   `run-lock.mount: Cannot create mount unit for API file system /run/lock`, both from the
   older host systemd. No message names the three units. `verify` did **not** report the
   tailscale-firstboot ordering cycle that systemd 257 found in emulation (fault 5).
5. **`build/tv-imagecheck.img`**: `stat` → `664 orion:orion 3053453312`, as is the base
   `.img`. The script makes it with `cp --reflink=auto "$base_img" "$out"`
   (deploy/build-image.sh:193) and never `chmod`s it, so the mode is `0666 & ~umask`. This
   worker's umask is 0002, which gives 0664. Under the usual 0022 it would be the expected
   0644. Either way the file is **readable by everyone on the build host while holding
   secrets**: `grep -c -a -F` over the raw image finds the fake auth key, the PSK and the
   hotspot password once each, and the password hash is in user-data. The `build/` directory
   is 0775. Fault 4.
6. **fstab**: the root line in the built image is
   `PARTUUID=4c032286-02  /  ext4  defaults,noatime  0  1`. That is identical to the base
   image's line (debugfs `cat /etc/fstab` on both), so it is **unchanged**. It is
   `defaults,noatime`, not bare `defaults`. The `/boot/firmware` line is also unchanged
   (`vfat defaults`), which is the cause of fault 1. Neither run touches fstab.
7. **ARMv6 binary** `/usr/local/bin/tailvision` (debugfs: mode 0755, uid/gid 0, 7201104 B,
   `cmp`-identical to `$CARGO_TARGET_DIR/arm-unknown-linux-musleabihf/release/tailvision`):
   `file` → `ELF 32-bit LSB executable, ARM, EABI5 version 1 (SYSV), statically linked,
   stripped`. `readelf -A` → `Tag_CPU_arch: v6`, `Tag_FP_arch: VFPv2`,
   `Tag_ABI_VFP_args: VFP registers`. `readelf -lW` has no INTERP and no DYNAMIC segment, and
   `readelf -SW` has no `.symtab` or `.debug*` section. These are the ELF attributes. The
   binary was not run on an ARMv6 CPU here.
8. **Environment note, not a fault:** `qemu-arm` (user mode) is missing on these workers
   (`which qemu-arm` finds nothing), so the binary was not run under user-mode emulation.
   `qemu-system-arm` is not in the task machine image either. For the emulation below,
   Ubuntu's 8.2.2 packages were fetched with `apt-get download` and unpacked into
   `$CONNECTED_DEPS_DIR/qemu`, as docs/pi-image-qemu-boot.md did. Nothing was installed
   system-wide.

Re-checked in the second pass with the same results as the first: config.txt ends with
`[all]` / `dtoverlay=dwc2,dr_mode=peripheral` (after two runs, `grep -c dr_mode=peripheral` = 1).
cmdline.txt holds one `cfg80211.ieee80211_regdom=JP`. `dnsmasq-shared.d/tailvision.conf` has
`interface-name=tv-imagecheck,wlan0` and `interface-name=tv-imagecheck.local,wlan0` plus the
11 probe names. The unit, journald, modprobe and modules files are all 0644 uid/gid 0.
`grep -rF` over the whole extracted root finds none of the fake auth key, PSK or hotspot
password. `e2fsck -fn` on p2 gives rc 0 (`rootfs: 74432/152912 files … 473653/612352 blocks`).
After the second run (same inode), `losetup -a` is empty, the mount count is unchanged
(24 → 24), there are no `tmp.*` dirs and no `.part` files, the worktree's `git status` is
clean, and neither run's log contains any of the fake secrets.

## Emulation only: qemu raspi0 boot
**This is emulation, not a board. A boot under qemu proves nothing about a Pi Zero W /
Zero 2 W.** TCG timings, missing devices and the changes listed here make it a check of the
image's files and first-boot ordering only.

- qemu: `QEMU emulator version 8.2.2 (Debian 1:8.2.2+ds-0ubuntu1.20)` from
  `$CONNECTED_DEPS_DIR/qemu` (see finding 8), machines `raspi0`, `raspi1ap` and `raspi2b`
  available. `raspi0` was used. There is no raspi3 model for the Zero 2 W.
- Work files are in `$TMPDIR/qemu`. `sd.img` is a copy of `build/tv-imagecheck.img`, padded
  to 4 GiB (`truncate -s 4G`, because qemu's SD model needs a power of two). `kernel.img`,
  `initramfs` and `bcm2708-rpi-zero-w.dtb` were taken from the copy's boot partition with
  mcopy.
- Emulation-only changes, the same as in docs/pi-image-qemu-boot.md: the DTB's
  `/soc/watchdog@7e100000` reduced to its `pm` reg (`fdtput … reg 2114977792 276`,
  `reg-names pm`), `/soc/serial@7e201000/bluetooth` set to `disabled`, and `-append` given
  by hand: the image's cmdline.txt with `console=serial0` replaced by `console=ttyAMA1,115200`,
  plus `dwc_otg.fiq_enable=0 dwc_otg.fiq_fsm_enable=0 initcall_blacklist=bcm2835_wdt_driver_init`.
  No NIC was attached.
- Command: `timeout 900 qemu-system-arm -M raspi0 -kernel kernel.img -initrd initramfs -dtb
  zero-w.dtb -drive file=sd.img,format=raw,if=sd -append "…" -serial stdio -serial null
  -display none -no-reboot -monitor none`, with the serial output to `serial.log`.
- Result: **timed out at the 15-minute cap** (`qemu-system-arm: terminating on signal 15 …
  (timeout)`, `qemu_rc=124`). There was no login prompt yet.

How far it got (serial log excerpts, ANSI codes and spinner lines removed):

```
[    0.000000] Linux version 6.18.50+rpt-rpi-v6 (serge@raspberrypi.com) ...
[    0.000000] OF: fdt: Machine model: Raspberry Pi Zero W
[    5.697366] Run /init as init process
Begin: Running /scripts/local-premount ... Begin: Resizing root partition... ...
[   16.168201] mmc1: Failed to initialize a non-removable card        (no Wi-Fi chip in qemu)
Success: Disk ID set to f0dfde7d (was 4c032286)
Welcome to Raspbian GNU/Linux 13 (trixie)!
[  119.939687] systemd[1]: multi-user.target: Found ordering cycle on tailscale-firstboot.service/start
[  119.949086] systemd[1]: multi-user.target: Found dependency on cloud-init.target/start
[  119.954801] systemd[1]: multi-user.target: Found dependency on cloud-final.service/start
[  119.959273] systemd[1]: multi-user.target: Found dependency on multi-user.target/start
[  119.967055] systemd[1]: multi-user.target: Job tailscale-firstboot.service/start deleted to break ordering cycle starting with multi-user.target/start
[ SKIP ] Ordering cycle found, skipping tailscale-firstboot.service
[  149.488835] EXT4-fs (mmcblk0p2): resizing filesystem from 612352 to 915456 blocks
[  OK  ] Reached target local-fs.target - Local File Systems.
         Starting cloud-init-main.service - Cloud-init: Single Process...
[  OK  ] Reached target first-boot-complete.target - First Boot Complete.
[  OK  ] Finished cloud-init-local.service …-init: Local Stage (pre-network).
[  614.992623] sh[544]: Completed socket interaction for boot stage local
[  OK  ] Finished cloud-init-network.service - Cloud-init: Network Stage.
[  625.787706] sh[1671]: Completed socket interaction for boot stage network
[  OK  ] Reached target cloud-config.target - Cloud-config availability.
         Starting systemd-logind.service - User Login Management...
(... avahi-daemon 0.8 starting up; logind job still running at "9min 10s" when the cap hit)
```

So it reached the kernel, the initramfs (root partition resize, new disk ID), systemd, and
**the cloud-init first-boot local and network stages**. It did not reach cloud-config/final,
NetworkManager, tailscaled or tailvision within 15 minutes. Unlike in
docs/pi-image-qemu-boot.md, the disk-ID change did not trigger a reset here, because the
watchdog driver was blacklisted from the first boot on.

Read back from the stopped `sd.img` with debugfs (the journal was not replayed, so the
newest writes may be missing):
- `/var/log/cloud-init.log`: NoCloud found `/boot/firmware/network-config` (285 B), validated
  network-config "with netplan API", ran `set_hostname` (`Setting the hostname to raspberrypi
  (tv-imagecheck)`), and `/etc/hostname` = `tv-imagecheck`. The flushed part (to the
  init-network stage) holds no `WARNING`, no `enable_ssh` and no schema error.
- `/etc/netplan/50-cloud-init.yaml` is 0600 uid 0, and `/var/lib/cloud/instances/nocloud/network-config.json`
  is 0600. Both hold the PSK, which is expected and not world-readable.
  `/etc/NetworkManager/system-connections` is still empty (NetworkManager had not started).
- **The PSK is also in `/var/log/cloud-init.log`** (mode 0640, uid 0, gid 4 = adm), in the
  `stages.py[INFO]: Applying network configuration from ds …` line, which logs the whole
  network config including `password`. user-data puts `pi` in `adm`. Fault 7.
  `obj.pkl` (0400) holds it too, which is root-only and fine.
- The fake auth key, the hotspot password and the password hash appear nowhere in
  `/var/log`, `/var/lib/cloud`, `/etc/netplan` or `system-connections`.
- The tailscale-firstboot ordering cycle (fault 5) was seen again with this image. Here
  systemd dropped tailscale-firstboot, so the auth key would stay on FAT for that boot.

Not reached in emulation, so not settled: tailvision's `modprobe dwc2` under the bounding set
(fault 6, seen in docs/pi-image-qemu-boot.md on an earlier image), and whether tailscale-firstboot
puts the key on argv (not applicable here, because the unit never started). Wi-Fi, the
gadget, the camera and Tailscale cannot be emulated at all.

## Faults
1. The secrets on the FAT boot partition are world-readable after boot (see the table). This
   comes from the base image's fstab, which the script leaves unchanged.
2. No override for the build directory: `build="$root/build"` is fixed. This run needed a git
   worktree to keep the 5.8 GB of images out of the checkout's filesystem. Usability only.
3. The second run overwrites `build/<hostname>.img` in place (`cp` onto the same inode), and
   the trap removes `$out` on failure. So a failed rebuild also deletes the last good image.
   This did not happen here (both runs rc 0). Minor.
4. The output image `build/<hostname>.img` gets a mode of `0666 & ~umask` (0664 on the
   second-pass worker, 0644 under umask 022). Either way everyone on the build host can read
   it, and it holds the auth key, PSK, hotspot password and password hash (finding 5).
5. tailscale-firstboot.service forms an ordering cycle with cloud-init.target /
   cloud-final.service. systemd dropped the unit's start job in the emulated first boot
   (emulation section; also docs/pi-image-qemu-boot.md fault 1).
6. tailvision.service's CapabilityBoundingSet lacks CAP_SYS_MODULE. dwc2 is a module in the
   image's v6 and v7 kernels and is blacklisted, so `src/gadget.rs`'s `modprobe dwc2` needs
   that capability (finding 3; EPERM seen in emulation in docs/pi-image-qemu-boot.md fault 2).
7. The PSK is copied into `/var/log/cloud-init.log` (0640 root:adm), and the image's user
   `pi` is in `adm`. Seen in emulation only (emulation section). Minor, because `pi` also has
   passwordless sudo.
8. user-data uses `enable_ssh`, which upstream cloud-init's schema rejects (finding 1). The
   image's own Raspberry Pi cloud-init 25.2 accepts it, so for this image it is a
   validation and portability issue, not a broken setting. Minor.

Not covered: runtime behaviour on a board (Wi-Fi, gadget, Tailscale login, the vfat modes
actually applied). The emulated boot covers only the kernel, the initramfs, systemd and
cloud-init's local and network stages.

## Handoffs
**Status 2026-12-23 (plan #565, item qemu-verify): all eight faults are fixed at main d7450d8.**
This was checked on the host (stubbed tests in tests/pi_build_image.rs and static unit tests,
plus an image built from d7450d8 and read back) and **in emulation** (two qemu raspi0 boots
of that image, docs/pi-image-qemu-boot.md section 7). It was **not** checked on a Pi Zero W /
Zero 2 W; the farm has none.

| Fault | Fixed by | Seen at d7450d8 (host / emulation) |
|---|---|---|
| 1 boot-partition secrets world-readable | 92fa2a9 | Image fstab: `defaults,fmask=0077,dmask=0077`. Live mount has `fmask=0077,dmask=0077`, and `pi` gets Permission denied on `/boot/firmware` and its files |
| 2 no BUILD_DIR override | 2e0f642 | Built with `BUILD_DIR=$TMPDIR/qv/build`; image and downloads landed there |
| 3 failed rebuild deletes the good image | 2e0f642 | The script builds `$out.part` and renames it at the end. No `.part` left after the run (the failure path is covered by the stubbed test, not re-run here) |
| 4 output image readable by all | 92fa2a9 | `tv-qemu.img` is 0600 under umask 0002 |
| 5 tailscale-firstboot ordering cycle | b66feda | No `ordering cycle` in the journal of either boot. The unit started after cloud-config.service and before multi-user.target; it ran and retried with the fake key |
| 6 CAP_SYS_MODULE missing | 0cabf8e | `CapBnd` 0x11402. tailvision's `modprobe dwc2` loaded dwc2 in both boots, with no EPERM |
| 7 PSK readable via `adm` | de4f209 (adm left out) | `pi` is not in `adm`, and `/var/log/cloud-init.log` (0640 root:adm) is Permission denied for `pi`. The PSK is still logged in that file (readable by root and `adm` only) |
| 8 `enable_ssh` fails the schema | de4f209 (key dropped; sshd via the boot `ssh` flag) | The image's own `cloud-init schema --system`: `Valid schema user-data`. `ssh.service` active, test key login works |

docs/pi-image-qemu-boot.md fault 3 (dwc2 loaded by the initramfs despite the blacklist):
**fixed by 3ade68b** (`modprobe.blacklist=dwc2` on cmdline.txt). With the peripheral DTB, dwc2 no
longer appears before systemd; tailvision loads it later. `deploy/install.sh` was **not
changed** by plan #565 and may still lack the kernel parameter on units installed that way.
That is unchecked and open for its owner.

The original handoff text follows for the record.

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
- **deploy/build-image.sh**: the output image can be read by everyone and holds secrets
  (fault 4). Possible fix: `umask 077` before `cp`, or `chmod 600 "$out"` straight after it.
  Failing-test sketch (tests/pi_build_image.rs, stubbed rig): run with
  `TAILSCALE_AUTHKEY` set under `umask 022`, then
  `assert_eq!(fs::metadata(rig.build().join("tv-x.img")).unwrap().permissions().mode() & 0o077, 0)`.
  It fails today because the file is 0644 (0664 under umask 002).
- **deploy/tailscale-firstboot.service**: ordering cycle with cloud-init.target (fault 5).
  Evidence: the emulation log above (`Job tailscale-firstboot.service/start deleted to break
  ordering cycle`). Failing-test sketch (static, tests/): parse the unit, and assert that it
  is not both `WantedBy=multi-user.target` and `After=` `cloud-init.target` or
  `cloud-final.service` (trixie's cloud-init orders both `After=multi-user.target`). The full
  sketch is in docs/pi-image-qemu-boot.md fault 1. It fails today.
- **deploy/tailvision.service** (with deploy/modprobe-gadget.conf and src/gadget.rs): the
  bounding set lacks CAP_SYS_MODULE while dwc2 is a blacklisted module (fault 6). Evidence:
  finding 3. Failing-test sketch (static, tests/): if `deploy/modprobe-gadget.conf` contains
  `blacklist dwc2`, then
  `assert!(caps_of("deploy/tailvision.service").contains("CAP_SYS_MODULE"))`. It fails today.
  The alternative fix (load dwc2 elsewhere and drop the comment's claim) would need the test
  changed to match. docs/pi-image-qemu-boot.md fault 3 (dwc2 loaded by the initramfs despite
  the blacklist) is related, and was not re-checked here.
- **deploy/build-image.sh** (minor): the PSK ends up in `/var/log/cloud-init.log`, which
  group `adm` (and so `pi`) can read (fault 7, emulation only). Possible fixes: leave `adm`
  out of the user's groups, or keep the PSK out of network-config (for example by writing the
  NetworkManager keyfile with mode 0600 directly into the root fs). Failing-test sketch (needs
  an emulated first boot, `#[ignore]`): boot the image as in the emulation section until
  `cloud-init-network.service` has finished, then
  `! debugfs -R 'cat /var/log/cloud-init.log' sd.img?offset=545259520 | grep -qF "$WIFI_PSK"`.
  A cheaper static check of the group half: assert that user-data's `groups:` line has no
  `adm`. It fails today.
- **deploy/build-image.sh** (minor): `enable_ssh` fails upstream cloud-init's schema
  (fault 8). Do not just drop the key: the image's cloud-init reads it in `cc_ssh.py` to
  enable sshd. The boot `ssh` flag file is also written. Failing-test sketch: render
  user-data in the stubbed rig, then `cloud-init schema -c user-data` (skipped when
  cloud-init is not installed) must exit 0. It fails today on any upstream cloud-init. If the
  key is kept on purpose, the test should instead validate against the image's own
  `schema-cloud-config-v1.json`, which passes, and the doc should say so.

Not faults: `tailscaled.service` from the 1.104.1 tarball (verify clean apart from base-image
units, finding 4). The root fstab line is unchanged (finding 6). The binary is ARMv6, static
and stripped (finding 7). qemu-arm is missing (finding 8, an environment note). The emulation
changes (watchdog, ASB, Bluetooth, FIQ) come from qemu's raspi0 model.

These go to the owners named above (plan #474 has a build-image.sh item in review). Nothing
under src/ or deploy/ was changed here.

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

Second pass: only this file changed. Gate not re-run, because no code changed. The worktree
at d9e3bcd, its `build/`, the extracted root, the emulation copy and its logs all stayed in
`$TMPDIR` and were removed with it. No qemu process was left, `losetup -a` was empty and
nothing was mounted. The downloads and the unpacked qemu stay in `$CONNECTED_DEPS_DIR`.
