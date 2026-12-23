# Pi Zero SD image under qemu (emulation only)

**Every result in this file is EMULATION, not a board.** The SD image was
built with `deploy/build-image.sh` exactly as README.md "Making the SD card
image" documents, and was then booted under `qemu-system-arm -M raspi0`
on an x86_64 host (TCG, no KVM for ARM). Nothing here was run on a real
Raspberry Pi Zero W / Zero 2 W. Where a result implies something about a real
board, it is marked *inferred*. These are unverified hypotheses for a board run.

Run on 2026-12-15, at main b1dd22d.

## Versions

| What | Version |
|---|---|
| tailvision | main b1dd22d, `cargo build --release --target arm-unknown-linux-musleabihf` run by build-image.sh (ELF 32-bit ARM EABI5, static, sha256 `5cf32248…c5e3`) |
| Base image | `2026-10-06-raspios-trixie-armhf-lite.img.xz` (BASE_IMAGE_URL default), sha256 `2c302771f34c67a0b7ae7aa2e0dcdd3eac660504be59193c011ba79d412e1632` (matches the `.sha256` published next to it) |
| Guest kernel | `6.18.50+rpt-rpi-v6` (the image's `kernel.img`, ARMv6) |
| Guest userland | Raspbian 13 (trixie), systemd 257.9-1~deb13u1+rpi1, cloud-init 25.2-1~bpo13+1+rpt20 |
| Tailscale | 1.104.1 (TAILSCALE_VERSION default, `tailscale_1.104.1_arm.tgz`) |
| qemu | 8.2.2 (Ubuntu 24.04 `qemu-system-arm` 1:8.2.2+ds-0ubuntu1.20) |
| Host | Ubuntu 24.04.5 x86_64, 8 cores |

The host image had no qemu-system-arm. The Ubuntu packages (`qemu-system-arm`,
`-common`, `-data` and their libraries, plus `device-tree-compiler` for
fdtget/fdtput) were fetched with `apt-get download` and unpacked with
`dpkg-deb -x` into `$CONNECTED_DEPS_DIR/qemu` and `$CONNECTED_DEPS_DIR/dtc`.
Nothing was installed system-wide; qemu ran with `LD_LIBRARY_PATH` pointing
there.

## 1. Building the image

```bash
# throwaway settings, kept outside the repository ($TMPDIR/image.env)
TV_HOSTNAME=tv-qemu
USERNAME=pi
PASSWORD=<throwaway>          # so the serial console accepts a login
WIFI_SSID=
TAILSCALE_AUTHKEY=tskey-auth-FAKE-qemu-not-real   # not a real key

# base image fetched once into the dependency cache, checksum verified
# against $BASE_IMAGE_URL.sha256, then symlinked to where the script looks
ln -s "$CONNECTED_DEPS_DIR/raspios/2026-10-06-raspios-trixie-armhf-lite.img.xz" build/

IMAGE_ENV=$TMPDIR/image.env deploy/build-image.sh </dev/null
```

Result: **rc=0 in 3 min 40 s.** About 3 min of that was the first cargo build.
The script's steps, in order:

```
>> extracting 2026-10-06-raspios-trixie-armhf-lite.img.xz
>> downloading tailscale 1.104.1
>> building tailvision for ARMv6
>> copying base image to build/tv-qemu.img
>> growing root partition by 256 MB
>> writing cloud-init user-data / network-config
>> installing tailvision and tailscale into the root filesystem
image ready: build/tv-qemu.img
no Wi-Fi configured: about two minutes after power-on, join the Wi-Fi "tv-qemu-setup" (password: tailvision-setup) and open http://tv-qemu.local/
```

With stdin not a terminal, the script asked nothing, as documented. The
output, `build/tv-qemu.img`, is 3 053 453 312 bytes: p1 FAT32 512 MiB, p2 ext4
2392 MiB. On p1 it wrote `user-data`, `network-config`, `tailscale-authkey`,
`wifi-country` and `dtoverlay=dwc2,dr_mode=peripheral` in config.txt, and
cmdline.txt got `cfg80211.ieee80211_regdom=JP`. No loop device was left
behind. Neither build/ nor the image is committed.

## 2. How it was booted (emulation set-up)

The SD copy was padded to 4 GiB, because qemu's SD card model needs a
power-of-two size. Kernel, initramfs and DTB come from the image's boot
partition.

```bash
qemu-system-arm -M raspi0 \
  -kernel kernel.img -initrd initramfs -dtb <zero-w dtb, see below> \
  -drive file=sd.img,format=raw,if=sd \
  -append "console=tty1 console=ttyAMA1,115200 root=PARTUUID=728e91e8-02 rootfstype=ext4 \
           fsck.repair=yes rootwait cfg80211.ieee80211_regdom=JP \
           dwc_otg.fiq_enable=0 dwc_otg.fiq_fsm_enable=0 initcall_blacklist=bcm2835_wdt_driver_init" \
  -serial chardev:<pl011 socket> -serial chardev:<aux socket> \
  -device usb-net,netdev=n0 -netdev user,id=n0,hostfwd=tcp:127.0.0.1:18080-:80 \
  -display none -no-reboot
```

`raspi0` boots the image's own ARMv6 kernel, so no `-M virt` fallback was
needed. These emulation-only deviations from what the Pi firmware would do
were needed, and each was tried and found necessary:

| Deviation | Why |
|---|---|
| DTB `bcm2708-rpi-zero-w.dtb` with `/soc/watchdog@7e100000` reduced to its `pm` reg, dropping `asb` | With the ASB range present the kernel oopses in `bcm2835_power_probe` (`Internal error: : 8`). qemu 8.2 does not model the ASB block. |
| DTB: `/soc/serial@7e201000/bluetooth` disabled | On a Zero W the PL011 belongs to Bluetooth (serdev) and `serial0` is the mini UART. qemu's mini UART fails to register (`bcm2835-aux-uart … unable to register 8250 port`), so the PL011 is freed for the console. It shows up as `ttyAMA1`, its `serial1` alias. |
| `console=serial0` replaced by `console=ttyAMA1`, listed last | The firmware normally rewrites `serial0`. Listing it last makes `/dev/console` (initramfs output) appear on serial. |
| `dwc_otg.fiq_enable=0 dwc_otg.fiq_fsm_enable=0` | With the FIQ on, boot hangs once a qemu USB device is attached. |
| `initcall_blacklist=bcm2835_wdt_driver_init` | The initramfs step `scripts/init-top/rpi_wd` ("Disarming watchdog…", a magic close on `/dev/watchdog0`) resets the qemu machine, so the guest reboot-looped (64 boots in 15 min). `watchdog_disarm=0` only moved the reset to early systemd. Side effect: without the PM/watchdog driver the guest cannot reset or power off. `systemctl reboot` ends in "Reboot failed -- System halted", and poweroff ends in "Attempted to kill init!". qemu was then stopped from the host. |
| `-append` given by hand, `resize` dropped, PARTUUID updated after the first boot | qemu does not read cmdline.txt. The initramfs removed `resize` from cmdline.txt and set the disk ID to 728e91e8 (fstab/cmdline.txt updated), and the next boot was started with what cmdline.txt then said. |
| Disk ID rewritten on the host once (`sfdisk --disk-id sd.img 0x728e91e8`) | The boot attempt that changed the disk ID was cut short by the watchdog reset above. cmdline.txt and fstab already named 728e91e8, but the MBR still said 4c032286. The next boot waited for `/dev/disk/by-partuuid/728e91e8-01` and went to emergency mode. Setting the ID the initramfs had reported ("Success: Disk ID set to 728e91e8") made the disk consistent again. This is put down to the emulation's hard reset, not to the image. |
| Boot 1: DTB without the dwc2 overlay (`dwc_otg` host) plus `usb-net` | qemu's raspi machines have no other NIC. The only way to put the guest on a network is a USB Ethernet device on the host-mode controller. This boot tests the HTTP surface. |
| Boot 2: DTB with the image's `dtoverlay=dwc2,dr_mode=peripheral` applied by hand (fdtput: `compatible="brcm,bcm2835-usb"`, `dr_mode="peripheral"`, the overlay's FIFO sizes), no network | This matches what the firmware hands a real unit, for the gadget path. fdtoverlay would not take the RPi overlay (`FDT_ERR_NOTFOUND` on its `__overrides__`). |

The first boot was the image's real first boot (cloud-init, initramfs
resize). Under TCG an emulated ARM1176 is far slower than a Zero W, so the
times below are emulation times only.

## 3. Results (all emulation)

| Check | Result (emulation) |
|---|---|
| Kernel / initramfs / systemd come up on raspi0 | Yes, with the deviations above. Login prompt `tv-qemu login:`. Boot 1: `Startup finished in 21.5s (kernel) + 6min 57.9s (userspace)`, `systemctl is-system-running` = `running`, `systemctl list-units --failed` = 0 units |
| cloud-init applies the image's settings | Yes: hostname `tv-qemu`, user `pi` with the throwaway password (serial login works), `rfkill`/`raspi-config` runcmd ran |
| initramfs resize | Yes: p2 grown to 3.5 GiB, `resize` removed from cmdline.txt, disk ID changed (see section 2) |
| **tailvision.service** | **active (running)** in both boots, `NRestarts=0`. Boot 1 RSS 6.2 MB (cgroup memory 30.7 MB, peak 32.2 MB). Boot 2 RSS 4.5 MB |
| **tailscale-firstboot.service** | **Boot 1: never started.** systemd found an ordering cycle and deleted its start job, leaving it `inactive (dead)`, with `/boot/firmware/tailscale-authkey` left in place. **Boot 2:** the same cycle was broken the other way (systemd deleted `cloud-init.target/start`), the unit ran, and `tailscale up` sat in `activating` with the fake key and no network. See fault 1 |
| tailscaled.service | active (running), `Status: "Needs login: "`. Boot 1 log uploads failed with `TLS handshake timeout` (no route to the internet from the slirp network for that) |
| Ordering, live | tailvision: `After=… NetworkManager.service tailscaled.service`, `WantedBy=multi-user.target`. `systemd-analyze critical-chain tailvision.service`: `tailvision @6min35.8s` ← `tailscaled @6min20.5s +15.2s` ← `NetworkManager @4min18.9s +2min0.4s` ← dbus ← basic.target ← … ← `cloud-init-network` ← `cloud-init-local` (+1min32.8s) ← `cloud-init-main` ← `boot-firmware.mount`. multi-user.target was reached right after tailvision (`@6min35.9s`). tailvision does not wait for network-online or cloud-init.target, as its unit comment intends |
| journald-persistent.conf | **Takes effect.** `systemd-analyze cat-config systemd/journald.conf` shows RPi OS's `/usr/lib/systemd/journald.conf.d/40-rpi-volatile-storage.conf` (`Storage=volatile`) overridden by `/etc/systemd/journald.conf.d/tailvision.conf` (`Storage=persistent`, `SystemMaxUse=64M`). `/var/log/journal/<machine-id>` exists, journald logs "System Journal (/var/log/journal/…) is 8M, max 64M", and after the reboot `journalctl --list-boots` lists **2 boots** (-1 and 0), with boot -1's tailvision log readable from boot 0 |
| libcomposite (modules-load.d) | Loaded: `systemd-modules-load: Inserted module 'libcomposite'` |
| dwc2, boot 1 (host DTB) | Not loaded at boot. tailvision's own `modprobe dwc2` failed: `WARN tailvision::gadget: modprobe dwc2: modprobe: ERROR: could not insert 'dwc2': Operation not permitted`, then `INFO tailvision: no USB device controller: gadget mode off (touch/keyboard unavailable)`. The EPERM comes from the unit's capability bounding set, not from the emulator (fault 2) |
| dwc2, boot 2 (image's peripheral DTB) | **Loaded by the initramfs** at 9.4 s kernel time, before systemd and despite `blacklist dwc2` (fault 3). In qemu it then says `dwc2 20980000.usb: Configuration mismatch. dr_mode forced to host`, because qemu's DWC2 model is host-only. `/sys/class/udc` stays empty, and tailvision logs `no USB device controller: gadget mode off`. This is the expected "no UDC" failure in emulation. Because dwc2 was already loaded, tailvision did not run modprobe this time |
| tailvision startup log (boot 1) | `generated a new access key; read it on the setup page` → `camera backend=V4l2` → modprobe dwc2 EPERM (above) → `no USB device controller: gadget mode off` → `listening bind=[::]:80 device=/dev/video0 state=/var/lib/tailvision` → `wifi country set via raspi-config country="JP"` → `status LED enabled`. From unit start to listening took 20 s (boot 1) and 21 s (boot 2) under TCG |
| Access key storage | `/var/lib/tailvision/config.json` (`mcp_key`, 48 characters), mode 600 |
| HTTP in the guest, loopback | `GET http://127.0.0.1/` → **403** "The setup page is reachable from the setup hotspot and from the tailnet only." Also 403 for `http://[::1]/`, `http://10.0.2.15/` and `/api/state`. `/shot.jpg` → 401 |
| `/mcp` in the guest | no Authorization → **401** with `WWW-Authenticate: Bearer`. `Bearer wrong-key` → **401**. The right key → **200** `text/event-stream`, `serverInfo.name="tailvision"`, protocol 2025-06-18, `Mcp-Session-Id` set |
| HTTP from the host through the hostfwd (127.0.0.1:18080 → guest :80; the guest sees the peer 10.0.2.2) | `/` 403, `/api/state` 403, `/shot.jpg` 401, `/mcp` without a key 401, with a wrong key 401. The right key: initialize 200, `notifications/initialized` 202, `tools/list` 200 listing `calibrate_camera capture_debug list_formats press_key swipe take_screenshot tap type_text`. A request without a session id → 400 |
| Camera-missing paths | `list_formats` and `take_screenshot` → JSON-RPC error -32603 `open /dev/video0: No such file or directory (os error 2)` within 0.06 s. `tap` → -32603 `USB gadget is not active: the unit's USB port must be in peripheral mode and plugged into the device under test` |
| Status file `/boot/firmware/tailvision-status.txt` | Written. Boot 1: `hostname: tv-qemu`, `wifi: missing -`, `online: true`, `tailscale: NeedsLogin -`. Boot 2 (no network): `online: false` |
| Hotspot | Not exercised: no `wlan0` (see below). tailvision reports `wifi: missing`, raises no hotspot and keeps running |
| Shutdown | `systemctl reboot` and poweroff stopped units in order, but `Failed to remount '/' read-only: Device or resource busy` and `Could not detach loopback /dev/loop0` (RPi OS's `rpi-setup-loop@var-swap`). The final reset/power-off failed because of the watchdog-driver deviation |

## 4. What could not be emulated

- **Wi-Fi and the setup hotspot.** qemu has no model of the Zero W's
  CYW43438 on SDIO (`mmc1: Failed to initialize a non-removable card`), so
  there is no `wlan0`, no `tv-qemu-setup` hotspot, no `nmcli` Wi-Fi
  connection and no `10.42.0.0/24` hotspot client classification. The
  hotspot branch of the setup page (200 for a hotspot client) could not be
  reached.
- **The USB gadget.** qemu's DWC2 model is host-only, so `dr_mode=peripheral`
  is forced back to host and no UDC exists. Binding the gadget, HID touch and
  keyboard, `usb-console` and `usb-ethernet` all stayed untested.
- **Camera.** There is no CSI or UVC camera, so only the camera-missing error
  paths were seen. `rpicam-still` was not exercised.
- **Tailnet.** No real auth key, so `tailscale up` and the tailnet-peer
  classification (100.64.0.0/10) were not exercised.
- **Reset and power-off, watchdog, ASB/power domains, the firmware's
  cmdline and DT handling**: replaced as listed in section 2.
- **Timing.** TCG times say nothing about a Zero W.

## 5. Faults found (handoffs, no code changed)

### Fault 1: tailscale-firstboot.service forms an ordering cycle with cloud-init.target

*Status (2026-12-23):* fixed by b66feda, confirmed in emulation at d7450d8 (section 7). Not checked on a Pi Zero.

*Lives in:* `deploy/tailscale-firstboot.service` (installed by `deploy/build-image.sh`).

*Seen in emulation, both boots:*

```
multi-user.target: Found ordering cycle on tailscale-firstboot.service/start
multi-user.target: Found dependency on cloud-init.target/start
multi-user.target: Found dependency on multi-user.target/start
multi-user.target: Job tailscale-firstboot.service/start deleted to break ordering cycle starting with multi-user.target/start
```

In boot 2 systemd broke the same cycle the other way: it deleted
`cloud-init.target/start`, through `cloud-final.service`.

*Why:* the unit has `After=… cloud-init.target` and is
`WantedBy=multi-user.target`, so multi-user.target is implicitly ordered
after it. Trixie's cloud-init 25.2 ships `cloud-init.target` with
`After=multi-user.target`, and `cloud-final.service` with
`After=multi-user.target` too. That makes tailscale-firstboot → cloud-init.target →
multi-user.target → tailscale-firstboot. Which job systemd drops is not
fixed. When it drops tailscale-firstboot (boot 1, the first boot), an image
built with `TAILSCALE_AUTHKEY` does not join the tailnet on first boot, and
the key stays on the FAT partition. When it drops cloud-init.target,
cloud-init's target is skipped for that boot.

*Inferred for a board:* the same units are installed on a real card, so the
same cycle should appear there. The fix is not decided here. Two candidates:
order after `cloud-config.service`/`cloud-init-network.service` instead of
`cloud-init.target`, or install the unit into `cloud-init.target.wants`
instead of multi-user.target.

*Failing-test sketch* (static, no systemd needed; e.g. in `tests/`):

```rust
#[test]
fn tailscale_firstboot_does_not_order_after_a_target_that_follows_multi_user() {
    let unit = std::fs::read_to_string("deploy/tailscale-firstboot.service").unwrap();
    let wanted_by_multi_user = unit.lines().any(|l| l.trim() == "WantedBy=multi-user.target");
    let after: Vec<&str> = unit.lines()
        .filter_map(|l| l.trim().strip_prefix("After="))
        .flat_map(str::split_whitespace).collect();
    // cloud-init.target (and cloud-final.service) are After=multi-user.target
    // in Debian trixie's cloud-init 25.x: ordering after them while being
    // pulled in by multi-user.target is a cycle.
    assert!(!(wanted_by_multi_user
        && after.iter().any(|u| *u == "cloud-init.target" || *u == "cloud-final.service")),
        "ordering cycle: {after:?} with WantedBy=multi-user.target");
}
```

A live variant runs `systemd-analyze verify` on the image's root, or checks
that `journalctl -b | grep 'ordering cycle'` is empty on a booted image.

### Fault 2: tailvision.service cannot `modprobe dwc2`, but gadget.rs depends on it

*Status (2026-12-23):* fixed by 0cabf8e, confirmed in emulation at d7450d8 (section 7). Not checked on a Pi Zero.

*Lives in:* `deploy/tailvision.service` (`CapabilityBoundingSet=CAP_NET_BIND_SERVICE
CAP_DAC_OVERRIDE CAP_NET_ADMIN`, and the comment "modprobe dwc2 is not needed
(modules-load.d loads it at boot)"), together with `deploy/modprobe-gadget.conf`
/ `deploy/modules-gadget.conf` and `src/gadget.rs` `load_udc()`.

*Seen in emulation (boot 1):* `modprobe dwc2: modprobe: ERROR: could not insert 'dwc2': Operation not permitted`.
The process's `CapBnd` is `0x1402` = cap_dac_override, cap_net_bind_service,
cap_net_admin. Reproduced in the guest: `systemd-run --wait -p
"CapabilityBoundingSet=CAP_NET_BIND_SERVICE CAP_DAC_OVERRIDE CAP_NET_ADMIN" modprobe dwc2`
gives the same EPERM (rc 1), while `systemd-run --wait modprobe dwc2`
succeeds (rc 0, `dwc2` in lsmod).

*Why:* modules-load.d loads only `libcomposite`. modprobe.d blacklists dwc2
on purpose, and gadget.rs's module comment and `load_udc()` rely on tailvision
loading dwc2 itself. That needs CAP_SYS_MODULE, which the bounding set
leaves out. The unit's comment contradicts the two deploy files.

*Inferred for a board:* on the current image this is masked by fault 3,
because dwc2 is already loaded from the initramfs, so `udc_name()` returns
before the modprobe. Once fault 3 is fixed, or once a kernel update rebuilds
the initramfs with `/etc/modprobe.d` inside, a real unit would hit this EPERM
and run with the gadget off.

*Failing-test sketch:*

```rust
#[test]
fn service_may_load_dwc2_when_the_blacklist_leaves_it_to_tailvision() {
    let blacklist = std::fs::read_to_string("deploy/modprobe-gadget.conf").unwrap();
    let unit = std::fs::read_to_string("deploy/tailvision.service").unwrap();
    let caps: Vec<&str> = unit.lines()
        .filter_map(|l| l.trim().strip_prefix("CapabilityBoundingSet="))
        .flat_map(str::split_whitespace).collect();
    if blacklist.lines().any(|l| l.trim() == "blacklist dwc2") {
        assert!(caps.contains(&"CAP_SYS_MODULE"),
            "gadget::load_udc runs `modprobe dwc2`, which needs CAP_SYS_MODULE; bounding set is {caps:?}");
    }
}
```

The alternative fix, loading dwc2 some other way (for example a separate
oneshot unit ordered before tailvision with the gadget timing kept), would
need the test changed to match.

### Fault 3: the dwc2 blacklist never reaches the initramfs, so dwc2 loads at boot anyway

*Status (2026-12-23):* fixed by 3ade68b, confirmed in emulation at d7450d8 (section 7). Not checked on a Pi Zero.

*Lives in:* `deploy/build-image.sh`, which installs
`/etc/modprobe.d/tailvision-gadget.conf` into the root filesystem but leaves
the base image's `/boot/firmware/initramfs` untouched. The same likely applies
to `deploy/install.sh` (not checked here).

*Seen in emulation (boot 2, with the image's `dwc2,dr_mode=peripheral` DT):*
`dwc2 20980000.usb: …` at 9.4 s kernel time. That is after
`Run /init` (3.4 s) and well before systemd (21.9 s), so the initramfs's udev
loaded it. `lsinitramfs /boot/firmware/initramfs` lists
`usr/lib/modules/6.18.50+rpt-rpi-v6/kernel/drivers/usb/dwc2/dwc2.ko.xz`, but
its `etc/modprobe.d` holds only `blacklist-8192cu.conf` and
`rfkill_default.conf`. There is no `tailvision-gadget.conf`.

*Inferred for a board:* dwc2 binds in peripheral mode with no gadget
configured, early in boot. That is the state modprobe-gadget.conf's comment
says the blacklist exists to prevent: the host at the other end sees a device
that fails enumeration and may power-cycle the port, resetting a unit powered
through that cable. Whether a real host does that is untested. It needs a
Zero W on a host port (pi-board-check territory). The behaviour also changes
silently after the first kernel or initramfs update on the unit:
update-initramfs copies `/etc/modprobe.d`, the blacklist then takes effect,
and fault 2 surfaces.

*Failing-test sketch* (needs the image: an `#[ignore]` integration test, or a
check at the end of build-image.sh):

```bash
# after build-image.sh: the blacklist must be in force from the first stage on
img=build/tv-qemu.img
loop=$(sudo losetup -Pf --show -r "$img"); mnt=$(mktemp -d)
sudo mount -o ro "${loop}p1" "$mnt"
for f in "$mnt"/initramfs*; do
  lsinitramfs "$f" | grep -q 'kernel/drivers/usb/dwc2/dwc2.ko' || continue
  # FAILS today: dwc2.ko is inside, the blacklist is not
  lsinitramfs "$f" | grep -q 'etc/modprobe.d/tailvision-gadget.conf' \
    || { echo "FAIL: $(basename "$f") can load dwc2 without the blacklist"; exit 1; }
done
```

A dynamic variant: boot the image as in section 2 with the peripheral DTB and
assert that `journalctl -k -b` has no `dwc2` line before tailvision's
`USB gadget bound` / `no USB device controller`.

### Not counted as faults (emulation artefacts)

- The watchdog reboot loop, the ASB oops, the mini UART failure, the FIQ hang
  and the lost MBR disk-ID write all come from qemu 8.2's raspi0 model or from
  the hard resets it caused.
- `Failed to remount '/' read-only` and `Could not detach loopback /dev/loop0`
  at shutdown come from Raspberry Pi OS's own swap-file loop device. This was
  not investigated further.

## 6. Clean-up

No qemu process is left running, `losetup -a` is empty, and nothing is
mounted. The emulation copy of the card, its logs and the throwaway
image.env stayed in `$TMPDIR` (removed with the task). The base image and
the unpacked qemu/dtc stay in `$CONNECTED_DEPS_DIR` for reuse. `build/`
(git-ignored) holds the built image and is not committed.

## 7. Re-run on 2026-12-23 at main d7450d8, after plan #565's fixes (emulation only)

**Emulation again, not a board.** Everything below was checked on the host and
under `qemu-system-arm -M raspi0` (TCG). Nothing was run on a Raspberry Pi
Zero W / Zero 2 W; the farm has none.

Tested commit: **d7450d8** (main tip). It holds every fix of plan #565:
2e0f642 (BUILD_DIR, atomic rebuild), 92fa2a9 (image 0600, boot fstab masks),
de4f209 (no `adm`, no `enable_ssh`), 3ade68b (`modprobe.blacklist=dwc2`),
b66feda (tailscale-firstboot ordering) and 0cabf8e (CAP_SYS_MODULE).

### Set-up

- Same inputs as section 1. The base image was fetched into
  `$CONNECTED_DEPS_DIR/tailvision-pi/raspios` (`sha256sum -c` → OK against the
  published `.sha256`). qemu 8.2.2 and dtc 1.7.0 were fetched with
  `apt-get download` and unpacked with `dpkg-deb -x` into
  `$CONNECTED_DEPS_DIR/tailvision-pi/qemu` and `…/dtc`. That also covered the
  libraries this host lacked: libfdt1, libpixman-1-0, libpmem1, librdmacm1t64,
  libslirp0, liburing2, libndctl6, libdaxctl1 and libibverbs1.
- Throwaway `IMAGE_ENV` in `$TMPDIR`: `TV_HOSTNAME=tv-qemu`, `USERNAME=pi`, a
  throwaway `PASSWORD`, `WIFI_SSID=qv-ssid-test`, a unique fake `WIFI_PSK`
  (`QVPSK-…`, used for grepping), a fake `TAILSCALE_AUTHKEY`
  (`tskey-auth-FAKE-…`), and `SSH_PUBKEY_FILE` = a fresh ed25519 key, so the
  boot partition gets the `ssh` flag file.
- `BUILD_DIR=$TMPDIR/qv/build IMAGE_ENV=… deploy/build-image.sh </dev/null`,
  with the `.img.xz` symlinked into BUILD_DIR. The script downloaded the
  Tailscale tgz into BUILD_DIR itself.
- Emulation deviations as in section 2: the DTB watchdog reduced to `pm`, the
  Bluetooth node disabled, the FIQ off, `initcall_blacklist=bcm2835_wdt_driver_init`,
  and `-append` copied by hand from the image's cmdline.txt. The append kept
  `modprobe.blacklist=dwc2`, so `/proc/cmdline` shows it.
  - **Boot 1:** the host DTB plus `usb-net`, with hostfwd for :80 and :22.
  - **Boot 2:** the peripheral DTB (fdtput as in section 2:
    `compatible="brcm,bcm2835-usb"`, `dr_mode="peripheral"`, the overlay's
    FIFO sizes), with the same `usb-net` attached.
- The checks ran over SSH as `pi`, with the test key, through the hostfwd.

### Results

| Check | Result (host / emulation) |
|---|---|
| (1) build | **rc 0 in 4 min 44 s** (cold cargo 3 min 45 s). `tv-qemu.img` is **mode 0600** (`-rw-------`, built under umask 0002), 3 053 453 312 B. **No `.part` left** in BUILD_DIR, `losetup -a` empty, none of the fake secrets in the script output |
| (2) image files (read back via `losetup -r`) | etc/fstab: `PARTUUID=4c032286-01  /boot/firmware  vfat    defaults,fmask=0077,dmask=0077  0 2`. cmdline.txt: `… rootwait resize modprobe.blacklist=dwc2 cfg80211.ieee80211_regdom=JP`. user-data has no `adm` and no `enable_ssh`. Boot `ssh` flag present. Root fs `/etc/modprobe.d/tailvision-gadget.conf` = `blacklist dwc2`. tailvision.service bounding set includes `CAP_SYS_MODULE` |
| First power-on (boot "0") | **Emergency mode, emulation artefact.** The initramfs grew p2 and logged `Success: Disk ID set to c66f0610 (was 4c032286)`. It updated fstab and cmdline.txt (fstab kept `defaults,fmask=0077,dmask=0077`) and wrote the MBR. But the running kernel never got `/dev/disk/by-partuuid/c66f0610-01`, so `boot-firmware.mount` → local-fs.target → `cloud-init-main` failed with `DEPEND`. This is the disk-ID problem of section 2 in another form. qemu was stopped, and the next boot used `root=PARTUUID=c66f0610-02` as cmdline.txt then said. Cloud-init had not yet run, so boot 1 was its first run |
| (3) ordering cycle | `journalctl -b \| grep -i 'ordering cycle'`: **empty in both boots**. `grep 'deleted to break'`: empty |
| (3) tailscale-firstboot | **Not deleted; it runs.** Boot 2 order (monotonic): cloud-init-network finished 151.3 s → cloud-config finished 272.7 s → **tailscale-firstboot started 288.6 s** → multi-user.target 341.6 s → cloud-final 344.9 s → cloud-init.target 345.0 s. The slirp network reached Tailscale's control server, which refused the fake key (`backend error: invalid key: unable to validate API key`). The unit then retried every 15 s as `Restart=on-failure` (NRestarts 8 in boot 1, 5 in boot 2). As expected without a real key, `/boot/firmware/tailscale-authkey` stays (0700 root under the mask) |
| (3) cloud-init | `cloud-init status --long`: **`status: done`**, `errors: []`, in both boots. cloud-init.target, cloud-final, cloud-config, cloud-init-network and cloud-init-local are all `active`. `extended_status: degraded done` only because of one recoverable warning, `Could not find module named cc_netplan_nm_patch`, which comes from the base image's own `/etc/cloud/cloud.cfg:57`, not from tailvision's user-data. `cloud-init schema --system`: **`Valid schema user-data`**, `Valid schema network-config` (fault 8) |
| (3) sshd | `ssh.service` **active**, enabled, listening on 0.0.0.0:22 and [::]:22. Login as `pi` with the test key worked (from the host through the hostfwd) |
| (3) boot partition | `findmnt /boot/firmware`: `vfat rw,relatime,fmask=0077,dmask=0077,…`. As `pi`: `ls /boot/firmware` → Permission denied; `cat` of user-data, network-config and tailscale-authkey → Permission denied. Under sudo every file is `-rwx------ root root` |
| (3) groups / cloud-init.log | `id pi`: pi dialout sudo audio video plugdev users netdev gpio i2c spi render input. **No `adm`**; `getent group adm` = `adm:x:4:` (empty). `/var/log/cloud-init.log` is `0640 root:adm`, and `cat` as pi → Permission denied. The PSK is still in that file (3 matches as root, from the logged network config); `pi` just cannot read it any more. Elsewhere the PSK is only in root-only files: `/etc/netplan/90-NM-….yaml` 0600, `network-config.json` 0600, `obj.pkl` 0400. The only journal hits were this check's own `sudo grep QVPSK` command lines |
| (4) dwc2, boot 2 (peripheral DTB) | **Not loaded by the initramfs.** The serial log has no `dwc2` line between `Run /init` (4.1 s) and systemd (33.5 s); before fault 3's fix it loaded at 9.4 s. `/proc/cmdline` holds `modprobe.blacklist=dwc2`. dwc2 first appears 4 min after boot, the second tailvision probes for the UDC: `dwc2 20980000.usb: Configuration mismatch. dr_mode forced to host` (qemu's host-only DWC2). So **tailvision's own `modprobe dwc2` loaded it**, with no EPERM. tailvision then logs `no USB device controller: gadget mode off`, the expected no-UDC result in emulation. The usb-net device then came up on the forced host port (`usb0` 10.0.2.15) |
| (4) dwc2, boot 1 (host DTB) | dwc_otg owns the controller. tailvision's `modprobe dwc2` **succeeded** (`dwc2` in lsmod with 0 users, no `modprobe` WARN in tailvision's log). Before fault 6's fix this was EPERM. `CapBnd` of the process: `0x11402` = cap_dac_override, cap_net_bind_service, cap_net_admin, cap_sys_module |
| (5) tailvision | `active (running)`, `NRestarts=0` in both boots: `listening bind=[::]:80`, `wifi country set via raspi-config country="JP"`, `status LED enabled`. In the guest, `GET /` → 403 and `/mcp` without a key → 401, as in section 3 |
| System state | Boot 2: `systemctl is-system-running` = **running**, 0 failed units; `Startup finished in 29.2s (kernel) + 5min 15.9s (userspace)`. Boot 1: `degraded`, only because of two `session-N.scope` units left by SSH logins of this check that timed out under TCG |

Also seen, not faults of the fixes:

- Boot 2's `systemd-fsck` of p1 reported the FAT dirty bit, because boot 1 was
  stopped from the host (no power-off under the watchdog deviation).
- The ssh host keys come from the base image's first boot (Oct 6). Here
  `regenerate_ssh_host_keys` was skipped by `ConditionFirstBoot` because boot 0
  had consumed the first boot. Not checked on a board.

### Verdicts

| Fault | Status at d7450d8 (emulation) |
|---|---|
| Fault 1 (ordering cycle) | **Fixed by b66feda.** No cycle in either boot; the unit starts after cloud-config and before multi-user.target |
| Fault 2 (`modprobe dwc2` EPERM) | **Fixed by 0cabf8e.** tailvision's modprobe loads dwc2 in both boots |
| Fault 3 (dwc2 loaded by the initramfs) | **Fixed by 3ade68b** (`modprobe.blacklist=dwc2` on the kernel command line). The initramfs no longer loads dwc2 with the peripheral DTB. The base initramfs is still unchanged, without `tailvision-gadget.conf`; the kernel parameter covers it. `deploy/install.sh` was **not changed** and may have the same gap on units installed that way (not checked here) |

Clean-up: qemu stopped from the host (`pgrep qemu` empty), `losetup -a`
empty, nothing mounted. The SD copy, logs, key and image.env stay in
`$TMPDIR` (removed with the task). Base image, qemu and dtc stay in
`$CONNECTED_DEPS_DIR/tailvision-pi`.

Gate at d7450d8 (only these two docs changed): `cargo fmt --check` ok, `cargo clippy
--all-targets -- -D warnings` ok, and both release cross builds ok
(arm-unknown-linux-musleabihf and riscv64gc-unknown-linux-musl). `cargo test` passed when
run alone. One earlier run, made while qemu was booting on the same host, failed
`rpicam_vid::tests::dropping_the_recorder_stops_the_program` (src/rpicam_vid.rs:1432). That
test waits a fixed 200 ms for a shell `trap` to be set, so it is load-sensitive, and it
belongs to the plans that own src/.
