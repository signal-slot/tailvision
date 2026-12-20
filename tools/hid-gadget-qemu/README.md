# HID gadget qemu harness

A full-system qemu x86_64 Linux guest in which a USB gadget can be bound to
`dummy_udc.0` and enumerated by the same guest's USB host side (`dummy_hcd`).
It is used to exercise tailvision's USB touchscreen/keyboard gadget
(`src/gadget.rs`: configfs under `/sys/kernel/config/usb_gadget`, the first
entry of `/sys/class/udc`, reports written to `/dev/hidgN`) with no
hardware.

**This is emulation only.** `dummy_hcd` is a software UDC and a software host
controller in one kernel. Nothing here runs on a board, and the real UDCs
(the Pi Zero's `dwc2`, the SG2002's) and a real USB link are not exercised.

## Prerequisites

- Ubuntu 24.04 (amd64) host with `apt-get`/`dpkg-deb` and its archive
  reachable, `gcc`, `make`, `bc`, `curl`, `python3` (the initramfs is made
  by the kernel's own `gen_init_cpio`, so no root and no `cpio`).
- `CONNECTED_DEPS_DIR` set (or `HID_QEMU_DIR`, the harness directory itself).
  Everything goes under `$CONNECTED_DEPS_DIR/tailvision-hid-qemu/`; nothing
  under `/tmp` or `/var/tmp`. Run directories go under `$TMPDIR` (else the
  harness directory).
- No root. What the host lacks is fetched as Ubuntu `.deb`s with
  `apt-get download` and unpacked with `dpkg-deb -x` into
  `tailvision-hid-qemu/sysroot`: `qemu-system-x86` (8.2.2) and the
  libraries it needs, `evtest`, `python3-evdev`, `busybox-static`, and the
  kernel build tools `flex`, `bison`, `m4`, `libelf-dev`, `libssl-dev`.
  The sysroot never shadows the host: the host's toolchain packages (libc6,
  libc6-dev, libc-dev-bin, linux-libc-dev, libgcc*, gcc*, binutils*, ...)
  are never extracted into it, even when dpkg reports them as not installed
  for a moment (apt upgrading them); a package extracted earlier that the
  host has installed since is removed from it again on the next
  `prepare.sh`; its headers are searched with `-idirafter` (after the
  host's) and its programs are appended to `PATH`; its libraries are given
  (`LD_LIBRARY_PATH`) to the sysroot's own qemu only.

## Commands

```sh
tools/hid-gadget-qemu/prepare.sh          # fetch + build; idempotent, prints what it built
tools/hid-gadget-qemu/smoke.sh            # proves the harness; PASS/FAIL lines, exit 0 on success
tools/hid-gadget-qemu/run.sh <cmd> [args] # run <cmd> as root in the guest, exit with its status
tools/hid-gadget-qemu/run.sh              # no arguments: same as e2e.sh below
tools/hid-gadget-qemu/e2e.sh [--log FILE] # tailvision's gadget end to end on dummy_udc
```

`run.sh` examples:

```sh
tools/hid-gadget-qemu/run.sh true; echo $?            # 0
tools/hid-gadget-qemu/run.sh false; echo $?           # 1
TAILVISION_GADGET_E2E=1 tools/hid-gadget-qemu/run.sh \
    target/debug/deps/tailvision-<hash> --ignored --exact gadget::some_test
```

With no arguments, `run.sh` runs `e2e.sh`: it builds the test binary
(`cargo test --no-run`) and runs `gadget::e2e_tests::gadget_end_to_end_on_dummy_udc`
in the guest with `TAILVISION_GADGET_E2E=1` (the gate `src/gadget.rs` reads).
It prints `PASS`/`FAIL`/`INFO` lines and exits 0 only if the test passed.
Calls with arguments behave as described here.

In the guest, `/` is the host's root file system shared **read-only** over
virtio-9p, so host-built binaries (`cargo test` executables, `python3`) run
unchanged, in the host's current directory. The guest has its own `/proc`,
`/sys`, `/dev` (devtmpfs), configfs at `/sys/kernel/config`, and fresh tmpfs
on `/tmp`, `/run`, `/var/tmp` and `/root` (`HOME=/root`). Only the run
directory is writable on the host side.

Passed into the guest: every `TAILVISION_*`, `RUST_*` and `HID_QEMU_*`
variable, plus the names listed in `HID_QEMU_ENV` (space-separated).
`PATH` is the host's with the harness's sysroot (`evtest` if the host lacks it) appended, `PYTHONPATH` has `python-evdev`,
and `HID_QEMU_IN_GUEST=1` is set.

Exit status: the command's; 124 if the guest timed out; 125 if no command
ran to completion (boot failure, `prepare.sh` not run).

Knobs: `HID_QEMU_ACCEL` (`kvm`|`tcg`), `HID_QEMU_SMP` (2), `HID_QEMU_MEM`
(1024 MiB), `HID_QEMU_TIMEOUT` (900 s).

## KVM / TCG

`run.sh` uses KVM when `/dev/kvm` is readable and writable by the user, else
TCG (`-cpu max`). The guest is small (an initramfs with static busybox; no
distro boot), so even TCG boots and runs `true` in about 3 s; `smoke.sh`
takes about 50 s in all under TCG (four boots).

## Kernel

linux **6.12.122** (longterm) from kernel.org, sha256-pinned in
`prepare.sh`, built out of tree in `tailvision-hid-qemu/build/linux-6.12.122`
from `x86_64_defconfig` plus [`kernel.config`](kernel.config), everything
built in (`CONFIG_MODULES` off):

- gadget side: `CONFIGFS_FS`, `USB_GADGET`, `USB_LIBCOMPOSITE`,
  `USB_CONFIGFS`, `USB_CONFIGFS_F_HID`, `USB_CONFIGFS_ACM`,
  `USB_CONFIGFS_ECM`;
- `USB_DUMMY_HCD` (built in, so its defaults apply: `num=1`,
  `is_high_speed=1`; one UDC, `dummy_udc.0`);
- host side: `USB`, `USB_HID`, `HID_GENERIC`, `HID_MULTITOUCH`,
  `INPUT_EVDEV`, `USB_ACM`, `USB_NET_CDCETHER`;
- boot: `DEVTMPFS(_MOUNT)`, `BLK_DEV_INITRD`, virtio-pci + 9p.

`prepare.sh` checks that every `=y` line of the fragment is in the final
`.config` and reconfigures when the fragment changes.

Since there are no modules, `modprobe` finds nothing in the guest; tailvision
only runs `modprobe dwc2` when `/sys/class/udc` is empty, which it is not
here.

## What smoke.sh proves

On the host: `run.sh` passes through the exit status of `true` (0), `false`
(1) and `sh -c 'exit 7'` (7). In the guest: a touchscreen HID gadget made by
hand in configfs (1-bit tip switch + 7 bits padding, X/Y 16-bit, logical
0..32767; 5-byte reports) is bound to `dummy_udc.0`; `/dev/hidg0` appears on
the gadget side and `hid-generic` makes an `/dev/input/event*` device on the
host side. `evtest` and `python-evdev` each read back ABS_X/ABS_Y min 0
max 32767, BTN_TOUCH, and the coordinates and BTN_TOUCH down/up of reports
written to `/dev/hidg0`. Then the gadget is unbound and removed, and both
device nodes go away.
