# Pi Zero check of the USB setup console (procedure)

Status: **not run on a Pi** (only the host dry run below). The farm has no Raspberry Pi Zero, so the USB setup
console (`src/setup_console.rs`, on the gadget serial port `/dev/ttyGS0`) has
been checked on the host and on a LicheeRV Nano, never on a Pi. This is the
procedure for the day a Pi Zero joins. Every step has an expected result; the
results table at the end is empty and stays empty until someone runs it.

Names used below: `<name>` is the unit's hostname (the name given at
build time or on the console); `<tty>` is the host's `/dev/ttyACM*`.
The marker file is `/boot/firmware/usb-console` on a Pi (`board::boot_file`
in `src/board.rs`; the Lichee falls back to `/boot`). The service is
`tailvision.service` (`deploy/tailvision.service`).

## 0. Prerequisites

- A Pi Zero W or Zero 2 W with an image from `deploy/build-image.sh`, built
  with `PASSWORD` set and `USB_CONSOLE` empty (`deploy/image.env.example`).
  `PASSWORD` is needed for step 5 (login mode); an empty `USB_CONSOLE` means
  no `usb-console` marker, so the port carries the setup console.
- A USB **data** cable from the Pi's data port (not the power-only port) to a
  host with Chrome or Edge. The host's user can open `/dev/ttyACM*`
  (group `dialout` or similar).
- Another way into the unit (Wi-Fi + ssh, or the HDMI/UART console) to read
  logs, because steps 5-7 use the USB port itself. Do not run join or rename
  on a unit that must stay reachable.

Expected: the unit boots and `systemctl is-active tailvision` prints `active`.

## 1. Enumeration (host)

1. Plug the cable in. On the host: `lsusb -v -d <vid:pid> | grep -i -e iProduct -e iConfiguration`
   (find the device with `lsusb`; its product is `tailvision`, `PRODUCT_NAME`
   in `src/main.rs`).
2. `dmesg | tail`, then `ls /dev/ttyACM*`.
3. On the Pi: `journalctl -u tailvision | grep 'USB setup console ready'`.

Expected: the device shows configuration `touch + keyboard + console`
(`Extra::configuration` in `src/gadget.rs`); dmesg shows `cdc_acm` binding a
`ttyACM*`; the tailvision log has the line `USB setup console ready` (logged
once by `setup_console::run`, `src/setup_console.rs`).

## 2. The gadget on the Pi

On the Pi (ssh):

```
ls /sys/kernel/config/usb_gadget/*/configs/c.1/
ls -l /dev/ttyGS0
cat /proc/cmdline
grep dwc2 /boot/firmware/config.txt
```

Expected: `c.1` holds `acm.gs0` next to the HID functions (`hid.*`); `/dev/ttyGS0`
exists; `/proc/cmdline` contains `modprobe.blacklist=dwc2` (tailvision loads
dwc2 itself, `deploy/modprobe-gadget.conf`, `src/gadget.rs`); `config.txt` has
`dtoverlay=dwc2,dr_mode=peripheral` (written by `deploy/build-image.sh`).

## 3. No competing getty

On the Pi: `systemctl is-active serial-getty@ttyGS0`, `sudo fuser -v /dev/ttyGS0`.

Expected: `inactive` (the unit is only started in login mode,
`start_console_login` in `src/gadget.rs`); `fuser` lists only `tailvision`.
A getty or any other process on the port means the OS started one by itself
(open risk 2) and the console's input is split between two readers.

## 4. Setup console, read-only

From the host, with `<tty>` from step 1. Use a tool that does not hold the
port exclusively against step 4c (close the terminal program first).

a. **JSON protocol.** The commands are `status` and `scan` (and `wifi`,
   `hostname`, `login`, which change state; not run here), one JSON object
   per line with an optional `id`:

   ```
   stty -F <tty> raw -echo
   printf '{"cmd":"status","id":1}\n' > <tty> &  cat <tty>   # Ctrl-C after the reply
   printf '{"cmd":"scan","id":2}\n'   > <tty> &  cat <tty>
   printf '{"cmd":"reboot","id":3}\n' > <tty> &  cat <tty>
   ```

   Expected: one reply line per request, carrying the same `id` and `"ok":true`
   with the unit's state in a `state` object for `status` (product, version,
   hostname, wifi, tailscale, login, `mcp_add`); a `networks` list (each
   `ssid`, `signal`, `secure`), strongest first and without duplicate SSIDs,
   for `scan` (the Zero's radio finds the networks in range; an empty list in
   an RF-quiet room is not a failure); for the unknown command `id` 3 and
   `"ok":false` with the error text ``bad command: unknown variant `reboot`,
   expected one of `status`, `scan`, `wifi`, `hostname`, `login` ``. Replies
   never contain a Wi-Fi password. Lines end in `\r\n`; a line that is not
   JSON is not an error reply but a typed command (`unknown command ...`).

b. **Guided terminal flow, up to the name prompt only.** Open a terminal
   program on `<tty>` (`screen <tty> 115200`), press Enter.

   Expected: a `=== tailvision setup ===` banner, the status text
   (`tailvision <name> (<version>)`, `Wi-Fi: ...`, `Tailscale: ...`), then
   `Name of this unit [<current>]:`. Press Enter with nothing typed (keeps the
   name); the next prompt is `Keep this Wi-Fi network? [Y/n]` when the unit is
   on Wi-Fi (otherwise the network list), and **Ctrl-C** there stops and
   returns to the idle prompt (echoed `^C`). Do not go on to Wi-Fi or the
   login on a unit you cannot afford to lose. At the idle prompt (before
   Enter, or after Ctrl-C; no prompt text is printed), `help` lists the
   commands and `status` prints the status text again; neither works at the
   name prompt (the typed word would be taken as the new name).

c. **The setup page.** Open <https://signal-slot.github.io/tailvision/> in
   Chrome or Edge, press connect, choose the `tailvision` port.

   Expected: the page shows the unit's name, Wi-Fi and Tailscale state
   without errors, and the network list after a scan. Do not press join or
   rename.

Join and rename (the `wifi` and `hostname` commands, or the rest of the
guided flow) only on a unit that may go offline or change its tailnet name.

## 5. Login mode

On the Pi:

```
sudo touch /boot/firmware/usb-console
sudo systemctl restart tailvision
systemctl is-active serial-getty@ttyGS0
```

Then on the host open `<tty>` and press Enter; send `{"cmd":"status"}`.

Expected: `serial-getty@ttyGS0` is `active`; the host sees `<name> login:`;
the JSON `status` line gets **no JSON reply** (the setup console is not
started in login mode, `src/main.rs` spawns `start_console_login` instead of
`setup_console::run`). The gadget configuration stays `touch + keyboard +
console`. Log in with the image's `PASSWORD` to confirm.

Then remove the marker and restart:

```
sudo rm /boot/firmware/usb-console
sudo systemctl restart tailvision
systemctl is-active serial-getty@ttyGS0
```

Expected: the setup console answers `status` again and no login shares
`ttyGS0`. When the setup console starts, `stop_ttygs0_getty` (`src/main.rs`,
spawned before `setup_console::run` in the `UsbSerialRole::Setup` arm) runs
`systemctl is-active --quiet serial-getty@ttyGS0.service` and, if it is
active, `systemctl stop` on it. Check the log:

```
journalctl -u tailvision -b | grep -E 'serial-getty|USB serial port'
systemctl is-active serial-getty@ttyGS0
```

* The getty from step 5a was stopped by the unit: the log has
  `stopped serial-getty@ttyGS0.service for the setup console`, and
  `is-active` prints `inactive`.
* A login process still on the port after that (any `getty`, `agetty` or
  `login` with `/dev/ttyGS0` open, found through `/proc`) gets SIGTERM and
  the log has `stopped a login holding the USB serial port` with its `pid`.
  This normally does not show on the Pi, since stopping the unit already
  ended the `agetty`.
* About 2 s after that (ten checks 200 ms apart) the unit logs
  `a login still holds the USB serial port` if a stopped pid is still there.
  That is a failure: record it, run `sudo systemctl stop
  serial-getty@ttyGS0`, and continue.
* The warnings `systemctl stop serial-getty@ttyGS0.service failed` and
  `could not stop a login on the USB serial port` also count as failures.

Tests: `usb_serial_role_covers_every_combination` and
`usb_serial_role_named_cases` (`src/main.rs`) pin which role the unit takes
(login wins over the setup console; `--no-usb-setup` gives a login only with
the marker or `--usb-console`); `login_pids_holding_picks_only_logins_on_the_port`
pins the `/proc` scan. The `systemctl` stop and the log lines themselves have
no test, so this step is where they are first seen on a Pi. With the Pi's
`deploy/tailvision.service` (`Restart=always`, no `ttyGS0` directive) the
restart in step 5b is a fresh start, so the marker is read again.

## 6. `--no-usb-setup`

Add `--no-usb-setup` to the unit's `ExecStart` (a drop-in:
`sudo systemctl edit tailvision`), with no `usb-console` marker, and restart.

Expected: on the host the configuration is `touch + keyboard` (no
`console`), no new `/dev/ttyACM*`; on the Pi `acm.gs0` is not under
`configs/c.1` and `/dev/ttyGS0` does not exist; the log has no
`USB setup console ready`. Remove the drop-in and restart afterwards.

## 7. Boot race

Reboot the Pi with the cable already plugged in
(`sudo reboot`), then:

```
journalctl -b -u tailvision | grep -e 'USB setup console ready' -e 'did not appear'
dmesg | tail -n 40      # on the host
```

Expected: the host sees one enumeration of the device (one connect, no
repeated disconnect/reconnect cycle); the log has `USB setup console ready`
and **no** `did not appear` warning (that one comes from
`console_login` in `src/gadget.rs` and is only possible in login mode).
`setup_console::run` itself polls for the node every two seconds, so a late
ttyGS0 is not an error.

## 8. Restore

Put the unit back as it was before step 0: the marker present or absent as
recorded, no drop-in, `systemctl is-active tailvision` is `active`, and
`serial-getty@ttyGS0` is in the state of step 3.

Expected: `http://<name>/mcp` answers (an MCP endpoint replies, for example
with a JSON-RPC error to a plain GET, rather than a connection failure) and
ssh to the unit works.

## Open risks

1. **ttyGS0 appearing.** The node exists only once the gadget is bound.
   `setup_console::run` polls every two seconds without limit, but in login
   mode `console_login` waits 20 x 500 ms and then only logs `did not appear`.
   On a slow Zero (W) the gadget may take longer than ten seconds; step 7
   looks for this.
2. **The OS starting a getty by itself.** On Raspberry Pi OS systemd's
   `getty-generator` may start `serial-getty@ttyGS0` when the node appears
   (a `console=ttyGS0` on the kernel command line or a udev tag does it). The
   getty and the setup console would then read the same port. Step 3 checks
   it.
3. **The getty staying up after the marker goes.** Handled in code:
   when the setup console starts, `stop_ttygs0_getty` stops an active
   `serial-getty@ttyGS0.service` and SIGTERMs any `getty`/`agetty`/`login`
   holding `/dev/ttyGS0`, and warns `a login still holds the USB serial port`
   if one is still there after about 2 s (`src/main.rs`; the role choice and
   the `/proc` scan are unit-tested, see step 5). Still needing a Pi: that
   `systemctl stop` really frees the port on Raspberry Pi OS, that the log
   lines appear as quoted, and that nothing restarts the getty afterwards
   (risk 2). The stop happens once, at start; a getty that something starts
   later is not stopped. With `--no-usb-setup` the stop does not run at all.
4. A host terminal program that stays open on `<tty>` (ModemManager probing
   the port is the usual one) can swallow replies; stop ModemManager or
   use `stty -F <tty> raw -echo` first.

## Host dry run (2026-12)

Run on the host, not a Pi: the debug test binary's setup console served on a
pty (`serve_on_external_pty`, the seam in `src/setup_console.rs`, run as in
`serve_path`'s doc) with fake `nmcli`, `hostnamectl`, `hostname`, `wpa_cli`,
`wpa_supplicant` and `tailscale` first on `PATH`
(`docs/setup-page-browser-check.md` §2.2). Join and rename reached only the
fakes (argv log: `nmcli con add/up/delete`, `hostnamectl set-hostname`).
Host artefact: under `cfg(test)` the crate never runs a `tailscale` from
`PATH`, so Tailscale reads `unavailable` in JSON and the guided flow's
tailnet step prints `Tailscale: spawn tailscale: No such file or directory`.

| Step | Class | Result |
|------|-------|--------|
| 0 Prerequisites | Pi-only | image, cable, ssh: not run. |
| 1 Enumeration | Pi-only | `lsusb`, `cdc_acm`, `iConfiguration` text not run. Source check only: `Extra::configuration` gives `touch + keyboard + console`; `USB setup console ready` is logged by `serve_path` (`tty` field). |
| 2 Gadget | Pi-only | not run. |
| 3 Competing getty | Pi-only | not run. |
| 4a JSON | run on host | `status` id 1: `ok:true`, `state` with all listed fields. `scan` id 2: `home` (80), `cafe` (70, open), `attic` (65): deduped, strongest first, empty SSID dropped. `reboot` id 3: `"ok":false` with the error text now quoted in 4a. String id `"abc"` echoed; no id gives a reply without `id`. `wifi` join: `ok:true`, `internet:true`; `hostname` rename: `state.hostname` changes; invalid name `-bad-`: `ok:false`, id 8. The PSK appears in no reply. Doc corrected: `state` object, error text, `\r\n`, non-JSON line. |
| 4b Guided flow | run on host | banner, status, `Name of this unit [unit-b]:` as documented. Doc corrected: the prompt after the name is `Keep this Wi-Fi network? [Y/n]`; `help`/`status` work at the idle prompt only. Also run (host, beyond the doc): rename to `unit-c` (`Renamed to unit-c.`), `n`, scan list, network number, password echoed as `*`, `Joining home...`, `Connected (192.168.1.50).`, then the tailnet step (host artefact above). |
| 4c Page in Chrome | host-adapted elsewhere | not run here (item `page-browser`, `docs/setup-page-browser-check.md`); the real port and Chrome are Pi-only. |
| 5 Login mode | Pi-only | marker, `serial-getty@ttyGS0`, `login:` not run. Log strings in `stop_ttygs0_getty` compared with `src/main.rs` by reading: `stopped serial-getty@ttyGS0.service for the setup console`, `systemctl stop serial-getty@ttyGS0.service failed`, `stopped a login holding the USB serial port`, `could not stop a login on the USB serial port`, `a login still holds the USB serial port` all match. The function needs the gadget role, so it was not executed. |
| 6 `--no-usb-setup` | Pi-only | not run. |
| 7 Boot race | Pi-only | not run. |
| 8 Restore | Pi-only | not run. |

## Results (fill in when run)

| Step | Check | Expected | Result | Date / unit / image | Notes |
|------|-------|----------|--------|---------------------|-------|
| 0 | Prerequisites | image, PASSWORD, no marker, data cable | | | |
| 1 | Enumeration | `touch + keyboard + console`, `cdc_acm`, `USB setup console ready` | | | |
| 2 | Gadget on the Pi | `acm.gs0`, `/dev/ttyGS0`, `modprobe.blacklist=dwc2`, dwc2 overlay | | | |
| 3 | No competing getty | getty inactive, only tailvision on ttyGS0 | | | |
| 4a | JSON status / scan / error | same `id`, `ok`, no PSK | | | |
| 4b | Guided flow to the name prompt | banner, status, name prompt | | | |
| 4c | Setup page in Chrome | state shown, scan works | | | |
| 5a | Login mode | getty active, `login:`, no JSON reply | | | |
| 5b | Marker removed | getty inactive, console back | | | |
| 6 | `--no-usb-setup` | `touch + keyboard`, no acm.gs0, no ttyGS0 | | | |
| 7 | Boot race | one enumeration, no `did not appear` | | | |
| 8 | Restore | marker as before, `/mcp` and ssh answer | | | |
