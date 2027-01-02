# Board check: C906 ISA, LicheeRV detection and USB console (tailvision-02)

- Date: 2026-12-14, 07:33–07:45 UTC (16:33–16:45 JST)
- main commit tested (host build): `b1dd22d` ("case: cite the 38 mm Zero cable (PCN 48) and tag every LicheeRV constant; run under manifold3d 3.x and 4.x")
- Unit: `tailvision-02`, a LicheeRV Nano W (SG2002, T-Head C906) with a Camera Module 3 Wide, running tailvision's SD image (Buildroot `VERSION=20261109`, kernel `5.10.4-tag-20261109 #19 PREEMPT riscv64`). Reached as `ssh root@tailvision-02` with the farm's key.
- Adapter: `tailvision-02-console`, the YD-ESP32-S3 serial-over-tailnet adapter on the unit's USB-C. It bridges the unit's CDC ACM gadget port (`/dev/ttyGS0`) over RFC 2217 at 115200 8N1 (the adapter's own settings, per `serial_status`). It was reached through connected's serial MCP server.

**Outcome in one line:** the installed binary and the host build are both plain
`rv64gc` (no `v`, no `zb*`, no XThead encodings), and the logs have 0
SIGILL/illegal-instruction hits. board.rs's LicheeRV branch matches
`LicheeRv Nano` and `/boot` is the boot dir. The USB console ends in a BusyBox
**getty login prompt** (no root shell without a password). The unit was left
unchanged: same sha256, same PID 417, no restart.

## 0. Unit before / after

| | Before (07:33:24 UTC) | After (07:45:15 UTC) |
|---|---|---|
| `sha256sum /usr/bin/tailvision` | `173adb94cc757f0ee87a29f0ef1231b34f9cfa68cd9fdea8728dfe894d3f22c1` | `173adb94cc757f0ee87a29f0ef1231b34f9cfa68cd9fdea8728dfe894d3f22c1` |
| `pidof tailvision` | `417` | `417` |
| `uptime` | `07:33:25 up 15:35,  load average: 3.28, 3.13, 3.10` | `07:45:16 up 15:47,  load average: 3.10, 3.08, 3.09` |
| ttyGS0 getty PID | `464` | `2614` (see §3: Ctrl-C at the login prompt ends getty, and init respawns it; that is the console's normal behaviour, not a service restart) |

**Match:** sha256 and PID are identical. Uptime only moved forward (no reboot).
tailvision runs as `/usr/bin/tailvision` with **no arguments**
(`/proc/417/cmdline`). It runs under the `S96tailvision` loop
(`{S96tailvision} /bin/sh /etc/init.d/S96tailvision start`, PID 415, piped to
`logger -t tailvision`, PID 418). It started 9.14 s after boot
(`/proc/417/stat` field 22 = 914 ticks). There is no `/etc/default/tailvision`,
so `TAILVISION_ARGS` is empty.

## 1. ISA on the C906

### Host build

Toolchain: `rustc 1.100.1 (20ddd0171 2026-11-25)`, `cargo 1.100.1`. The
`riscv64gc-unknown-linux-musl` target is installed and links with `rust-lld`
(`.cargo/config.toml`). Binutils: `GNU readelf (GNU Binutils for Ubuntu) 2.42`.

```
$ cargo build --release --target riscv64gc-unknown-linux-musl
    Finished `release` profile [optimized] target(s) in 2m 35s
$ sha256sum target/riscv64gc-unknown-linux-musl/release/tailvision
2b6632ee1395571d5b4158324f2641a12ba1d3b7ffc02bca0ad56bac3133cf25  target/riscv64gc-unknown-linux-musl/release/tailvision
$ file target/riscv64gc-unknown-linux-musl/release/tailvision
target/riscv64gc-unknown-linux-musl/release/tailvision: ELF 64-bit LSB executable, UCB RISC-V, RVC, double-float ABI, version 1 (SYSV), statically linked, stripped
$ readelf -A target/riscv64gc-unknown-linux-musl/release/tailvision
Attribute Section: riscv
File Attributes
  Tag_RISCV_stack_align: 16-bytes
  Tag_RISCV_priv_spec: 1
  Tag_RISCV_priv_spec_minor: 11
  Tag_RISCV_arch: "rv64i2p1_m2p0_a2p1_f2p2_d2p2_c2p0_zicsr2p0_zifencei2p0_zmmul1p0_zaamo1p0_zalrsc1p0_zca1p0_zcd1p0"
```

### Unit binary (copied FROM the unit into `$TMPDIR`, read only)

```
$ scp root@tailvision-02:/usr/bin/tailvision $TMPDIR/unit/tailvision
$ sha256sum $TMPDIR/unit/tailvision
173adb94cc757f0ee87a29f0ef1231b34f9cfa68cd9fdea8728dfe894d3f22c1  .../unit/tailvision
$ file $TMPDIR/unit/tailvision
.../unit/tailvision: ELF 64-bit LSB executable, UCB RISC-V, RVC, double-float ABI, version 1 (SYSV), statically linked, stripped
$ readelf -A $TMPDIR/unit/tailvision
Attribute Section: riscv
File Attributes
  Tag_RISCV_stack_align: 16-bytes
  Tag_RISCV_priv_spec: 1
  Tag_RISCV_priv_spec_minor: 11
  Tag_RISCV_arch: "rv64i2p1_m2p0_a2p1_f2p2_d2p2_c2p0_zicsr2p0_zifencei2p0_zmmul1p0_zaamo1p0_zalrsc1p0_zca1p0_zcd1p0"
```

**The unit binary is not the host build.** `173adb94…` ≠ `2b6632ee…`. The
unit was installed from an earlier commit, which the binary does not record.
Its `.text` is 4 617 312 bytes, against 4 687 736 for the host build. Both
carry the same `Tag_RISCV_arch`.

### Reading the arch string

| Extension | Meaning | On the C906? |
|---|---|---|
| `i2p1 m2p0 a2p1 f2p2 d2p2 c2p0` | RV64 IMAFDC = `rv64gc` (with zicsr/zifencei) | yes |
| `zicsr2p0 zifencei2p0` | CSR access, `fence.i` (split out of the base I in ISA 2.1+) | yes |
| `zmmul1p0` | multiply-only subset of `m`, implied by `m` | yes (subset of M) |
| `zaamo1p0 zalrsc1p0` | AMO and LR/SC halves of `a`, implied by `a` | yes (subsets of A) |
| `zca1p0 zcd1p0` | the compressed halves of `c` (integer, double FP), implied by `c` + `d` | yes (subsets of C) |

No `v`, no `zv*`, no `zb*` (Zba/Zbb/Zbc/Zbs), no `zfh`, no `zicbo*`, no
`xthead*`. The `z*` entries after `zifencei` are names that newer LLVM
writes for parts of `m`/`a`/`c`. They add no instructions beyond rv64gc.
Note: the unit's kernel reports `isa : rv64imafdvcsu` in `/proc/cpuinfo`.
That `v` is the C906's XTheadVector 0.7.1, which is not RVV 1.0. The binary
does not ask for it, which is correct.

### Opcode scan (no RISC-V `objdump` on this host)

The image's `objdump` is x86-only (`objdump -d -b elf64-littleriscv …` →
`invalid bfd target`). No `llvm-objdump` is installed, and the `llvm-tools`
rustup component is absent. So this check used a small Python linear sweep
over `.text`. It decodes the 16/32-bit parcel lengths and counts encodings
by major opcode and funct fields. The script was kept in `$TMPDIR`, not in the
repo.

```
$ python3 -I $TMPDIR/scripts/rvscan.py target/riscv64gc-unknown-linux-musl/release/tailvision
release: .text 4687736 bytes, linear sweep 771538 16-bit + 786165 32-bit parcels
  no vector, custom (XThead), Zba/Zbb/Zbc/Zbs encodings found
$ python3 -I $TMPDIR/scripts/rvscan.py $TMPDIR/unit/tailvision
unit: .text 4617312 bytes, linear sweep 760684 16-bit + 773986 32-bit parcels
  no vector, custom (XThead), Zba/Zbb/Zbc/Zbs encodings found
```

What the scan looks for: OP-V (`0x57`), vector loads and stores (`0x07`/`0x27`
with width 0/5/6/7), custom-0..3 (`0x0b/0x2b/0x5b/0x7b`, where the XThead*
extensions live), Zba (`sh[123]add[.uw]`, `add.uw`, `slli.uw`), Zbb
(`andn/orn/xnor`, `min/max[u]`, `rol/ror[w]`, `clz/ctz/cpop/sext`, `rev8`,
`orc.b`, `zext.h`), Zbc (`clmul*`) and Zbs (`bset/bclr/binv/bext`).

A sanity pass on the same sweep shows that it stays aligned on real code:
host build `fld/flw` 2150, `fsd/fsw` 1317, AMO 7499, OP-FP 9519, `ecall` 179.

### SIGILL / crash traces on the unit

Run at 07:33 and again at 07:45. The counts were the same both times.

```
$ ssh root@tailvision-02 -- 'for p in "illegal instruction" "SIGILL" "unhandled signal 4" "segfault" "unhandled signal" "panicked" "core dumped"; do printf "%-22s messages*: %s  dmesg: %s\n" "$p" "$(cat /var/log/messages* | grep -ic "$p")" "$(dmesg | grep -ic "$p")"; done'
illegal instruction    messages*: 0  dmesg: 0
SIGILL                 messages*: 0  dmesg: 0
unhandled signal 4     messages*: 0  dmesg: 0
segfault               messages*: 0  dmesg: 0
unhandled signal       messages*: 0  dmesg: 0
panicked               messages*: 0  dmesg: 0
core dumped            messages*: 0  dmesg: 0
```

Coverage: `/var/log/messages.0` (1533 lines, from `Dec 13 17:43:50`) plus
`/var/log/messages` (888 lines, up to the check). `dmesg` holds 888 lines and
starts at `[43424.913844]` (≈ 12 h after boot), because the ring buffer has
wrapped. Neither covers the first ~1 h 45 min after boot. tailvision's PID
(417) has not changed since 9 s after boot. A crash would have changed the PID
through the S96 loop, so there has been **no crash for the whole 15 h 47 min
uptime**, whatever the logs cover. In the logs that remain, tailvision served
105 screenshots and 78 MCP sessions (with 391 `serve_inner` lines).

## 2. LicheeRV detection (evidence for #718, `src/board.rs` unchanged)

```
$ ssh root@tailvision-02 -- 'echo "model: [$(tr -d "\0" < /proc/device-tree/model)]"; echo "compatible: [$(tr "\0" " " < /proc/device-tree/compatible)]"'
model: [LicheeRv Nano]
compatible: [cvitek,cv181x ]
```

- `board.rs` `from_model` lowercases it to `licheerv nano`. That hits
  `m.contains("licheerv nano")`, so the unit is `Board::LicheeRvNano`. The
  `licheervnano` alternative is not needed on this image. Note the mixed case:
  `LicheeRv`, not `LicheeRV`. `compatible` is only the SoC family
  (`cvitek,cv181x`), so it does not name the board.

Boot dir:

```
$ ssh root@tailvision-02 -- 'ls -ld /boot /boot/firmware; mount | grep boot; ls -1 /boot'
ls: /boot/firmware: No such file or directory
drwxr-xr-x    2 root     root         16384 Jan  1  1970 /boot
/dev/mmcblk0p1 on /boot type vfat (rw,relatime,fmask=0022,dmask=0022,codepage=437,iocharset=iso8859-1,shortname=mixed,errors=remount-ro)
boot.sd
fip.bin
gt9xx
hostname
logo.jpeg
tailvision-status.txt
usb-console
usb-ethernet
ver
wifi.sta
```

- `/boot/firmware` does not exist, so `boot_dir_in(LicheeRvNano, /)` returns
  **`/boot`**.
- The running process confirms it in three ways:
  1. tailvision wrote its default `--status-file`
     (`board::boot_file("tailvision-status.txt")`) to
     `/boot/tailvision-status.txt`, with mtime `2026-12-13 15:58:42`
     (`updated: 33.43s after boot`).
  2. The unit runs with no arguments, yet its gadget has `acm.gs0` and
     `ecm.usb0` (see §3). Those come only from the `/boot/usb-console` and
     `/boot/usb-ethernet` marker files (`--usb-console-file` /
     `--usb-ethernet-file` defaults).
  3. Taken together: tailvision found the markers through `boot_dir()`.
- `wifi.sta` (Wi-Fi credentials) was **not read**. Only its name is listed.
  Content of `tailvision-status.txt` (redacted):

```
tailvision status
hostname: tailvision-02
wifi: connected <redacted SSID> <redacted LAN IP>
online: true
tailscale: Running tailvision-02.<redacted tailnet>.example.invalid
last error: -
updated: 33.43s after boot
```

### Startup syslog lines

**The startup lines of the current run are no longer in syslog.** tailvision
started 9 s after boot (2026-12-13 ≈ 15:58 UTC). The oldest line that remains
anywhere is `Dec 13 17:43:50`. BusyBox `syslogd -n` keeps only `messages`
plus one rotation `messages.0`, about 200 KB. The oldest lines verbatim:

```
$ ssh root@tailvision-02 -- 'head -3 /var/log/messages.0'
Dec 13 17:43:50 tailvision-02 user.notice tailvision: 2026-12-13T17:43:50.065309Z  INFO serve_inner: rmcp::handler::server: client initialized
Dec 13 17:43:50 tailvision-02 kern.info kernel: [ 6340.898911] vpss_open
Dec 13 17:43:53 tailvision-02 kern.info kernel: [ 6344.454495] open channel no. 0
```

Of the 574 `tailvision:`-tagged lines that remain, all come from three
targets: `serve_inner` (391), `rmcp::transport::streamable_http_server::session::local`
(78) and `tailvision::pipeline` (105). The search for startup-type lines
(`listen|usb console|gadget|board|boot|starting|version|ttyGS0`, case
insensitive) found only MCP session lines, and no startup line.

From the source at `b1dd22d` (`src/main.rs`, `src/gadget.rs`), the startup
lines that a LicheeRV run would log are `CSI camera` (model, autofocus,
program), `correcting lens distortion`, `camera` (backend),
`USB console on /dev/ttyGS0 (login from inittab)` and `listening` (bind,
device, state). **None of them names the board or the boot dir today.** The
only evidence of either is the derived one above: the status file and marker
files in `/boot`. Restarting tailvision to capture fresh startup lines was out
of scope and was not done.

## 3. USB console (`tailvision-02-console`)

### Fresh connection

The serial MCP server was attached for this lease (`connected: true`,
`rfc2217`, 115200 8N1, offset 0). Nothing is sent unprompted:

```
serial_read (timeout 3000 ms)          → 0 bytes
```

Then a bare Enter (`serial_write ""`, newline `cr`, so one byte `0d` was
sent):

```
\r\r\nWelcome to Linux\r\n\rtailvision-02 login: 
```

Hex view of these 43 bytes. The MCP tool returns raw CR/LF and shows other
control bytes as `\xNN`; the bytes below were rebuilt from that output with
`printf … | xxd`:

```
00000000: 0d0d 0a57 656c 636f 6d65 2074 6f20 4c69  ...Welcome to Li
00000010: 6e75 780d 0a0d 7461 696c 7669 7369 6f6e  nux...tailvision
00000020: 2d30 3220 6c6f 6769 6e3a 20              -02 login: 
```

- **Banner:** `Welcome to Linux`, which is `/etc/issue` (`od -c`: `Welcome to Linux\n`).
- **Prompt:** `tailvision-02 login: `, BusyBox getty's login prompt.
  **No root shell.** `id`/`tty` were therefore not run on the console.
- **Line endings:** CRLF (`0d 0a`). getty adds a leading `0d` before the issue
  text and a `0d` before the prompt (`0d 0d 0a … 0d 0a 0d`).

### Echo

Typed `x` (no Enter), then DEL (`\x7f`):

```
x            → echoed: "x"
\x7f         → echoed: "\x08 \x08"   (backspace-space-backspace: getty erases the char)
```

So input is echoed, and the erase key works.

### Ctrl-C, "disconnect" and reconnect

Ctrl-C (`^C`, `03`) at the login prompt. getty exits and init's `acm::respawn`
restarts it (getty PID `464` → `2614`, and the `/dev/ttyGS0` mtime moves to
`Dec 14 07:34`). The new getty prints a fresh banner:

```
\r\n\r\r\nWelcome to Linux\r\n\rtailvision-02 login: 
```

A real TCP disconnect and reconnect was **not possible** from this task
machine. connected's serial MCP server holds the adapter connection and has
no close/open call, and the name `tailvision-02-console` does not resolve
here (`getent hosts` empty), so no second client could be opened. These
steps were done instead:

1. DTR dropped for 1000 ms (`serial_pulse_line dtr`), as a hang-up as the
   adapter's USB host side would signal it. Result: **0 bytes** of output in 5 s,
   and getty PID unchanged (`2614`). The UDC stays `configured`. The gadget
   side ignores the line-state change.
2. Then a bare Enter: the same banner and prompt as on the fresh connection:

```
\r\r\nWelcome to Linux\r\n\rtailvision-02 login: 
```

After a reconnect there is no stale shell session to inherit (no one logs
in), and nothing is printed until a key is sent. Any client that connects
sees the same getty, idle at its prompt.

### What the files say should happen

`/etc/inittab` (relevant lines, verbatim):

```
sole::respawn:/sbin/getty -L console 0 vt100 -l /etc/console_handler.sh
acm::respawn:/bin/sh -c "while [ ! -e /dev/ttyGS0 ]; do sleep 5; done; exec /sbin/getty -L ttyGS0 0 vt100 -l /etc/ttyGS0_handler.sh"
```

`/etc/ttyGS0_handler.sh` (`-rwxr-xr-x root root 63 Nov 9 05:45`):

```sh
#!/bin/sh

. /etc/profile
if [ -e /dev/ttyGS0 ]
then
	login
fi
```

Running processes: `463 /sbin/getty -L console 0 vt100 -l /etc/console_handler.sh`,
`464` (later `2614`) `/sbin/getty -L ttyGS0 0 vt100 -l /etc/ttyGS0_handler.sh`.
`/dev/ttyGS0` is `crw--w---- root root 250, 0`. root has a password set in
`/etc/shadow` (hash id `$5$`, SHA-256-crypt; the hash itself was not read
out). There is no `/etc/securetty`, so there is no per-tty root restriction.

Repository side, at `b1dd22d`:
- `deploy/build-image-lichee.sh` writes exactly this `acm::respawn` line
  (`acm_line=…`), and so does `deploy/install-lichee.sh`, with `sed`.
  The `/boot/usb-console` marker is created when `USB_CONSOLE` is on.
- `src/gadget.rs` `start_console_login()` waits up to 10 s for `/dev/ttyGS0`.
  There is no `systemctl` on the LicheeRV, so it only logs
  `USB console on /dev/ttyGS0 (login from inittab)` and leaves the login to
  inittab. tailvision itself spawns no handler.

**Comparison:** what was observed matches the files. The inittab waits for
`ttyGS0`, then runs `getty -L ttyGS0 … -l /etc/ttyGS0_handler.sh`, and getty
prints `/etc/issue` and `login:`. One more point, from reading only (not
exercised, because it needs a user name): getty passes the user name to
`-l /etc/ttyGS0_handler.sh`, and the handler ignores it and runs a bare
`login`. That `login` would prompt for the user name **a second time**
before it asks for the password. The handler also sources `/etc/profile`
as root before any authentication. It does nothing harmful today, but it
runs before login.

### Gadget functions (read only)

```
$ ssh root@tailvision-02 -- 'ls -l /sys/kernel/config/usb_gadget/tailvision/functions; cat .../UDC; ls .../configs/*/; cat .../configs/*/strings/0x409/configuration; cat /sys/class/udc/4340000.usb/state /sys/class/udc/4340000.usb/current_speed'
drwxr-xr-x    2 root     root             0 Dec 13 15:58 acm.gs0
drwxr-xr-x    2 root     root             0 Dec 13 15:58 ecm.usb0
drwxr-xr-x    2 root     root             0 Dec 13 15:58 hid.keyboard
drwxr-xr-x    2 root     root             0 Dec 13 15:58 hid.touch
UDC=[4340000.usb]
config contents: MaxPower acm.gs0 bmAttributes ecm.usb0 hid.keyboard hid.touch strings
configuration: touch + keyboard + ethernet + console
/sys/class/udc/4340000.usb state=configured speed=full-speed
```

The USB host is the ESP32-S3 adapter, which enumerates the gadget at full
speed. `dnsmasq -C /run/tailvision/dnsmasq-usb.conf` (PID 494) serves the ECM
link.

## Findings for later plans

1. **ttyGS0 already ends in a login** (getty → `/etc/ttyGS0_handler.sh` →
   `login`). There is no passwordless root shell. Input for the planned
   "ttyGS0 handler that ends in login":
   - the current handler double-prompts for the user name (getty's name is
     dropped; `exec login -- "$1"` or getty without `-l` would fix it);
   - it sources `/etc/profile` before authentication;
   - its `[ -e /dev/ttyGS0 ]` test is redundant, because inittab already
     waits for the node;
   - Ctrl-C at the prompt respawns getty cleanly, and a DTR drop is ignored
     (no hang-up on disconnect). A client that disconnects in a logged-in
     shell would therefore leave that shell to the next client. This was not
     exercised, because logging in needs the password.
2. **#718 (board.rs):** the device-tree model is `LicheeRv Nano` (mixed
   case), and `compatible` is `cvitek,cv181x`. The `licheerv nano` match
   holds. `/boot/firmware` is absent, so the boot dir is `/boot`. Today no
   startup line names the board or the boot dir, and BusyBox syslog drops
   the startup lines within ~2 h (they were gone after 1 h 45 min here). A
   startup line naming both would be useful only if it is also kept
   somewhere durable, e.g. in `tailvision-status.txt` on `/boot`.
3. **ISA:** both the installed and the current host builds are clean
   rv64gc. A future toolchain or `target-cpu`/`target-feature` change should
   keep `readelf -A` free of `v`/`zb*`/`xthead*`. The C906's kernel advertises
   `v` (XTheadVector), so runtime feature detection must not trust it as
   RVV 1.0.
4. The unit's binary (`173adb94…`) is not the `b1dd22d` build (`2b6632ee…`).
   The unit runs an older install.

## Commands used

Host (task machine, repo at `b1dd22d`):

```
date -u; git log -1 --format='%H %s'
rustup target list --installed; which readelf llvm-readelf riscv64-linux-gnu-readelf objdump llvm-objdump file
cargo build --release --target riscv64gc-unknown-linux-musl
sha256sum / file / readelf -A target/riscv64gc-unknown-linux-musl/release/tailvision
scp root@tailvision-02:/usr/bin/tailvision $TMPDIR/unit/tailvision
sha256sum / file / readelf -A $TMPDIR/unit/tailvision
objdump -d -b elf64-littleriscv <binary>          # → invalid bfd target
python3 -I $TMPDIR/scripts/rvscan.py <binary>     # both binaries
python3 -I $TMPDIR/scripts/sanity.py <binary> $TMPDIR/scripts/rvscan.py
printf '<captured bytes>' | xxd
which nc ncat socat python3; getent hosts tailvision-02-console
cargo fmt --check; cargo clippy --all-targets -- -D warnings; cargo test
cargo build --release --target arm-unknown-linux-musleabihf
cargo build --release --target riscv64gc-unknown-linux-musl
```

Unit (`ssh root@tailvision-02 -- '…'`, all read only):

```
date; sha256sum /usr/bin/tailvision; pidof tailvision; ps | grep [t]ailvision; uptime      # before and after
tr "\0" " " < /proc/417/cmdline; cat /etc/init.d/S96tailvision; cat /etc/inittab
ls -l /etc/ttyGS0_handler.sh; cat /etc/ttyGS0_handler.sh; cat /etc/console_handler.sh
ls -l /etc/default/; ps | grep -E "[g]etty|[l]ogin"; ls -l /dev/ttyGS0
tr -d "\0" < /proc/device-tree/model; tr "\0" " " < /proc/device-tree/compatible
ls -ld /boot /boot/firmware; mount | grep boot; ls -1 /boot; ls -l /var/log/
cat /var/log/messages* | grep -ic "<pattern>"; dmesg | grep -ic "<pattern>"   # 7 patterns, twice
head -1 /var/log/messages.0; tail -1 /var/log/messages; dmesg | head/tail; grep -c . /var/log/messages*; dmesg | wc -l
cat /var/log/messages.0 /var/log/messages | grep " tailvision: " | …    # target counts, startup-line search
head -3 /var/log/messages.0; grep -m2 " tailvision: .*tailvision::" /var/log/messages.0
cat /boot/tailvision-status.txt; ls -l --full-time /boot/tailvision-status.txt; cat /proc/uptime
ls /sys/kernel/config/usb_gadget/*/functions; cat …/UDC; ls …/configs/*/; cat …/configs/*/strings/0x409/configuration
cat /sys/class/udc/4340000.usb/state /sys/class/udc/4340000.usb/current_speed
od -c /etc/issue; awk (root's /etc/shadow field: empty/locked/hash id only); grep /etc/securetty
awk '{print $22}' /proc/417/stat; uname -a; head -3 /etc/os-release; grep -m3 isa /proc/cpuinfo; ps | grep [s]yslogd
```

Console (`tailvision-02-console`, connected's serial MCP):

```
serial_status
serial_read (3000 ms)                     → nothing
serial_write "" newline=cr                → banner + login prompt
serial_write "x" newline=none             → "x"
serial_write "\x7f" newline=none          → "\x08 \x08"
serial_write "^C" newline=none            → getty respawn, new banner + prompt
serial_pulse_line dtr 1000 ms; serial_read (5000 ms) → nothing
serial_write "" newline=cr                → banner + login prompt
```

## Run / Not run

Run:
- Before/after sha256, PID and uptime of tailvision on the unit (they match).
- The `riscv64gc-unknown-linux-musl` release build at `b1dd22d`. `file` and
  `readelf -A` on it and on the unit's binary (copied from the unit). An
  opcode scan of both.
- The SIGILL, illegal-instruction and crash search in `/var/log/messages*`
  and `dmesg`, at the start and at the end.
- Device-tree model and compatible. The boot-dir evidence, and the syslog
  search for startup lines.
- USB console: a fresh connection, the banner and prompt with a hex view,
  echo and erase, Ctrl-C respawn, DTR drop, and a re-prompt. Read-only
  comparison with `/etc/inittab`, `/etc/ttyGS0_handler.sh`, the repo's
  `deploy/` and `src/gadget.rs`, and the gadget functions and UDC state.
- Host gate (code unchanged): `cargo fmt --check` ok, and
  `cargo clippy --all-targets -- -D warnings` ok. `cargo test` ok: 231 unit
  tests plus 10 other test binaries, 0 failed. Both release cross builds
  (`arm-unknown-linux-musleabihf`, `riscv64gc-unknown-linux-musl`) ok.

Not run:
- **Touch and keyboard:** the console adapter occupies the unit's only USB
  port, so there is no device under test for the HID functions.
- **RSS under load.**
- **Any install, copy to the unit, flash, service restart or reboot.**
  `S96tailvision` was not touched.
- **Any password attempt or login.** No user name was entered at the prompt
  either. So `id`/`tty` on the console, and the handler's double prompt, were
  not exercised.
- **A real TCP-level disconnect and reconnect to the adapter.** The MCP
  server has no close/open call, and the adapter's hostname does not resolve
  on this task machine. A DTR drop and a getty respawn were used instead.
- **Capturing fresh startup lines** (it would need a restart). The current
  run's startup lines had already rotated out of syslog.
- **`objdump`/`llvm-objdump` disassembly:** the image has no RISC-V
  disassembler. The Python opcode scan stood in for it.
- `tailvision --version` on the unit (it would start a second process). The
  unit binary's build commit is therefore unknown.
- Reading `/boot/wifi.sta` or any other credential file.
- tailvision-01 and its console were not used.
