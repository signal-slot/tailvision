# USB touch and keyboard gadget: procedure for the on-board check (not yet run)

> **Nothing in this document was run on a board.** It was written from the
> source, with no device: no Raspberry Pi, no LicheeRV Nano and no device
> under test was used, leased or attached. **The real UDCs have not been
> exercised by any HID check:** neither the Raspberry Pi's `dwc2` nor the
> SG2002's controller (a Synopsys DWC2 core, driven by Sophgo's patched `dwc2`
> driver, see section 1.2). The only run of the gadget code so far is the
> emulation in [hid-gadget-emulation.md](hid-gadget-emulation.md) (qemu
> x86_64, `dummy_hcd`/`dummy_udc`). Every statement in section 3 about how a
> real controller behaves is a **prediction to verify on the board**, not a
> result.

This is the procedure for whoever runs the first real touch and keyboard
check, on a Raspberry Pi Zero W / Zero 2 W (`dwc2`) or a LicheeRV Nano W
(SG2002). Section 2 is the procedure, section 3 lists where a real UDC may
behave differently from `dummy_udc`, and section 4 is the list of verdict
lines the run should report.

## 1. Sources

### 1.1 Source trees read

All fetched without a device into
`$CONNECTED_DEPS_DIR/hid-onboard-src/` (sparse checkouts, nothing under
`/tmp`). Citations below use the labels in the first column.

| Label | Tree | Matches |
|---|---|---|
| **[RPI]** | `github.com/raspberrypi/linux`, branch `rpi-6.18.y` at `0ee8ea6879f3` (Makefile: 6.18.68) | The Pi image runs `6.18.50+rpt-rpi-v6` ([pi-image-qemu-boot.md](pi-image-qemu-boot.md)). The functions cited here were read at 6.18.68; check the line numbers against 6.18.50 if it matters |
| **[SDK]** | `github.com/sipeed/LicheeRV-Nano-Build` at `a4d8622406de` (2026-11-09), `linux_5.10/` (Makefile: 5.10.4) and `build/boards/` | The units run `5.10.4-tag-20261109` ([usb-console-check.md](usb-console-check.md)). This is the commit `lichee/fetch-sdk.sh` clones |
| **[EMU]** | `github.com/gregkh/linux` tag `v6.12.122`: `drivers/usb/gadget/function/f_hid.c`, `drivers/usb/gadget/udc/dummy_hcd.c` | The kernel of the emulated run ([hid-gadget-emulation.md](hid-gadget-emulation.md) §4.1) |

### 1.2 Which controller the SG2002 has

The SG2002's USB 2.0 port is a **Synopsys DesignWare HS OTG (DWC2)** core,
driven by the mainline `dwc2` driver plus Sophgo/CVITEK patches. It is not a
vendor-specific controller driver.

- Device tree: `usb: usb@04340000`, `compatible = "cvitek,cv182x-usb"`,
  `dr_mode = "otg"`, `g-use-dma`, `g-rx-fifo-size = <536>`,
  `g-np-tx-fifo-size = <32>`, `g-tx-fifo-size = <768 512 512 384 128 128>`
  ([SDK] `build/boards/default/dts/sg200x/soph_base.dtsi`). The LicheeRV board
  dts `build/boards/sg200x/sg2002_licheervnano_sd/dts_riscv/sg2002_licheervnano_sd.dts`
  does not override the node.
- Driver match: `{ .compatible = "cvitek,cv182x-usb", .data = dwc2_set_cv182x_params }`
  in [SDK] `linux_5.10/drivers/usb/dwc2/params.c`, which sets
  `g_dma = 1`, `g_dma_desc = 1`, `en_multiple_tx_fifo = true`,
  `speed = DWC2_SPEED_PARAM_HIGH`, `lpm = false`,
  `power_down = DWC2_POWER_DOWN_PARAM_NONE`.
- The role switch `/proc/cviusb/otg_role` that `gadget.rs` writes
  (`OTG_ROLE`, `load_udc`) is created in [SDK]
  `linux_5.10/drivers/usb/dwc2/platform.c` (`CVIUSB_ROLE_PROC_NAME`):
  `role_proc_write()` → `sel_role_hdler()` → `dwc2_set_hw_id()`, which forces
  the ID pin through a pin register (`0xC0` device, `0x40` host).
- Mainline knows the same IP as `sophgo,cv1800b-usb` with
  `dwc2_set_cv1800_params()` ([RPI] `drivers/usb/dwc2/params.c`; that one
  sets `g_dma = false`). The units do not run that kernel.

The UDC names recorded so far, by other docs and not by this one:
`4340000.usb` on the LicheeRV units ([usb-console-check.md](usb-console-check.md),
[lichee-unit-compare.md](lichee-unit-compare.md)), and `20980000.usb` on the
Pi Zero W ([pi-gadget-check.md](pi-gadget-check.md)). The Pi's node is
`usb: usb@7e980000` in [RPI] `arch/arm/boot/dts/broadcom/bcm283x.dtsi`. Its
CPU address, and so the UDC name, depends on the SoC's `ranges`, so a Zero 2 W
may show a different name. Read it from `/sys/class/udc`.

## 2. Procedure

### 2.1 Hardware

1. **Free the unit's USB port.** On the LicheeRV units the USB-C port now
   carries the serial-over-tailnet console adapter, which is the USB host of
   the gadget's CDC ACM function ([usb-console-check.md](usb-console-check.md)).
   Unplug the adapter. From then on the unit's console is gone: reach it over
   Wi-Fi/Tailscale (ssh) and have that working **before** unplugging. On a Pi
   use the port marked **USB**, not **PWR IN**.
2. **Device under test: a Linux host** with `evtest` and/or `python3-evdev`,
   `usbutils` (`lsusb`), and root (or membership of `input`) to read
   `/dev/input/event*`. A desktop or laptop PC is enough. Note its kernel
   version for the report.
3. Cable: micro-B (Pi) or USB-C (LicheeRV) to USB-A, unit to a USB port **on
   the host itself**, with no hub, so that the link speed is the host's.
   Power: the README's setup feeds the unit over this cable. For the
   suspend/unplug steps (2.6) power the unit from **PWR IN** with a Schottky
   diode in the target cable's VBUS line, as the README describes, or the
   unit reboots when the cable goes.
4. Nothing else on the unit's USB port: a UVC webcam there makes the port a
   host, and the gadget is then off.

### 2.2 Start tailvision with the gadget

The gadget is **on by default**. There is no flag that turns it on, only
`--no-gadget`, which turns it off (`src/main.rs`; README "Command line").
The options that change the gadget:

| Option | Effect on the gadget |
|---|---|
| `--no-gadget` | no gadget; must **not** be set |
| `--usb-ethernet`, or the file `usb-ethernet` on the boot partition | adds `ecm.usb0` (CDC ECM) |
| `--usb-console`, or the file `usb-console` on the boot partition | adds `acm.gs0` (CDC ACM, `/dev/ttyGS0`) |

The run has two configurations: **(A) touch + keyboard only**, which is what a
device under test sees by default, and **(B) all four functions**, which is
what the LicheeRV image ships with (`usb-console` on) and the largest endpoint
load (section 3, P1). Switch between them by adding or removing the two
marker files and restarting the service. `configure()` then unbinds,
relinks and rebinds, as the emulation exercised (§5.7 there).

Pi: check that `config.txt` has `dtoverlay=dwc2,dr_mode=peripheral` (added by
`deploy/install.sh`), and that `dwc2` is not loaded before tailvision starts
(`deploy/modprobe-gadget.conf` blacklists it; `load_udc` runs `modprobe dwc2`).
Restart with `systemctl restart tailvision`; the log is in
`journalctl -u tailvision`.

LicheeRV: `/etc/init.d/S96tailvision restart`; the log is in `/var/log/messages`.
`cat /proc/cviusb/otg_role` must read `device` afterwards.
**Caution:** do not leave a half-built gadget with `functions/acm.gs0` while a
getty holds `/dev/ttyGS0`. [lichee-main-check-02.md](lichee-main-check-02.md)
recorded that the rebuild then blocks in `D` state until the tty is closed.

On the unit, record:

```sh
ls /sys/class/udc                                  # the UDC name
cat /sys/class/udc/*/state /sys/class/udc/*/current_speed
G=/sys/kernel/config/usb_gadget/tailvision
cat $G/UDC; ls $G/configs/c.1; cat $G/configs/c.1/strings/0x409/configuration
cat $G/functions/hid.touch/report_length $G/functions/hid.keyboard/report_length   # 5, 8
ls -l /dev/hidg*
# the log line: "USB gadget bound udc=... touch=/dev/hidg0 keyboard=/dev/hidg1"
# with debugfs mounted (root), the dwc2 core's view (section 3):
D=/sys/kernel/debug/usb/$(ls /sys/class/udc | head -1)
cat $D/hw_params $D/params $D/fifo
```

### 2.3 Device-under-test side

Before any input, on the host:

```sh
lsusb -d 1d6b:0104                 # present
lsusb -d 1d6b:0104 -v              # speed, interfaces, bInterval, wMaxPacketSize (P2, P3)
dmesg | grep -i -e 1d6b -e hid-generic -e 'Signal Slot'
grep -A8 'Signal Slot' /proc/bus/input/devices      # two devices: touch and keyboard
```

The input devices' name is "Signal Slot Inc. tailvision" (manufacturer
"Signal Slot Inc." from `build`, product `PRODUCT_NAME` from `src/main.rs`).
Then start one reader per device and leave them running for the whole of
2.4: `evtest /dev/input/eventN` (two terminals), or python-evdev:

```python
# python3 -I read.py  (prints every event of both tailvision input devices)
import evdev, selectors
devs = [evdev.InputDevice(p) for p in evdev.list_devices()]
devs = [d for d in devs if (d.info.vendor, d.info.product) == (0x1d6b, 0x0104)]
sel = selectors.DefaultSelector()
for d in devs:
    print(d.path, d.name, d.capabilities(verbose=True, absinfo=True))
    sel.register(d, selectors.EVENT_READ)
while True:
    for key, _ in sel.select():
        for e in key.fileobj.read():
            print(key.fileobj.path, e.timestamp(), evdev.categorize(e))
```

Keep the readers open: usbhid only polls the interrupt endpoint while
something has the device open (the emulation doc's §5.8 note). Optional:
`modprobe usbmon` and read `/sys/kernel/debug/usb/usbmon/<bus>u` to see each
interrupt transfer and its timing (P3, P4).

**Expected values** are those of the emulated run. Do not copy them here, take
them from [hid-gadget-emulation.md](hid-gadget-emulation.md): §5.1 (drivers,
event types, `BTN_TOUCH` only, no `INPUT_PROP_DIRECT`), §5.2 (`ABS_X`/`ABS_Y`
0..32767, fuzz/flat/resolution 0), §5.3/§5.4 (`BTN_TOUCH` 1 at the down
position, 0 at the up position, `MSC_SCAN` 0xd0042, values exactly as sent),
§5.5 (key codes, and `KEY_LEFTSHIFT` pressed around exactly the 47 shifted
characters) and §5.6 (named keys and modifiers, including the split SYN of
four modifiers + a key).

### 2.4 Driving tap, swipe, type_text, press_key

Through the unit's MCP endpoint `/mcp` with the bearer key (README
"Registering with Claude Code"; [mcp-client-check.md](mcp-client-check.md)
shows the raw `curl` session). The tools' parameters are in the README
("MCP tools"). `tap` and `swipe` need the screen position, so call
`take_screenshot` first: with a screen in view, or with `manual_corners` so
that the mapping is fixed for the whole run. Without it they answer "call
take_screenshot first".

The tool replies carry the exact digitizer values that were sent
(`src/main.rs`): `tap` → `tapped (x, y) → digitizer (X, Y), held N ms`,
`swipe` → `swiped (X1, Y1) → (X2, Y2) over N ms`, `type_text` →
`typed N of M characters`, `press_key` → `pressed K (modifiers 0xMM)`. The
digitizer pair in the reply is the expected `ABS_X`/`ABS_Y`, so the comparison
does not depend on how well the screen was detected.

1. `tap` at the screenshot's four corners `(0,0)`, `(w,0)`, `(0,h)`, `(w,h)`
   and at its centre (`w`×`h` = the size of the screenshot). Per tap: one
   `BTN_TOUCH` 1 frame with the reply's (X, Y), one `BTN_TOUCH` 0 frame at the
   same place. The corners should give 0 and 32767 (see `to_digitizer`); the
   reply decides. One `tap` with `hold_ms=800`: the time between down and up
   on the host is about 0.8 s.
2. `swipe` corner to corner and a short one, `duration_ms` 200 and 1000:
   `BTN_TOUCH` 1 once at the start, `steps` = `duration_ms/16` clamped to
   4..120 positions moving monotonically to the end, the last one equal to the
   end, `BTN_TOUCH` 0 once (as §5.4 there). Note the time between frames (P3).
3. `type_text` of all 95 printable ASCII characters plus `\t` and `\n`, as
   one string, into a reader that does not interpret it (focus on a terminal
   that is not a shell, or only read evdev). The reply must say
   `typed 97 of 97 characters`; the events as in §5.5 there.
4. `press_key`: every name in §5.6 there, and `c` with `ctrl+shift`, `tab`
   with `alt`, `r` with `gui`, `f5` with `ctrl+alt+shift+gui`. Avoid
   `capslock` (the host answers with an LED output report, see P2) and
   `printscreen` (SysRq) unless that is what is being tested.

Do 1–4 in configuration (A), then again, briefly (one tap, Enter), in
configuration (B).

### 2.5 Rebuild and teardown on the real UDC

Repeat the cases of §5.7 there that the service can reach without a code
change. Restart with the same options: no re-enumeration, the host's input
devices stay. Restart with the marker files added, then removed: unbind and
rebind, the host sees the device go and come back. After each, one tap and
one Enter must arrive. Record `cat /sys/class/udc/*/state` after each step
and the time from restart to `configured`.

### 2.6 Host absent, unplugged, suspended

These are the cases where the real UDCs differ most (P5, P6). For each one,
call `tap` once and record the tool's reply (the error text and how long it
took) and the unit's CPU use while it ran (`top`):

1. cable unplugged (unit powered from PWR IN);
2. cable plugged, host powered off, or the port disabled
   (`echo 0 > /sys/bus/usb/devices/<port>/authorized` on the host);
3. host suspended (`systemctl suspend` on the host), or only the device
   suspended: `echo auto > /sys/bus/usb/devices/<dev>/power/control` on the host
   with the readers closed;
4. after each: plug back / resume, then one tap and one Enter arrive, and no
   touch or key is left pressed on the host.

## 3. Where the real UDCs may differ from dummy_udc (predictions)

Each point is a **prediction from source, to verify on the board**. None of
them has been observed by this document. "Check" says what to read in the run.

**P1. Endpoints and FIFOs with HID + ECM + ACM.** *Prediction.*
Endpoint demand: each `hid.*` function takes an interrupt IN **and** an
interrupt OUT endpoint, because `gadget.rs` does not write `no_out_endpoint`
and the default is to use an OUT endpoint. In [RPI] and [EMU]
`drivers/usb/gadget/function/f_hid.c`, `hidg_bind()` calls
`usb_ep_autoconfig()` for the OUT descriptor when `use_out_ep`, and
`hidg_alloc()` sets `use_out_ep = !opts->no_out_endpoint`. In [SDK]
`linux_5.10/drivers/usb/gadget/function/f_hid.c` `hidg_bind()` there is no
such option and the OUT endpoint is always allocated. ECM and ACM each add a
notify interrupt IN, a bulk IN and a bulk OUT. So configuration (A) needs 2 IN +
2 OUT, and (B) needs **6 IN + 4 OUT** besides ep0.
- `dummy_udc` has a fixed table of endpoints (`ep_info[]` in [EMU]
  `dummy_hcd.c`) and no FIFO RAM at all, so it cannot run out of FIFO.
- `dwc2` in dedicated-FIFO mode gives **each IN endpoint its own TX FIFO**,
  and it does so in `dwc2_hsotg_ep_enable()` ([RPI] and [SDK]
  `drivers/usb/dwc2/gadget.c`: "we must give each IN EP a unique tx-fifo",
  picks the smallest free FIFO ≥ `maxpacket`, else `-ENOMEM` "No suitable
  fifo found"). The count of FIFOs is `dwc2_hsotg_tx_fifo_count()`:
  `num_dev_in_eps` when `en_multiple_tx_fifo`, else `num_dev_perio_in_ep`.
  `dwc2_hsotg_ep_enable()` runs when the host sets the configuration, not
  when the UDC is bound. So a shortage would show as a failed enumeration on
  the host, while the UDC write in `configure()` still succeeds.
  An endpoint-number shortage, by contrast, fails in `usb_ep_autoconfig()` at
  bind, and the `UDC` write returns an error ("bind gadget to the UDC" in the
  log).
- SG2002: the dts gives 6 TX FIFOs of 768, 512, 512, 384, 128, 128 words
  ([SDK] `soph_base.dtsi`, above). That is exactly 6 IN endpoints for (B),
  with no spare. The smallest, 128 words (512 bytes), still holds a
  high-speed bulk packet. Pi: the overlay gives 7 TX FIFOs
  (`g-tx-fifo-size = <512 512 512 512 512 256 256>`, [RPI]
  `arch/arm/boot/dts/overlays/dwc2-overlay.dts`). Whether the hardware has
  that many (`num_dev_ep`, `dev_ep_dirs`, `en_multiple_tx_fifo` in GHWCFG*)
  is not in the source; it is in debugfs `hw_params`.
- A hint, not a verification: [usb-console-check.md](usb-console-check.md)
  recorded the LicheeRV gadget with all four functions in state `configured`
  at full speed under the ESP32-S3 console adapter, so at FS the SG2002 took
  all 6 IN endpoints. No HID report was read there, and nothing at high speed.
- Check: `hw_params` (`num_dev_ep`, `dev_ep_dirs`, `en_multiple_tx_fifo`),
  `fifo` and the per-endpoint files in `/sys/kernel/debug/usb/<udc>/`; `dmesg`
  on the unit for "No suitable fifo found"; on the host, `lsusb -v` lists all
  interfaces of (B) and every function works (one tap, one Enter, `ttyACM*`,
  the `cdc_ether` interface).

**P2. Max packet size against `report_length`.** *Prediction.*
`f_hid.c` `hidg_bind()` sets `wMaxPacketSize` of both HID endpoints to
`report_length` ([RPI], [SDK], [EMU]). `gadget.rs` writes 5 (touch) and 8
(keyboard), so the endpoints are 5 and 8 bytes. `dwc2_hsotg_ep_enable()` /
`dwc2_hsotg_set_ep_maxpacket()` accept any size up to 1024 for non-ep0
endpoints ([RPI], [SDK] `gadget.c`), so 5 and 8 should be accepted. Points
that can differ:
- `f_hidg_write()` truncates a write to `report_length`
  (`count = min_t(unsigned, count, hidg->report_length)`) on all three
  kernels. `gadget.rs` writes exactly 5 or 8, so no short write is expected.
- ZLP: [RPI] and [EMU] `f_hidg_write()` set `req->zero = 1`, so a report of
  exactly `wMaxPacketSize` bytes (always, here) is followed by a zero-length
  packet. `dwc2_hsotg_start_req()` sets `send_zlp` for that case ([RPI]
  `gadget.c`), and `dummy_hcd` does the same (`req->req.zero && to_host` in
  `transfer()`, [EMU]). The emulation passed with this. [SDK] `f_hidg_write()`
  sets `req->zero = 0`: no ZLP on the LicheeRV. Expected effect: none on the
  events, but each report may take two polls on the Pi (P3).
- The touch OUT endpoint has a 5-byte max packet, not a multiple of 4.
  `dwc2` has a special path for "Interrupt OUT EP with mps not multiple of 4"
  in descriptor DMA (`dwc2_gadget_get_chain_limit()`,
  `dwc2_gadget_fill_nonisoc_xfer_ddma_one()`, [RPI]/[SDK] `gadget.c`), and the
  SG2002 sets `g_dma_desc = 1` ([SDK] `params.c`). The touch descriptor has
  no output report, so the host should never send there. The keyboard OUT
  endpoint (8 bytes) does receive the LED report. `gadget.rs` never reads
  `/dev/hidg1`, so after the first LED change the f_hid OUT queue may stay
  full (same on `dummy_udc`). That is why `capslock` is avoided in 2.4.
- Check: `lsusb -v`: `wMaxPacketSize 0x0005` and `0x0008`, two endpoints
  per HID interface; usbmon: a 0-byte IN completion after each report on the
  Pi, none on the LicheeRV.

**P3. bInterval and polling.** *Prediction.*
`bInterval` is 4 at high speed and 10 at full speed for both HID endpoints:
fixed in [SDK] and [EMU] `f_hid.c` (`hidg_hs_in_ep_desc` /
`hidg_fs_in_ep_desc`, "FIXME"), and the default of the configfs `interval`
attribute in [RPI] `f_hid.c` `hidg_bind()`, which `gadget.rs` does not write.
At high speed that is 2^(4−1) = 8 microframes = 1 ms; `dwc2_hsotg_ep_enable()`
stores `hs_ep->interval = 1 << (bInterval − 1)` for interrupt endpoints at
high speed ([RPI], [SDK] `gadget.c`). At full speed it is 10 ms. A full-speed
link is plausible: the ESP32-S3 adapter enumerated the SG2002 at full speed
([usb-console-check.md](usb-console-check.md)), and [pi-gadget-check.md](pi-gadget-check.md)
recorded a bus reset to full speed on the Pi. `dummy_hcd` ignores the
interval ("FIXME is it urb->interval since the last xfer? this almost
certainly polls too fast", `transfer()` in [EMU] `dummy_hcd.c`), so the
emulation says nothing about timing.

`gadget.rs` holds one report in flight and waits for it before the next. At
full speed each report may then take up to 10 ms, or 20 ms with the ZLP of
P2. `type_text` sleeps only 12 ms between reports, so it would slow down to
the poll rate: about 97 × 2 reports × 10–20 ms, so 2–4 s for the full ASCII
string. It should not lose keys. Check: `current_speed` on the unit,
`bInterval` in `lsusb -v`, the time between frames in the evdev timestamps
for `swipe` and `type_text`, the duration of the `type_text` call.

**P4. Bind/unbind and UDC discovery.** *Prediction.*
- Discovery: `udc_name()` takes the first entry of `/sys/class/udc`. Each
  board has one `dwc2` node (one `usb@` node in [RPI] `bcm283x.dtsi` and in
  [SDK] `soph_base.dtsi`), so there is one entry. On the Pi it appears only
  after `modprobe dwc2` (blacklisted in `deploy/modprobe-gadget.conf`). On
  the SG2002 `dwc2` is built in with `dr_mode = "otg"`, so the UDC exists
  from boot even while `otg_role` says `host`
  ([SDK] `platform.c` `dwc2_driver_probe()` registers the gadget side unless
  `dr_mode` is host). `load_udc` therefore finds it at once and binds right
  after its `otg_role` write. `role_proc_write()` returns `count` even for an
  unknown word (the result of `sel_role_hdler()` is ignored), so a wrong
  write would not fail.
- Binding: the configfs `UDC` write goes through
  `gadget_dev_desc_UDC_store()` ([RPI] `drivers/usb/gadget/configfs.c`).
  The gadget driver has `match_existing_only = 1`, and
  `usb_gadget_register_driver_owner()` ([RPI] `drivers/usb/gadget/udc/core.c`)
  returns `-EBUSY` "couldn't find an available UDC or it's busy" for an
  unknown or busy UDC. A bare newline unbinds. This is the same core code as
  on `dummy_udc`. What differs is the controller's connect, disconnect and
  reset timing. The Pi's `dr_mode=peripheral` with the deferred `modprobe`
  exists because a bound `dwc2` with no gadget made the host power-cycle the
  port (`src/gadget.rs` header comment).
- State: `/sys/class/udc/<udc>/state` (`state_show()`, [RPI] `core.c`).
  `dummy_udc.0` kept reading "configured" after unbind in the emulation
  (§5.7 there), so on a real UDC check that it goes to "not attached" after
  unbind and back to "configured" after the host enumerates.
- Check: the times and states recorded in 2.5, and `dmesg` on both sides.

**P5. Writes to /dev/hidgN with no configured host.** *Prediction.*
This depends on the **kernel's f_hid**, not on the UDC, and the two boards
run different ones. `gadget.rs` opens the node `O_NONBLOCK`, retries on
`EAGAIN` after `poll(POLLOUT)` until `REPORT_TIMEOUT` (2 s), and fails on any
other error (`send_within`).
- Pi ([RPI] `f_hid.c` `f_hidg_write()`): before `SET_CONFIGURATION`, after a
  disconnect, or after unbind (`hidg_disable()` sets `hidg->req = NULL`), the
  write returns **`-ESHUTDOWN` at once** ("Cannot send after transport
  endpoint shutdown", os error 108). The tool fails immediately. This matches
  what [pi-gadget-check.md](pi-gadget-check.md) recorded on a Pi whose UDC
  was "not attached".
- LicheeRV ([SDK] `f_hid.c`): `hidg_bind()` and `hidg_disable()` leave
  `write_pending = 1` and there is no `hidg->req` check before the wait. The
  non-blocking write returns **`-EAGAIN`**, `f_hidg_poll()` reports no
  `POLLOUT`, and `gadget.rs` gives up after 2 s with "timed out after 2000 ms".
  So the same situation should fail after 2 s instead of at once.
- `dummy_udc` (emulation): with the cable "unplugged" `dummy_queue()` returns
  `-ESHUTDOWN` (`!is_enabled(dum_hcd)`, [EMU]). This was not exercised there.
- Short writes: none expected; see P2.
- Check: step 2.6.1–2 replies and their durations.

**P6. Host suspended: no remote wakeup, and a busy loop on dwc2.** *Prediction.*
- On `dwc2`, `dwc2_hsotg_ep_queue()` refuses new requests while the bus is
  suspended: `if (hs->lx_state != DWC2_L0) return -EAGAIN;`
  ([RPI], [SDK] `gadget.c`). `lx_state` becomes `DWC2_L2` in
  `dwc2_handle_usb_suspend_intr()` (`core_intr.c`). `f_hidg_write()` then
  clears `write_pending` and returns `-EAGAIN`, so `f_hidg_poll()` reports
  `POLLOUT` at once. `send_within` would then spin through write → `EAGAIN`
  → poll → write for the whole 2 s and fail with "timed out", at about 100 %
  of one core, and drop the report. [RPI] also calls
  `dwc2_wakeup_from_lpm_l1()` for L1 (LPM) first; the SG2002 sets `lpm = false`.
- `dummy_udc` does not check suspend in `dummy_queue()` ([EMU]): the request
  is queued, the next write waits on `write_pending`, and the report would be
  delivered late, on resume. So the emulation cannot show this case.
- Remote wakeup: `gadget.rs` does not write `configs/c.1/bmAttributes`, so it
  keeps the default `USB_CONFIG_ATT_ONE` (0x80, no remote-wakeup bit;
  `config_desc_make()` in [RPI] `configfs.c`). The [SDK] f_hid has a vendor
  option `wakeup_on_write` that calls `usb_gadget_wakeup()`, and the [SDK]
  `dwc2` has a `dwc2_hsotg_wakeup()` gadget op; [RPI] `dwc2` has no `.wakeup`
  op. `gadget.rs` sets neither, so neither board should wake a suspended host,
  and taps and keys fail until the host resumes by itself.
- Check: step 2.6.3. The tool's error and time, the unit's CPU during the
  call, and whether the host woke up (it should not).

**P7. Peripheral mode: dr_mode and dtoverlay.** *Prediction.*
- Pi: the `dwc2` overlay sets `dr_mode = "otg"` unless the `dr_mode`
  parameter overrides it ([RPI] `arch/arm/boot/dts/overlays/dwc2-overlay.dts`,
  `__overrides__`; README entry in `arch/arm/boot/dts/overlays/README`). The
  install adds `dtoverlay=dwc2,dr_mode=peripheral`. `dwc2_get_dr_mode()`
  ([RPI] `drivers/usb/dwc2/platform.c`) can still force a different mode if
  the hardware or build is host-only ("Configuration mismatch. dr_mode forced
  to ..."). With plain `otg` the role would follow the ID pin, which a
  normal micro-B cable leaves floating (device), so the cable should not
  matter with `peripheral`.
- SG2002: `dr_mode = "otg"` in the dts, role forced through `otg_role` (1.2).
  The switch is made by `dwc2_set_hw_id()` writing the ID override. The mode
  change itself runs from the ID-change interrupt
  (`dwc2_handle_conn_id_status_change_intr()` in [SDK] `core_intr.c`,
  `dwc2_conn_id_status_change()` in [SDK] `hcd.c`). That is the "restart" the
  comment in `load_udc` avoids repeating.
- `dummy_udc` has no roles: the emulation took neither the `modprobe dwc2`
  nor the `otg_role` branch of `load_udc` (§1 there).
- Check: Pi: `dmesg | grep -i dwc2` (no "dr_mode forced"),
  `/sys/kernel/debug/usb/<udc>/dr_mode`. LicheeRV: `cat /proc/cviusb/otg_role`
  before and after tailvision starts, and that a restart with the role
  already `device` does not drop the bound gadget (2.5).

## 4. Verdict checklist

The on-board run should report each line below as **PASS**, **FAIL** (with
what was seen), or **NOT RUN** (with why), and name the board, its kernel
(`uname -r`), the UDC name, the link speed, the host and its kernel, and the
tailvision commit and binary sha256.

1. Board, kernel, UDC name (`/sys/class/udc`), `current_speed`, host and its kernel.
2. Gadget bound: log line `USB gadget bound udc=... touch=/dev/hidgN keyboard=/dev/hidgM`, `UDC` file, `state` = configured.
3. Host enumeration in (A): `lsusb` shows `1d6b:0104`, `hid-generic` for both interfaces, two input devices "Signal Slot Inc. tailvision".
4. Descriptors on the host: `wMaxPacketSize` 5 / 8, `bInterval` (value and speed), endpoints per interface (P2, P3).
5. Touch capabilities: `ABS_X`/`ABS_Y` min 0, max 32767, fuzz/flat/res 0; `BTN_TOUCH` only, no `BTN_TOOL_FINGER`; property list (as emulation §5.1–5.2).
6. Taps: every tap gives `BTN_TOUCH` 1 at the reply's (X, Y) and `BTN_TOUCH` 0 there; corners reach 0 and 32767; nothing outside 0..32767.
7. Long press: down-to-up time ≈ `hold_ms`.
8. Swipe: one down, monotonic intermediate positions ending exactly at the end point, one up; frame spacing in ms (P3).
9. `type_text` of the 97 characters: reply `typed 97 of 97`, every `KEY_*` as emulation §5.5, `KEY_LEFTSHIFT` around exactly the 47 shifted characters, no autorepeat, total duration (P3).
10. `press_key`: every named key and the four modifier combinations as emulation §5.6.
11. No stuck touch or key on the host at the end (`evtest --query` or the last events).
12. (B) all four functions: enumeration, `ttyACM*` and `cdc_ether` on the host, one tap and one Enter work; no "No suitable fifo found" on the unit; `hw_params`/`fifo` recorded (P1).
13. Rebuild paths: restart with the same options (no re-enumeration), with options changed (re-enumeration), `state` after each, time to `configured` (P4).
14. No host / unplugged: the tool's error text and time to fail, for comparison with P5 (ESHUTDOWN at once on the Pi, a 2 s timeout on the LicheeRV).
15. Host suspended: error text, time, CPU use during the call, the host not woken (P6).
16. After replug/resume: tap and Enter work again without restarting tailvision.
17. Peripheral mode: Pi `dtoverlay` line and no "dr_mode forced"; LicheeRV `otg_role` before/after (P7).
18. For each of P1–P7: **confirmed** or **refuted**, with the line of evidence.

## 5. Not covered here

Windows, macOS, Android and iOS hosts; the console login on `ttyGS0` itself;
the Ethernet link beyond the interface appearing; power and VBUS behaviour
beyond the unplug step; the mapping from screenshot pixels to the device's
display pixels (see [pi-gadget-check.md](pi-gadget-check.md) §5 for that
chain).
