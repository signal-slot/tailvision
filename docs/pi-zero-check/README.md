# Pi Zero check without a Pi Zero

Nothing in this check ran on a Raspberry Pi Zero W or Zero 2 W; all results are host tests, stubbed script runs and qemu-arm user-mode emulation.

The question was whether the Pi Zero build of tailvision (`arm-unknown-linux-musleabihf`) was broken by the LicheeRV Nano work (`77a61ca..e469f9d`). This is the closing report. The numbers below were measured on the host at commit `bb4ad47` (the tip of `main` when this report was written), except where marked as carried over.

- Audit: [audit.md](audit.md)
- Emulated smoke run: [qemu-smoke.md](qemu-smoke.md)

## 1. Audit

[audit.md](audit.md) is a read-only audit of every Pi-side path in the range: board detection, config defaults, per-unit hostname, `build-image.sh`, `install.sh`, `update-via-bridge.sh`, `tailvision.service`.

- §2.1 (deploy and board path) lists 16 findings rows. 14 were fixed or guarded in the first pass. O1 (`update-via-bridge.sh:70`, fixed in `1b6c7ce`, guarded by `commented_overlay_does_not_count_as_present`) and O2 (`build-image.sh:312`, fixed in `4acef50`, guarded by `commented_out_gadget_overlay_does_not_suppress_the_real_one`) were open and are now fixed too: a loose `grep -q 'dr_mode=peripheral'` matched a commented-out line.
- §2.2 (defects the module host tests found) lists 6 rows (C1-C3, T1-T3). All fixed.
- §3 has 4 handoffs, H1-H4, H1, H2 and H4 belong to plan #714 and are open. H3 is split: its `deploy/tailvision.service` half is fixed in `16eec9a` (guarded by `tests/pi_service_unit.rs`); its `src/netmgr.rs` half stays open with plan #714. The audit also has a note for plan #712.

## 2. Host test coverage (modules nobody tested)

Each row is one `cargo test --bin tailvision <module>::` run, or one `--test` run.

| Run | Passed | Failed |
|---|---|---|
| `--bin tailvision board::` | 11 | 0 |
| `--bin tailvision config::` | 24 | 0 |
| `--bin tailvision touch::` | 11 | 0 |
| `--bin tailvision mjpeg::` | 19 | 0 |
| `--bin tailvision tailscale::` | 34 | 0 |
| `--bin tailvision v4l2::` | 56 | 0 |
| `--test pi_touch_hid` | 7 | 0 |
| `--test pi_cli` (extra, command line defaults) | 5 | 0 |

## 3. Stubbed deploy-script tests

The scripts run on the host with stubbed `scp`, `ssh`, `curl`, `losetup` and similar commands.

| Run | Passed | Failed |
|---|---|---|
| `--test pi_build_image` | 17 | 0 |
| `--test pi_install` | 11 | 0 |
| `--test pi_update_via_bridge` | 11 | 0 |
| `--test pi_service_unit` | 2 | 0 |

## 4. qemu smoke (emulation, not a board result)

[qemu-smoke.md](qemu-smoke.md) records `--help`, startup with a fake Pi device-tree model and the Pi-only options, run with qemu-arm user mode. It shows that the ARMv6 release binary starts and parses its options under emulation. It says nothing about a real Zero's kernel, radio, camera, USB gadget or LED. I did not re-run it for this report.

## 5. Project gate at `bb4ad47`

| Command | Result |
|---|---|
| `cargo fmt --check` | pass |
| `cargo clippy --all-targets -- -D warnings` | pass, no warnings |
| `cargo test` | pass: 58 test suites, 2187 passed, 0 failed, 24 ignored |
| `cargo build --release --target arm-unknown-linux-musleabihf` | pass (8m 11s, clean build) |
| `cargo build --release --target riscv64gc-unknown-linux-musl` | pass (8m 27s, clean build) |

## 6. Unrun or caveated checks

- The dnsmasq `--test` checks (`repository_dnsmasq_conf_passes_dnsmasq_test` and its siblings) **did not really run here**: no `dnsmasq` binary was found (`SKIP: dnsmasq not found in $CONNECTED_DEPS_DIR/dnsmasq-deb/x/usr/sbin`), so the test passes by skipping. An earlier plan item ran them with a fetched dnsmasq; that result is not re-measured here.
- shellcheck v0.10.0 was clean on the three Pi scripts in an earlier run. It is not installed on this machine, so I did not repeat it; that figure is carried over, not measured now.
- `systemd-analyze verify` of the unit runs inside `service_unit_is_sane` only when `systemd-analyze` is present; I did not check whether it ran here.
- 24 ignored tests exist in the full `cargo test`; I did not review them.
- Everything that depends on real hardware is unchecked: Wi-Fi hotspot, NetworkManager behaviour, `rpicam-still`, the dwc2 USB gadget and the ACT LED.

## 7. Next steps

- A real Pi Zero W / Zero 2 W board check once one is on the farm.
- Handoffs, with failing-test sketches in [audit.md](audit.md) §3: H1 (hotspot DNS assumes `wlan0`), H2 (HID descriptor and report bytes coupled by hand) and H4 (`build-image-lichee.sh` hostname and PSK rules) go to plan #714; H3 (raspi-config under `ProtectSystem=strict`) goes to plan #714 for `netmgr.rs`, and its `ReadWritePaths` half (`-/var/lib/systemd/rfkill`) is in this plan's `deploy/tailvision.service`.
- O1 and O2 are fixed (`1b6c7ce`, `4acef50`).
- CLI observations from the qemu smoke run (emulation only), see audit.md §3.1: `--csi-args` needs the `=` form (by design, help text pending). `--camera foo` has a validator, `config::check_camera` (`3018381`), but `src/main.rs` (plan #712) does not call it yet, so the binary still accepts unknown values.
- Plan #712 (screens) has no Pi-side defect handed to it beyond the note in the audit.
