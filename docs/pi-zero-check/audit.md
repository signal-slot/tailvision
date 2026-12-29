# Pi Zero check: audit of the Pi-side paths after the LicheeRV Nano work

**Nothing in this audit ran on a Raspberry Pi Zero W or Zero 2 W.** It is a
host-only audit: it reads git history and the current source, and cites the
host tests that guard each fix. No board, and no emulator, was used for it.
(The qemu-arm user-mode smoke run is a separate document, and it is emulation,
not a board result.)

Plan #474, item `pi-audit-doc`. Audited at `575e900` (tip of `main`).

## 1. Scope

### Commit range

`77a61ca..e469f9d`: 17 commits of the LicheeRV Nano work, from `ac4b7e0`
("Case: a variant for a Zero with the pin header soldered on") to `e469f9d`
("The unit's own console over its USB cable (--usb-console)"). The commits that
touch Pi-side deploy files are `d82e297` (CARGO_TARGET_DIR), `6aa3e02`
(build-image.sh default hostname), `48ab862` (Pi OS 2026-10-06, Tailscale
1.104.1), `a08a3d9` (install.sh restarts the service), `eea03c4` (LicheeRV
Nano: the whole unit) and `e469f9d` (USB console).

### Pi-side paths changed in the range, and what was checked

| Path | Changed in range | What the Pi does after the change |
|---|---|---|
| `src/board.rs` (new in `eea03c4`) | yes | `Board::from_model` (now `src/board.rs:24`) maps a device-tree model containing "raspberry pi" (Zero W Rev 1.1, Zero 2 W Rev 1.0) to `RaspberryPi`. The board decides only the boot directory, the LicheeRV USB role switch and the recording route (`src/record_caps.rs:245`). It does not choose the network stack or the still program. In the range, `boot_dir()` fell back to `/boot` on any board without `/boot/firmware`: that is finding F9. |
| `src/main.rs` CLI defaults (Pi-side config defaults) | yes | `--hotspot-password-file`, `--wifi-country-file`, `--status-file`, `--usb-ethernet-file` and the new `--usb-console-file` default to `board::boot_file(..)` (`src/main.rs:139-198`). After F9 that is `/boot/firmware/<name>` on a Pi, the same as before the range. Also new: `--csi-still auto` and `--csi-hang-limit-s 60`. Guarded by `tests/pi_cli.rs` `boot_file_defaults_name_the_files`, `help_lists_pi_options` and `service_unit_flags_exist`. |
| `src/config.rs` | **no** (not changed in the range) | It was audited anyway, because the plan's scope names it. The defects that the later host tests found are in §2.2. |
| `src/netmgr.rs` (plan #714) | yes | `nm()` (`src/netmgr.rs:17`) uses NetworkManager when `nmcli` is on PATH. Pi OS Lite ships it, so a Pi keeps the nmcli path for every operation. The `wpa` module is used only without nmcli. This is chosen by PATH, not by board (`54d53cd` records this decision). |
| `src/libcamera.rs` (plan #714) | yes | `set_still("auto")` (`src/libcamera.rs:54`) picks `rpicam-still` when it is on PATH, then `cvi-still`, and falls back to `rpicam-still`. So a Pi with rpicam-apps runs rpicam-still. |
| `src/led.rs` (plan #714) | yes | The LED candidates are `/sys/class/leds/ACT`, then `led0`, then `led-user` (`src/led.rs:110-115`). A Pi finds `ACT` first, so nothing changes for it. The software blink is used only when the kernel has no `timer` trigger, and Pi kernels have one. |
| `src/gadget.rs` (plan #714) | yes | The `/proc/cviusb/otg_role` switch runs only when the board is `LicheeRvNano` (`src/gadget.rs:121`). A Pi keeps the dwc2 UDC path. The new optional CDC ACM function (`Extra::console`) is off unless asked for. See handoff H2 for the HID coupling. |
| Per-unit hostname | yes (`6aa3e02`, `src/netmgr.rs` `set_hostname`) | On the unit, `supervisor::ensure_unique_hostname` (not changed in the range) renames `tailvision` to `tailvision-xxxx` through `netmgr::set_hostname`, which on a Pi is still `hostnamectl` (the nm branch). On the image builder, `6aa3e02` made `build-image.sh` drop bash's own HOSTNAME but keep an exported one: that is findings F1/F2. |
| `deploy/build-image.sh` | yes (`d82e297`, `6aa3e02`, `48ab862`, `e469f9d`) | F1-F4, F-A and the WIFI_PSK check. |
| `deploy/image.env.example` | yes (`e469f9d`, `eea03c4`) | `USB_CONSOLE=` and `LICHEE_USB_NETWORK=` were added. Later `HOSTNAME=` became `TV_HOSTNAME=` (`6ae0217`), which led to handoff H4 (closed in `cd32ed7`). |
| `deploy/install.sh` | yes (`d82e297`, `a08a3d9`) | `enable` + `restart` replaced `enable --now`, which is correct for an update. F5 and F6 were found here, plus a leftover temp file. |
| `deploy/update-via-bridge.sh` | yes (`d82e297`) | F7 and the cleanup defects below. |
| `deploy/tailvision.service` | **no** (not changed in the range) | It was audited because the new code paths run under it (`iw reg set`, missing ReadWritePaths). That gave findings F8 and A-E. |
| `deploy/dnsmasq-hotspot.conf` | **no** (last changed in `966e320`, before the range) | It was audited because `build-image.sh` installs it and `netmgr.rs` rewrites it. That gave F-A, F-B and the handoff F-C. |

The LicheeRV-only files in the range (`deploy/build-image-lichee.sh`,
`deploy/install-lichee.sh`, `deploy/lichee/*`, `lichee/**`, `src/netmgr/wpa.rs`)
do not run on a Pi. They were read only where they share settings with the Pi
image (handoff H4, closed in `cd32ed7`).

### Follow-up commits after `e469f9d`

From `git log e469f9d..HEAD -- deploy/build-image.sh deploy/install.sh
deploy/update-via-bridge.sh deploy/tailvision.service deploy/dnsmasq-hotspot.conf
deploy/image.env.example tests/pi_*.rs src/board.rs src/config.rs src/touch.rs`:

`9d59837 0975d65 cc8a7cf d6713e6 96bf7d2 ece239a e37d7ed 54d53cd 80a5bb9 35680ca
f5383ed fdf339d 6ae0217 4587f7e 2e396df a18caae e9c4247 d6478a5 3fb8537 d1c52eb
a8edd38 668c817`. Each one is cited below.

A note on the labels: the original audit report (with labels F1-F9, A-E and
F-A/F-B) was never committed. The labels below are rebuilt from the item names
of plan #474 and from what each fix commit changes and tests:

- F1-F4 are build-image.sh, `6ae0217` "tests per finding";
- F5, F6 and F8 are install.sh and the service unit, `fdf339d`;
- F7 is update-via-bridge.sh, `35680ca`, whose commit message names F7;
- F9 is `boot_dir()`, `54d53cd`;
- F-A and F-B are the dnsmasq conf; `tests/pi_build_image.rs` names them.

The order within F1-F4 and the split of A-E between the two unit changes cannot
be recovered exactly from git. The defects and fixes themselves are exact.

## 2. Findings

Line numbers are those of the current tree (`575e900`). All commit hashes exist
in `git log` of `main`.

### 2.1 Pi deploy path and board detection (audit findings)

| Id | File:line | Defect | Status | Fix commit | Guarding test |
|---|---|---|---|---|---|
| F1 | `deploy/build-image.sh:29-34` | Since `6aa3e02`, an *exported* `HOSTNAME` was taken as the image's hostname. Docker/CI containers export their container ID in it, so the image and its Tailscale name became the container ID. | fixed | `6ae0217` (`TV_HOSTNAME`; the caller's `HOSTNAME` is always unset) | `tests/pi_build_image.rs` `hostname_ignores_the_callers_hostname` |
| F2 | `deploy/build-image.sh:43` | A hostname given on the command line for one unit was overridden by `image.env`'s `HOSTNAME`, so `HOSTNAME=tv-03 deploy/build-image.sh` built `tailvision.img`. | fixed | `6ae0217` (command line beats image.env; `HOSTNAME` in image.env kept as an alias) | `explicit_hostname_overrides_image_env` |
| F3 | `deploy/build-image.sh:165-169` | `cargo build` ran only when no binary existed, so a binary left over from an older checkout went into the image. | fixed | `6ae0217` (cargo always runs; it is incremental) | `default_image_without_image_env` (asserts that cargo runs), `binary_under_cargo_target_dir` |
| F4 | `deploy/build-image.sh:50-59` (validation), `:111-116, 271-273` (`yaml_str` quoting) | A hostname, Wi-Fi SSID or PSK containing `"`, `\` or a character that is invalid in a hostname got into the file name, the cloud-init YAML and sed. | fixed | `96bf7d2` (validation and quoting), tests per finding in `6ae0217` | `a_bad_hostname_is_rejected`, `wifi_ssid_and_psk_with_quotes_and_backslashes_parse_back`, `invalid_or_missing_values_fail_without_a_terminal` |
| F5 | `deploy/install.sh:30` | `grep -q "dr_mode=peripheral"` also matched a commented-out `#dtoverlay=dwc2,dr_mode=peripheral`, so the overlay was not added and the unit had no USB gadget. | fixed | `fdf339d` (`grep -Eq "^[[:space:]]*dtoverlay=dwc2.*dr_mode=peripheral"`) | `tests/pi_install.rs` `commented_out_dr_mode_line_still_gets_the_overlay`, `active_dr_mode_line_is_not_duplicated` |
| F6 | `deploy/install.sh:21` | Under `set -e`, a failing remote step left the copied binary and configs in the Pi's `/tmp`. Before that, `e37d7ed` had already fixed a related leak: `/tmp/modprobe-gadget.conf` was never removed. | fixed | `fdf339d` (`trap ... EXIT`); `e37d7ed` | `remote_tmp_files_are_removed_even_when_a_step_fails`, `installs_everything_with_modes_and_cleans_tmp` |
| F7 | `deploy/update-via-bridge.sh:63-67` | An older card without `/etc/NetworkManager/dnsmasq-shared.d`, `/etc/systemd/journald.conf.d`, `/etc/modules-load.d` or `/etc/modprobe.d` made `install` fail. The script also did not install `journald-persistent.conf`. | fixed | `0975d65` (`install -d`, journald conf), test `35680ca` | `tests/pi_update_via_bridge.rs` `card_without_config_directories_works`, `installs_files_with_install_sh_paths_and_modes` |
| F7b | `deploy/update-via-bridge.sh:16, 34-52, 70-71` | Several defects in the same script: `-p` with no value failed under `set -u` without the usage message. `pkill -f "sdusb ..."` also matched the `sudo pkill` itself. The NBD device was never disconnected. The boot partition's `config.txt` never got the dwc2 overlay that `install.sh` adds. | fixed | `0975d65` | `port_without_value_prints_usage`, `failure_still_cleans_up`, `existing_overlay_is_not_appended_again` |
| F8 / A-E | `deploy/tailvision.service:21, 27` | `systemd-analyze verify` and a read of what the binary does: `ReadWritePaths=` named paths that can be missing at start (`/run/wpa_supplicant`, `/etc/NetworkManager/dnsmasq-shared.d`), which fails the whole unit with 226/NAMESPACE. `CapabilityBoundingSet=` lacked `CAP_NET_ADMIN`, so the `iw reg set` fallback of `netmgr::set_country` could not work. | fixed | `fdf339d` (`-` prefix on every ReadWritePaths entry, `CAP_NET_ADMIN`) | `tests/pi_install.rs` `unit_capabilities_and_paths_match_what_the_binary_does`, `service_unit_is_sane` (runs `systemd-analyze verify` when it is present); `tests/pi_cli.rs` `service_unit_flags_exist` |
| F9 | `src/board.rs:101-107` | `boot_dir()` returned `/boot` on any board without `/boot/firmware`. A development host running as root (board `Other`) then read and wrote `/boot/tailvision-status.txt` etc. This changed the Pi-era default. | fixed | `54d53cd` (only `LicheeRvNano` falls back to `/boot`) | `src/board.rs` `tests::boot_dir_choice` |
| F-A | `deploy/build-image.sh:336-342` | The image installed `dnsmasq-hotspot.conf` with the literal name `tailvision`, so on the first boot of `tv-03` the hotspot DNS answered `tailvision` and not `tv-03` (until tailvision rewrote it). | fixed | `4587f7e` (sed the image's hostname into the installed copy) | `tests/pi_build_image.rs` `installed_dnsmasq_conf_follows_the_hostname`, `repository_dnsmasq_conf_passes_dnsmasq_test` (skips without a dnsmasq binary) |
| F-B | `deploy/dnsmasq-hotspot.conf:7-19` | A consistency risk: the file's names, interface and probe list must agree with `netmgr::HOTSPOT_ADDRESS`, the web port and `web::CAPTIVE_PROBE_HOSTS`, and nothing checked that. | guarded (no change to the file needed) | `4587f7e` | `dnsmasq_conf_agrees_with_the_hotspot_address_and_web_port`, `dnsmasq_hotspot_conf_matches_the_probe_list` |
| PSK | `deploy/build-image.sh:73-83` | A non-empty `WIFI_PSK` shorter than 8, longer than 63 or containing non-ASCII characters built an image that never joins the network. | fixed | `2e396df` (8-63 printable ASCII or 64 hex digits, checked before any download) | `tests/pi_build_image.rs` `wifi_psk_length_is_checked` |
| B1 | `deploy/build-image.sh:39-41, 128-140, 172-190` | Other defects from the first stubbed run: a failure before `losetup` left a half-built image; a bad or cut download stayed in `build/` and was reused; an `IMAGE_ENV` naming a missing file silently gave the defaults; `PASSWORD` was visible in `ps` on openssl's command line; the closing hint named the wrong hotspot. | fixed | `96bf7d2` | `a_failed_build_leaves_nothing_behind`, `a_bad_download_is_not_kept`, `invalid_or_missing_values_fail_without_a_terminal`, `per_unit_values_from_image_env` |
| O1 | `deploy/update-via-bridge.sh:70` | A loose `grep -q 'dr_mode=peripheral'` matched a commented-out line, so a card whose `config.txt` had only `#dtoverlay=dwc2,dr_mode=peripheral` got no overlay. Same defect as F5. | fixed | `1b6c7ce` | `commented_overlay_does_not_count_as_present` in `tests/pi_update_via_bridge.rs` |
| O2 | `deploy/build-image.sh:312` | The same loose grep (low risk: stock Pi OS has no such line; only a custom `BASE_IMAGE_URL`). The fix matches an active `dtoverlay=dwc2,dr_mode=peripheral` line only. The check does not match the same overlay with parameters in another order; the script writes the form it matches. | fixed | `4acef50` | `commented_out_gadget_overlay_does_not_suppress_the_real_one` in `tests/pi_build_image.rs` |

Checked with no defect found: board detection for the Pi Zero W / Zero 2 W
model strings, a trailing NUL and case (`src/board.rs` tests `models`,
`raspberry_pi_nul_terminated`, `case_variations`, `unknown_and_empty`, added in
`cc8a7cf`). The `TAILVISION_DT_MODEL` override (`e9c4247`, test
`env_override_replaces_device_tree`). The CARGO_TARGET_DIR handling in all three
scripts (`relative_target_dir_is_relative_to_repo_root` in pi_install and
pi_update_via_bridge, `binary_under_cargo_target_dir`). `install.sh`
`enable` + `restart` (`a08a3d9`).

### 2.2 Defects found by the host tests of the Pi-side modules

| Id | File:line | Defect | Status | Fix commit | Guarding test |
|---|---|---|---|---|---|
| C1 | `src/config.rs` (`save`) | `open(mode 0600)` applies only when the file is created, so a leftover world-readable `config.json.tmp` kept its mode through the rename. `config.json` holds the MCP key. | fixed | `80a5bb9`, `f5383ed` | `src/config.rs` `save_tightens_permissive_existing_files` |
| C2 | `src/config.rs` (`load`/`sanitize`) | A blank `mcp_key` loaded as `Some("")`. An out-of-range `lens_lambda` was kept. The size of `config.json` was not capped. | fixed | `d6478a5` | `blank_mcp_key_loads_as_none`, `lens_lambda_out_of_range_is_dropped`, `lens_lambda_in_range_is_kept`, `oversized_file_is_a_parse_error`, `file_just_under_the_cap_loads` |
| C3 | `src/config.rs` (`camera_lock`) | Non-finite or overflowing `camera_lock` floats (gain, lens position) were accepted from `config.json`. | fixed | `668c817` | `tests/fuzz_regressions/reg_config_load.rs` `overflowing_gain_and_lens_position_are_dropped` |
| T1 | `src/touch.rs` (`to_digitizer`) | Did not clamp: u or v above 1 gave values above `TOUCH_MAX`, up to `u16::MAX`. | fixed | `9d59837` | `src/touch.rs` `digitizer_clamps_and_hits_extremes` |
| T2 | `src/touch.rs` (`screenshot_to_screen`) | A screenshot with a zero dimension divided 0/0, and the NaN reached the digitizer. | fixed | `a18caae` | `empty_screenshot_is_an_error_not_nan` |
| T3 | `tests/pi_touch_hid.rs` | The report-layout test read the old inline body of `touch_report` after the bytes moved to `touch_report_bytes`, so the test was stale. | fixed | `d1c52eb`, `a8edd38` | `touch_report_layout_matches_descriptor_order` |

## 3. Handoffs to plans #712 / #714 (not fixed here)

None of these is fixed by plan #474. Each one was checked against the code at
`575e900`. The sketches are Rust tests to add in the owning plan. Each one
fails on the current code, or (H2) fails as soon as the coupling it guards
breaks.

**Status (2026-12-29).** Plan #714 is not open. H1, the `src/netmgr.rs`
half of H3 and H4 were fixed by plan #609 instead. H2 stays open, for the
plans that hold `src/gadget.rs`.

### H1 (F-C): the local DNS assumes the hotspot is on `wlan0`. Owner: plan #714 (`src/netmgr.rs`)

**Status.** Fixed in `f59eaa1` (plan #609), NM path. `local_dns_text` takes
the interface (`src/netmgr.rs:341`). `write_local_dns` uses
`hotspot_iface()` (`src/netmgr.rs:789-795`), which `hotspot_up` records;
the default stays `wlan0`, as in `deploy/dnsmasq-hotspot.conf`. Guarded by
`local_dns_text_uses_the_hotspot_interface` (`src/netmgr.rs:1409`) and
`shim_local_dns_follows_the_hotspot_interface` (`src/netmgr.rs:2274`). The
wpa path already used its own hotspot interface. Caveat: `src/main.rs`
still calls `write_local_dns(&h)` unchanged; with a non-default
`--wifi-iface` the file names `wlan0` until the hotspot first comes up.
Host only, not run on a Pi.

Confirmed. `local_dns_text` (`src/netmgr.rs:251-259`) writes
`interface-name=<name>,wlan0` for every name. `write_local_dns(hostname)`
(`src/netmgr.rs:602`) gets no interface. The repository's
`deploy/dnsmasq-hotspot.conf:7-19` also hard-codes `wlan0`. But the hotspot is
raised on `--wifi-iface` (`src/main.rs:127`, used e.g. at `src/main.rs:953`).
A unit started with `--wifi-iface wlan1` (a USB Wi-Fi dongle on a Zero, or a
renamed interface) gets a dnsmasq instance whose `interface-name=` lines
resolve nothing. Then `http://<hostname>/` and the captive-portal probes fail
on the hotspot.

Fix direction: pass the interface into `local_dns_text` and
`write_local_dns`, and have `build-image.sh` keep `wlan0`, which is the Pi
default.

```rust
// src/netmgr.rs, mod tests: fails to compile today (no iface parameter),
// then fails until the interface is used instead of the literal "wlan0".
#[test]
fn local_dns_text_uses_the_hotspot_interface() {
    let t = local_dns_text("tv1", "wlan1", &["captive.apple.com"]);
    assert!(t.lines().skip(1).all(|l| l.ends_with(",wlan1")), "{t}");
    assert!(!t.contains("wlan0"), "{t}");
}
```

The interface asked for in the plan, `fn local_dns_text(hostname: &str, iface:
&str) -> String`, works the same way if the probe list is taken from
`crate::web::CAPTIVE_PROBE_HOSTS` inside the function.

### H2: HID descriptor and report bytes are coupled only by hand. Owner: plan #714 (`src/gadget.rs`)

Checked. The bytes are consistent today:

- the touch descriptor's input bits add up to 1 + 7 + 16 + 16 = 40 = `TOUCH_REPORT_LEN` (5) × 8;
- the X/Y Logical Maximum is `0x7FFF` = `TOUCH_MAX` (`src/gadget.rs:36, 45-71, 83-87`);
- the keyboard descriptor's input is 8 bytes = `KEYBOARD_REPORT_LEN`.

But the only in-crate check is `descriptors_have_sane_sizes`
(`src/gadget.rs:832`), which asserts the array lengths 45 and 63 and nothing
about their meaning. The real coupling is checked only by
`tests/pi_touch_hid.rs`, which has to parse `src/gadget.rs` *as text*, because
the crate has no lib.rs. That test has already gone stale once (T3).

A change to `TOUCH_MAX`, `TOUCH_REPORT_LEN` or `touch_report_bytes` without the
matching descriptor edit compiles and passes the unit tests. On a Pi it gives
a touchscreen whose taps land at the wrong scale, or a report that f_hid
truncates.

```rust
// src/gadget.rs, mod tests: walks the descriptor's short items and ties them to
// the constants and to touch_report_bytes. Fails as soon as TOUCH_MAX (e.g.
// changed to 4095), TOUCH_REPORT_LEN or the report layout drifts from
// TOUCH_REPORT_DESC.
#[test]
fn touch_descriptor_matches_report_constants() {
    let (mut size, mut count, mut bits, mut lmax) = (0u32, 0u32, 0u32, Vec::new());
    let d = TOUCH_REPORT_DESC;
    let mut i = 0;
    while i < d.len() {
        let len = match d[i] & 3 { 3 => 4, n => n as usize };
        let mut v = 0u32;
        for k in 0..len { v |= (d[i + 1 + k] as u32) << (8 * k); }
        match d[i] & 0xFC {
            0x74 => size = v,               // Report Size
            0x94 => count = v,              // Report Count
            0x24 => lmax.push(v),           // Logical Maximum
            0x80 => bits += size * count,   // Input
            _ => {}
        }
        i += 1 + len;
    }
    assert_eq!(bits as usize, TOUCH_REPORT_LEN * 8);
    assert_eq!(*lmax.last().unwrap(), TOUCH_MAX as u32);
    let r = touch_report_bytes(true, TOUCH_MAX, 1);
    assert_eq!(r, [1, 0xFF, 0x7F, 1, 0]);
}
```

### H3: raspi-config under `ProtectSystem=strict`. Owners: plan #714 (`src/netmgr.rs`), plan #474 (`deploy/tailvision.service`)

**Status.** Unit half: fixed in `16eec9a` (`-/var/lib/systemd/rfkill` added to `ReadWritePaths`), guarded by `read_write_paths_include_rfkill_state` and `read_write_paths_keep_existing_entries` in `tests/pi_service_unit.rs`. `src/netmgr.rs` half: fixed in `b8a19cc` (plan #609; plan #714 is not open). `set_country` (`src/netmgr.rs:656`) now always runs `iw reg set CC` after raspi-config, whatever its exit code. Guarded by `shim_set_country_and_radio_on` (`src/netmgr.rs:2165`), which fails on `c6a7b62`. Host only. Whether `/var/lib/systemd/rfkill/*:wlan` is really written is not confirmed; it needs a real board.

Checked against raspi-config's `do_wifi_country` (RPi-Distro/raspi-config,
branch `trixie`, commit `22cea75`, read on the host). `netmgr::set_country`
(`src/netmgr.rs:497-516`) runs `raspi-config nonint do_wifi_country CC` and
runs `iw reg set` only if raspi-config fails. Under the unit's
`ProtectSystem=strict` (`deploy/tailvision.service:16`), raspi-config does
these things:

- `sed -i` on `/boot/firmware/cmdline.txt`: writable through `ReadWritePaths`.
- `iw reg set`: works since `CAP_NET_ADMIN` (F8).
- `nmcli radio wifi on`: D-Bus, fine.
- `echo 0 > /var/lib/systemd/rfkill/*:wlan` (`is_pi` branch): **read-only**
  under ProtectSystem=strict, so this write fails.

The function still returns 0 (its last command is the panel `pgrep` block),
so tailvision logs "wifi country set via raspi-config" even though the
persisted rfkill state was not written. The impact is low today:
`radio_on()` runs `rfkill unblock wifi` on every start. But the success test
in `set_country` cannot detect a partial write, and any future raspi-config
step under `/etc` or `/var` will fail silently the same way.

This was not observed on a Pi. It is read from the raspi-config source and the
unit file.

Fix direction: one of these.

- Add `-/var/lib/systemd/rfkill` to `ReadWritePaths` (plan #474's file).
- In netmgr, always follow raspi-config with `iw reg set` and `rfkill
  unblock`, rather than trusting its exit status (plan #714).

```rust
// tests/pi_service_paths.rs (new, plan #474) — fails today: the unit does not
// let the raspi-config that netmgr::set_country runs write its rfkill state.
#[test]
fn unit_lets_raspi_config_persist_the_rfkill_state() {
    let root = env!("CARGO_MANIFEST_DIR");
    let unit = std::fs::read_to_string(format!("{root}/deploy/tailvision.service")).unwrap();
    let netmgr = std::fs::read_to_string(format!("{root}/src/netmgr.rs")).unwrap();
    if !netmgr.contains("\"do_wifi_country\"") { return; } // raspi-config no longer used
    let rw = unit.lines().find(|l| l.starts_with("ReadWritePaths=")).unwrap();
    let paths: Vec<&str> = rw["ReadWritePaths=".len()..]
        .split_whitespace().map(|p| p.trim_start_matches('-')).collect();
    for needed in ["/boot/firmware", "/var/lib/systemd/rfkill"] {
        assert!(paths.iter().any(|p| needed.starts_with(p)), "{needed} not writable: {rw}");
    }
}
```

### H4: `deploy/build-image-lichee.sh` hostname and PSK rules differ from the Pi builder. Owner: plan #714

**Status.** Hostname half fixed in `cd32ed7` (plan #609; plan #714 is not
open). `deploy/build-image-lichee.sh:60-70` takes `TV_HOSTNAME` from the
command line, else `TV_HOSTNAME` in the env file, else `HOSTNAME` there
(older alias), else `tailvision`. The shell's exported `HOSTNAME` is never
used. Guarded by `tv_hostname_in_the_env_file_names_the_image`,
`tv_hostname_on_the_command_line_beats_the_env_file`,
`tv_hostname_in_the_file_beats_the_hostname_alias`,
`the_shells_exported_hostname_is_never_used` and
`the_hostname_alias_in_the_env_file_still_works`
(`tests/image_lichee_build.rs:462-498`). The PSK rule differences below
were not changed.

Checked against `deploy/build-image-lichee.sh` at `575e900`:

- **WIFI_PSK check: present.** Lines 94-96 require 8-63 characters and no `"`
  or `\`, and lines 84-85 reject control characters. The suspicion that the
  check is missing is **not confirmed**. The rules differ from the Pi builder
  (`2e396df`) in two ways: a 64-hex-digit raw key is rejected (consistent with
  it writing `psk="..."` at line 204), and non-ASCII bytes are not rejected.
- **Hostname: confirmed.** Line 59 keeps an *exported* `HOSTNAME`, the same
  pattern F1 removed from the Pi builder. Line 64 reads only `HOSTNAME`, never
  `TV_HOSTNAME`. But `deploy/image.env.example` now sets `TV_HOSTNAME=` (since
  `6ae0217`). So:
  - an `image.env` copied from the example with `TV_HOSTNAME=tv-03` builds a
    LicheeRV image named `tailvision` (the first-boot rename then gives
    `tailvision-xxxx`, not `tv-03`);
  - in a Docker/CI container the container ID becomes the hostname.

```rust
// tests/lichee_build_image_hostname.rs (new, plan #714), using the stub rig of
// tests/image_lichee_build.rs. Fails today on both asserts.
#[test]
fn lichee_image_takes_tv_hostname_and_ignores_an_exported_hostname() {
    let rig = LicheeRig::new();                       // stubbed curl/xz/losetup/mount/cargo
    rig.write_image_env("TV_HOSTNAME=tv-03\n");
    let r = rig.run_with_env(&[("HOSTNAME", "3f2a9c1d7e44")]); // exported, as in a container
    assert!(r.ok(), "{}", r.stderr());
    assert_eq!(rig.images(), ["tv-03-lichee.img"]);
    assert_eq!(rig.read_boot("hostname").trim(), "tv-03");
}
```

### 3.1 CLI observations from the qemu smoke run ([qemu-smoke.md](qemu-smoke.md))

Emulation only; not a board result.

| # | Observation | Status | Commit | Guarding test |
|---|---|---|---|---|
| 1 | `--csi-args "--hflip"` fails; `--csi-args=--hflip` works | By design (clap). Help text pending. | `3018381` | `csi_args_equals_form_takes_a_dash_value`, `csi_args_separate_form_with_a_dash_value_is_rejected` in `src/config.rs` |
| 2 | `--camera foo` is not rejected and starts the V4L2 backend | Validator `config::check_camera` added. **Not wired:** `src/main.rs` (plan #712) does not call it yet, so the binary still accepts `foo`. | `3018381` | `check_camera_accepts_the_three_documented_values`, `check_camera_rejects_unknown_values_with_a_clear_error`, `camera_choices_match_the_cli_help` in `src/config.rs` |

Needed in `src/main.rs`: call `config::check_camera(&cli.camera)?;` before the backend `match` and drop `#[allow(dead_code)]` from `check_camera`; add to the `csi_args` doc comment that values starting with `-` need the `=` form.

### Plan #712

No Pi-side defect was found in plan #712's files (`src/screen.rs`,
`src/screen/*`, `src/lens.rs`, `src/pipeline.rs`, `src/main.rs`) along the paths
audited here. The `main.rs` CLI defaults are correct after F9, and
`tests/pi_cli.rs` guards them. No handoff to #712.

## 4. What did not run

- **Nothing ran on a Raspberry Pi Zero W or Zero 2 W.** There is no Pi Zero on
  the farm. Every result above comes from git history, reading the source, and
  the host tests named in the tables, which run on x86-64 Linux with stubbed
  commands (`sudo`, `losetup`, `mount`, `scp`, `ssh`, `sdusb`, ...).
- The raspi-config analysis (H3) is a reading of its source. It was not run.
- `dnsmasq --test` checks skip when no dnsmasq binary is available.
- A real Pi Zero board check remains on the roadmap for when one is on the
  farm. That check should start with: F5/O1 on a card with a commented
  overlay line; H3 (whether `/var/lib/systemd/rfkill/*:wlan` is written); and
  the first-boot hostname and hotspot DNS (F-A, H1).
