# LicheeRV Nano image build check (host, no device)

Date: 2026-12-14. Commit: 3d2ac89 (main, unfixed `deploy/build-image-lichee.sh`).
Host: x86_64 Linux 6.8. Tools: debugfs/e2fsck 1.47.0, GNU Make 4.3, OpenSSL 3.0.13,
rustc 1.100.1 / cargo 1.100.1 (target riscv64gc-unknown-linux-musl), SOPHGO host-tools GCC
via `lichee/fetch-sdk.sh`, Sipeed image 2026-11-09-10-23-a4d862, tailscale 1.104.1 riscv64.

**The image was not booted on a board, and not flashed or written to any device.**
It was only built and read back on the host with debugfs.

## Setup
`IMAGE_ENV` = throwaway file (HOSTNAME=tv-imagecheck, WIFI_COUNTRY=JP, WIFI_SSID=test-ssid,
WIFI_PSK=not-a-real-psk-123, TAILSCALE_AUTHKEY=tskey-auth-FAKE-not-real,
HOTSPOT_PASSWORD=hotspot-test-123, PASSWORD=throwaway-pass, USB_CONSOLE=1,
SSH_PUBKEY_FILE=a fresh ed25519 key). No real secrets. `LICHEE_CACHE` under the dependency
cache (empty at the start), `LICHEE_BUILD_DIR` and `CARGO_TARGET_DIR` under `$TMPDIR`.

## Steps
| Step | Ran | Result |
|---|---|---|
| fetch-sdk: host-tools clone, SDK headers clone, Sipeed image download, board libraries | ran (cold cache) | ok |
| tailscale 1.104.1 riscv64 download | ran | ok |
| `cargo build --release --target riscv64gc-unknown-linux-musl` | ran | ok, 2m07s |
| `make` cvi-still with SOPHGO GCC | ran | ok |
| debugfs writes, read-back, `e2fsck -fn` | ran | ok |
| Whole first run | ran | rc 0, 3m46s (cold cache and target dir) |
| Second run over the same output | ran | rc 0, 9s; fetch and builds skipped, image rebuilt from the base image and replaced; `.part` file gone, no leftovers |
| Boot / flash / any board | **not run** (forbidden) | – |

Everything the item needed was available (debugfs, e2fsck, sfdisk, make, openssl).
`sfdisk -d` on the image file works as a normal user (it prints a harmless
"cannot open /dev/sda" to stderr from `sfdisk -V` only).
Image: 1694499328 bytes; img2 starts at sector 32769 (offset 16777728).

## Inspection (debugfs on `img?offset=16777728`, second-run image)
| Item | Found | OK |
|---|---|---|
| /usr/bin/tailvision | 0755 root:root, 6483520 B; `file`: ELF 64-bit RISC-V, statically linked, stripped | yes |
| /usr/bin/cvi-still | 0755 root:root; ELF RISC-V, dynamically linked (musl xthead interpreter) | yes |
| /usr/share/cvi-still/imx708.regs | 0644 root:root, identical to lichee/cvi-still/imx708.regs | yes |
| cvi-still / regs paths expected | `IMX708_REGS_PATH` = /usr/share/cvi-still/imx708.regs (imx708.h, Makefile install); S96tailvision and src/libcamera.rs only call `cvi-still` via PATH. No mismatch | yes |
| /etc/init.d/S05tailvision-boot, S95tailscaled, S96tailvision | 0755 root, `cmp` identical to deploy/lichee/* | yes |
| /usr/bin/tailscale, /usr/sbin/tailscaled | present, 0755 root | yes |
| /etc/wpa_supplicant.conf | 0600; country=JP, ssid="test-ssid", psk="not-a-real-psk-123", scan_ssid=1 | yes |
| /etc/tailvision/boot/{hostname,wifi-country,tailscale-authkey,hotspot-password} | tv-imagecheck, JP, tskey-auth-FAKE-not-real, hotspot-test-123; 0600 | yes |
| /etc/tailvision/boot/usb-console | empty, 0600 (no usb-ethernet file: switch off) | yes |
| /etc/tailvision/boot.remove | wpa_supplicant.conf, usb.dev, usb.rndis, usb.ncm, usb-ethernet (no usb-console: USB_CONSOLE=1) | yes |
| /etc/shadow | root hash `$5$0YhjpX.Zf4k8…`; recomputed with `openssl passwd -5 -salt` from throwaway-pass: equal | yes |
| /etc/ssh/sshd_config | `PermitRootLogin prohibit-password`, `PasswordAuthentication no` | yes |
| /root/.ssh/authorized_keys | 0600, holds the generated key | yes |
| /etc/init.d/S70vsftpd | not found (removed) | yes |
| /etc/inittab | acm line is the `while [ ! -e /dev/ttyGS0 ]; ... getty -L ttyGS0` form | yes |
| `e2fsck -fn` | clean (exit 0), 34166/102544 inodes | yes |

## Faults
None found in `deploy/build-image-lichee.sh`; no script change was needed.
No handoffs for other plans' files came out of this build.
Not covered: runtime behaviour (init order, Wi-Fi, camera, Tailscale login), since nothing was booted.

## Gate note
This item changed no code. On this 1.7 GB host the `arm-unknown-linux-musleabihf` release build
of the `tailvision` bin was killed by SIGKILL (memory) three times, also with `-j1`;
the riscv64 release build succeeds. fmt, clippy and `cargo test` pass.
