# Host test coverage of the shell scripts in deploy/ and lichee/

`cargo llvm-cov` cannot see shell code, so this is a hand-built coverage map of every
script under `deploy/` and `lichee/` against the host tests that run them
(`tests/pi_install.rs`, `pi_update_via_bridge.rs`, `pi_build_image.rs`, `image_lichee_build.rs`,
`image_lichee_fetch.rs`, `lichee_s95.rs`, `lichee_init.rs`). Nothing in the repository was
changed to produce it; no device was involved. It is read-only analysis of commit `b1dd22d`.

## Method

1. **Read** every script and every test (branch inventory below, written by hand from the code).
2. **Measure** with `bash -x`. `kcov` is not installed here and I did not try to get it. In a
   scratch copy of the tree (outside the repository, in `$TMPDIR`) I made three changes so the
   existing tests produce a trace and nothing else: `#!/bin/sh` became `#!/bin/bash` in the
   scripts under test, the tests' `Command::new("sh")` / `"/bin/sh"` became `bash`, and the two
   tests that call `env_clear()` got `BASH_ENV` and `TVLOG` passed through. `BASH_ENV` points at a
   file that sets `BASH_XTRACEFD` to an append-only log and
   `PS4='+@${BASH_SOURCE##*/}@${LINENO}@ '`. Every one of the 71 non-ignored tests of the seven
   files was then run **on its own** (`--exact`), each with its own log, so a line can be tied to the
   tests that executed it. All 71 passed in that setup (1 further test is `#[ignore]`d).
   `install.sh`'s remote half runs as a temp `remote.sh`; its trace lines are mapped back with a
   +19 line offset.
3. **Classify**: a branch is *covered* only when a test drives it **and** the trace shows its body
   ran. A line shown as executed is not an assertion: where a test reaches a line but never checks
   its effect I say so (`partial`).

Limits of the measurement:

* Running dash scripts under bash can hide dash-only behaviour. The tests themselves run S95/S96,
  `install.sh`'s remote text and `fetch-sdk.sh` under `/bin/sh` = dash, which is what the board's
  BusyBox ash resembles even less. The trace says *what ran*, not *what the real shell would do*.
* `||`/`&&` on one line cannot be told apart by line number; the arms were checked by looking
  for `die`/`exit`/`echo` commands in the trace text (stderr redirections are not printed by
  xtrace, so some were confirmed from the source and test instead).
* "Branches" are the decision points I could name by reading (if/case arm/`||` guard/loop exit/option),
  counted by hand; there is no tool to count them in shell. Treat the ratios as +-2 branches.
* Not covered at all, by construction: real `sudo`, `losetup`, `mount`, NBD, `scp`/`ssh`,
  `debugfs` on a real image, `git`/`curl` network, `start-stop-daemon` and BusyBox applets. Every
  one of those is a stub on PATH, so a wrong flag to the real tool passes the tests.

## Per-script table

| script | branches total | covered | partial | raw traced lines | tests that run it | owner |
|---|---:|---:|---:|---:|---|---|
| `deploy/install.sh` | 8 | 8 | 0 | 26/26 | pi_install | none open (Pi path) |
| `deploy/update-via-bridge.sh` | 16 | 13 | 0 | 50/51 | pi_update_via_bridge | none open (Pi path) |
| `deploy/build-image.sh` | 47 | 42 | 0 | 178/186 | pi_build_image | none open (Pi path) |
| `deploy/build-image-lichee.sh` | 44 | 32 | 2 | 196/213 | image_lichee_build | #488/#523 (assumed, see Assumptions) |
| `lichee/fetch-sdk.sh` | 10 | 7 | 0 | 31/32 | image_lichee_fetch (also run by image_lichee_build as a stub-fed child) | #488/#523 (assumed); `#[ignore]` test names #714 |
| `deploy/lichee/S05tailvision-boot` | 7 | 0 | 1 | 0/13 | image_lichee_build (installed + mode only) | #488/#523 |
| `deploy/lichee/S95tailscaled` | 15 | 12 | 0 | 37/48 | lichee_s95 | #488/#523 |
| `deploy/lichee/S96tailvision` | 15 | 12 | 0 | 53/62 | lichee_init | #488/#523 |
| `deploy/install-lichee.sh` | 13 | 0 | 0 | 0/38 | none | #488/#523 (assumed) |
| **all scripts** | **175** | **126** (72%) | 3 | | | |

"raw traced lines" counts executable lines (no comments, blanks, `fi`/`done`/`}`) that appear in
at least one trace. Most of the lines it calls untraced are not gaps: function headers
(`cleanup() {`, `yaml_str() {`, `live_pid() {`), multi-line command continuations and `) &`
redirections. The real untraced bodies are listed under each script below.

`lichee/cvi-still/` (C) is not in the table: no host test compiles or runs it. `make` is stubbed in
`image_lichee_build` (the stub writes the text `CVISTILL` into the output file) and the `cvi-still`
used by `lichee_init` is a shell stub. See the cvi-still section.

## Branch inventory (what each test exercises, and how)

"stub" = the script runs for real under bash/sh, external commands are stubs on PATH.
"file read" = the test only reads or greps the file, nothing executes.

### `deploy/install.sh`  (pi_install)

| # | branch / option | covered | test and how |
|---:|---|:--:|---|
| 1 | host argument required (`${1:?}`) | yes | pi_install::host_argument_is_required |
| 2 | absolute `CARGO_TARGET_DIR` | yes | pi_install::installs_everything_*, config_txt_* |
| 3 | relative `CARGO_TARGET_DIR` (resolved against the repo root) | yes | pi_install::relative_target_dir_is_relative_to_repo_root |
| 4 | binary missing: hint + exit 1, nothing copied | yes | pi_install::missing_binary_fails_with_hint_and_copies_nothing |
| 5 | scp of the six files, ssh of the remote script | yes | pi_install::installs_everything_with_modes_and_cleans_tmp (scp/ssh are stubs, remote text re-run in a temp root) |
| 6 | remote: `dr_mode=peripheral` already present, config.txt untouched | yes | pi_install::active_dr_mode_line_is_not_duplicated, config_txt_overlay_added_once |
| 7 | remote: overlay absent (or only commented out), appended | yes | pi_install::commented_out_dr_mode_line_still_gets_the_overlay, config_txt_overlay_added_once |
| 8 | remote: `trap ... EXIT` removes /tmp files when a step fails | yes | pi_install::remote_tmp_files_are_removed_even_when_a_step_fails |

### `deploy/update-via-bridge.sh`  (pi_update_via_bridge)

| # | branch / option | covered | test and how |
|---:|---|:--:|---|
| 1 | `-p PORT` parsed | yes | pi_update_via_bridge::installs_files_with_install_sh_paths_and_modes (line 17 traced) |
| 2 | `-p` without a value: usage, exit 1 | yes | port_without_value_prints_usage |
| 3 | unknown option: usage, exit 1 | yes | bad_option_prints_usage |
| 4 | default port /dev/ttyUSB1 | yes | failure_still_cleans_up (log asserts `-p /dev/ttyUSB1`) |
| 5 | absolute `CARGO_TARGET_DIR` | yes | failure_still_cleans_up, installs_files_* |
| 6 | relative `CARGO_TARGET_DIR` | yes | relative_target_dir_is_relative_to_repo_root |
| 7 | binary missing: exit before touching anything | yes | missing_binary_exits_before_touching_anything |
| 8 | sdusb missing: exit 1 | yes | missing_sdusb_exits |
| 9 | sdusb found on PATH | yes | all install tests |
| 10 | sdusb found by the `../microsd-ota/.../sdusb` fallback | **NO** | - |
| 11 | boot partition already has `dr_mode=peripheral` | yes | existing_overlay_is_not_appended_again |
| 12 | boot partition lacks it: overlay appended | yes | installs_files_*, card_without_config_directories_works |
| 13 | target directories absent / present on the card (`install -d`) | yes | card_without_config_directories_works, card_with_existing_directories_and_old_files_is_overwritten |
| 14 | cleanup: PID set, kill + `nbd-client -d` + unlock after a failure | yes | failure_still_cleans_up (partprobe fails) |
| 15 | cleanup before the NBD server started (`nbd_pid` empty; `modprobe nbd` fails) | **NO** | - |
| 16 | failure after a partial mount (umount order, mount point left) | **NO** | - |

### `deploy/build-image.sh`  (pi_build_image)

| # | branch / option | covered | test and how |
|---:|---|:--:|---|
| 1 | IMAGE_ENV file present / default deploy/image.env sourced | yes | per_unit_values_from_image_env, the_example_image_env_builds |
| 2 | no env file: defaults | yes | default_image_without_image_env |
| 3 | `IMAGE_ENV` names a missing file: die | yes | invalid_or_missing_values_fail_without_a_terminal |
| 4 | hostname: valid / `TV_HOSTNAME` beats env file / caller `HOSTNAME` ignored | yes | explicit_hostname_overrides_image_env, hostname_ignores_the_callers_hostname |
| 5 | hostname invalid: die | yes | a_bad_hostname_is_rejected |
| 6 | USERNAME valid / invalid | yes | per_unit_values_*, invalid_or_missing_values_* |
| 7 | WIFI_COUNTRY valid (upper-cased) / invalid | yes | per_unit_values_*, invalid_or_missing_values_* |
| 8 | TIMEZONE valid / invalid | yes | default_image_*, invalid_or_missing_values_* |
| 9 | prompt for Wi-Fi SSID on a terminal (`read -rp`) | **NO** | -  (every test runs with stdin = /dev/null, `[ -t 0 ]` is false) |
| 10 | prompt for Wi-Fi password (`read -rsp`) | **NO** | - (same) |
| 11 | prompt for Tailscale auth key (`read -rsp`) | **NO** | - (same) |
| 12 | no terminal: prompts skipped, values stay empty | yes | default_image_without_image_env |
| 13 | SSH_PUBKEY_FILE: unset | yes | default_image_without_image_env |
| 14 | SSH_PUBKEY_FILE: set, `$HOME`/`~` expanded, comments and blank lines dropped | yes | per_unit_values_from_image_env |
| 15 | SSH_PUBKEY_FILE: missing file: die | yes | invalid_or_missing_values_* |
| 16 | SSH_PUBKEY_FILE: holds no key: die | yes | invalid_or_missing_values_* |
| 17 | HOTSPOT_PASSWORD 8..63 chars / out of range: die | yes | per_unit_values_*, invalid_or_missing_values_* |
| 18 | base image: already extracted | yes | default_image_without_image_env (pre-seeded) |
| 19 | base image: download, sha256 matches, extract | yes | a_bad_download_is_not_kept (good half), installed_dnsmasq_conf_follows_the_hostname |
| 20 | base image: checksum mismatch: die, .part removed | yes | a_bad_download_is_not_kept |
| 21 | tailscale: unpacked dir present | yes | default_image_without_image_env |
| 22 | tailscale: tgz present, unpack | yes | per_unit_values_* |
| 23 | tailscale: download tgz | yes | a_failed_build_leaves_nothing_behind / installed_dnsmasq_* |
| 24 | tailscale: tgz holds no tailscaled: die (line 146) | **NO** | - |
| 25 | cargo build ok / binary produced | yes | all |
| 26 | cargo produced no binary: die (line 158) | yes | binary_under_cargo_target_dir (traced; negative path) |
| 27 | absolute / relative `CARGO_TARGET_DIR` | yes | default_image_*, binary_under_cargo_target_dir |
| 28 | `losetup` returns nothing: die (line 191) | **NO** | - |
| 29 | failed build: trap removes the half-built image | yes | a_failed_build_leaves_nothing_behind |
| 30 | successful build: `finished=1`, image kept | yes | all |
| 31 | PASSWORD set: sha512 hash, `lock_passwd: false` | yes | per_unit_values_from_image_env |
| 32 | PASSWORD unset: `lock_passwd: true` | yes | default_image_without_image_env |
| 33 | ssh keys: written as `ssh_authorized_keys` + `enable_ssh: true` + `ssh` marker | yes | per_unit_values_from_image_env, wifi_ssid_and_psk_* |
| 34 | no ssh keys: `enable_ssh: false`, `ssh` marker removed | yes | default_image_without_image_env |
| 35 | Wi-Fi SSID set / empty (wifis stanza) | yes | per_unit_values_*, default_image_* |
| 36 | Wi-Fi PSK set / open network | yes | wifi_ssid_and_psk_with_quotes_and_backslashes_parse_back, per_unit_values_* |
| 37 | TAILSCALE_AUTHKEY: file written / absent | yes | per_unit_values_*, default_image_* |
| 38 | HOTSPOT_PASSWORD: file written / absent | yes | per_unit_values_*, default_image_* |
| 39 | USB_ETHERNET: marker created / removed | yes | per_unit_values_*, default_image_* |
| 40 | USB_CONSOLE: marker created / removed | yes | per_unit_values_*, default_image_* |
| 41 | config.txt: overlay added / already there | yes | default_image_* (adds), per_unit_values_* (second run) |
| 42 | wifi-country file and cmdline.txt regdom rewrite | yes | per_unit_values_*, default_image_* |
| 43 | dnsmasq conf: hostname substituted for the two `interface-name=` lines | yes | installed_dnsmasq_conf_follows_the_hostname |
| 44 | units enabled by symlink | yes | default_image_* |
| 45 | closing message: default `tailvision` -> `tailvision-xxxx` | yes | default_image_without_image_env |
| 46 | closing message: custom hostname | yes | per_unit_values_* |
| 47 | closing message: no Wi-Fi / Wi-Fi without auth key / both set | yes | default_image_*, per_unit_values_*  (text not all asserted) |

### `deploy/build-image-lichee.sh`  (image_lichee_build)

| # | branch / option | covered | test and how |
|---:|---|:--:|---|
| 1 | env file sourced / absent | yes | values_from_image_env_reach_the_staged_files, no_password_locks_root_* |
| 2 | exported `HOSTNAME` honoured, unexported dropped (line 59) | yes | rejected_input_*, installs_files_with_modes |
| 3 | HOSTNAME charset / hyphen ends / length 63: valid + die | yes | rejected_input_exits_non_zero_and_leaves_no_image |
| 4 | control characters in any setting: die (`no_control`) | yes | rejected_input_* |
| 5 | WIFI_COUNTRY two letters / invalid | yes | rejected_input_*, values_from_image_env_* |
| 6 | WIFI_SSID length 32 / 33: die | yes | rejected_input_* |
| 7 | WIFI_PSK length 8..63 / out of range / contains `"` or `\` | yes | rejected_input_* |
| 8 | HOTSPOT_PASSWORD 8..63 / out of range | yes | rejected_input_* |
| 9 | SSH_PUBKEY_FILE unset / set / missing / empty / control character | yes | ssh_key_decides_sshd_and_authorized_keys, rejected_input_*, an_empty_ssh_key_file_is_rejected |
| 10 | `no_quote`: double quote in root/build/cache/staging path: die (line 54) | **NO** | - |
| 11 | fetch-sdk.sh called with cache + image name | yes | an_empty_cache_clones_and_downloads_from_the_documented_urls, all |
| 12 | base image missing after fetch: die (line 120) | **NO** | - |
| 13 | tailscale: cached (both binaries executable) | yes | installs_files_with_modes |
| 14 | tailscale: downloaded, unpacked, moved into place | yes | tailscale_is_downloaded_when_missing |
| 15 | tailscale: tarball lacks tailscale/tailscaled: die, nothing left | yes | tailscale_is_downloaded_when_missing (second half) |
| 16 | tailscale: `curl` fails: `.part` removed, die (lines 128-129) | **NO** | - |
| 17 | tailvision binary: fresh, no rebuild | yes | installs_files_with_modes |
| 18 | tailvision binary: missing or older than src/Cargo.*: `cargo build` | yes | a_stale_binary_is_rebuilt_with_cargo |
| 19 | `make -C lichee/cvi-still` | yes | all (make is a stub that writes `CVISTILL`) |
| 20 | boot staging: hostname, wifi-country always | yes | values_from_image_env_* |
| 21 | boot staging: hotspot-password / tailscale-authkey present / absent | yes | values_from_image_env_*, no_password_locks_root_and_empty_settings_write_nothing |
| 22 | boot staging: usb-ethernet / usb-console switch on (1, true, yes, ...) | yes | boot_remove_follows_the_switches |
| 23 | boot staging: switch off (empty, 0, false, no, off, any case) | yes | boot_remove_follows_the_switches |
| 24 | `boot.remove`: wpa_supplicant.conf always; usb.* unless `LICHEE_USB_NETWORK` | yes | boot_remove_follows_the_switches |
| 25 | wpa_supplicant.conf: no SSID / plain SSID / SSID with `"` or `\` as hex | yes | no_password_*, open_network_and_special_ssid, values_from_image_env_* |
| 26 | wpa_supplicant.conf: PSK / open (`key_mgmt=NONE`) | yes | open_network_and_special_ssid, values_from_image_env_* |
| 27 | `rootfs_offset`: partition 2 found | yes | all |
| 28 | `rootfs_offset`: no root partition: die (line 217) | **NO** | - |
| 29 | `read_file`: file empty or missing in the base image: die (line 222) | **NO** | - |
| 30 | /etc/shadow has no root line: die (line 230) | **NO** | - |
| 31 | PASSWORD set: `openssl passwd -5` | yes | values_from_image_env_* |
| 32 | `openssl passwd` returns empty: die (line 233) | **NO** | - |
| 33 | PASSWORD unset: root locked (`*`) | yes | no_password_locks_root_and_empty_settings_write_nothing |
| 34 | USB_CONSOLE without PASSWORD: warning to stderr | partial | boot_remove_follows_the_switches executes it; the warning text is never asserted |
| 35 | sshd_config: PermitRootLogin/PasswordAuthentication rewritten; missing line appended | partial | ssh_key_decides_*, installs_files_with_modes (the `echo >>` append arm is not forced) |
| 36 | inittab: `acm::respawn` line replaced | yes | installs_files_with_modes |
| 37 | inittab: no acm line: exit 1 (line 252) | **NO** | - |
| 38 | SSH key given: /root/.ssh + authorized_keys; none: `rm S50sshd` | yes | ssh_key_decides_sshd_and_authorized_keys |
| 39 | `rm S70vsftpd`, S05/S95/S96, /usr/bin files, modes via `sif` | yes | installs_files_with_modes |
| 40 | debugfs log: real error -> exit 1; "File not found by ext2_lookup" / "directory already exists" ignored | yes | a_debugfs_error_message_fails_the_build_too, a_second_run_succeeds_and_replaces_the_image |
| 41 | debugfs process itself fails: `.part` removed, older image kept | yes | failing_debugfs_removes_the_half_built_image_and_keeps_an_older_one |
| 42 | read-back of owner uid/gid 0 fails (line 314) | **NO** | - |
| 43 | `e2fsck -fn` fails: show log, exit 1 (line 317) | **NO** | - |
| 44 | final `mv`, `finished=1`, closing messages (name `tailvision-xxxx` vs custom; no-Wi-Fi / no-key) | yes | a_second_run_succeeds_*, no_password_* |

### `lichee/fetch-sdk.sh`  (image_lichee_fetch (also run by image_lichee_build as a stub-fed child))

| # | branch / option | covered | test and how |
|---:|---|:--:|---|
| 1 | cross compiler present / absent: sparse clone | yes | full_cache_is_a_no_op_twice / empty_cache_fetches_everything_* |
| 2 | SDK headers present / absent: sparse clone + `sparse-checkout set` | yes | full_cache_* / empty_cache_* |
| 3 | image present / absent | yes | full_cache_* / empty_cache_* |
| 4 | `.tar.xz` kept (no re-download) / downloaded with `curl` | yes | half_downloaded_tarball_is_kept_and_fails / empty_cache_* |
| 5 | archive without the .img: exit 1 | yes | archive_without_an_img_fails |
| 6 | corrupt `.tar.xz` is downloaded again | **NO** | `corrupt_tarball_is_downloaded_again` is `#[ignore]` (fault, plan #714) |
| 7 | sysroot libs present / absent: `sfdisk` + `debugfs rdump` | yes | full_cache_* / empty_cache_* |
| 8 | `rdump` yields no libisp.so: exit 1 (line 52) | **NO** | - |
| 9 | `LICHEE_RELEASE` / `LICHEE_IMAGE` overrides | yes | release_and_image_overrides_change_url_and_file |
| 10 | default `$HOME/.cache/tailvision-lichee` when `LICHEE_CACHE` unset | **NO** | - (every test sets LICHEE_CACHE) |

### `deploy/lichee/S05tailvision-boot`  (image_lichee_build (installed + mode only))

| # | branch / option | covered | test and how |
|---:|---|:--:|---|
| 1 | action != start: exit 0 | **NO** | - |
| 2 | neither /etc/tailvision/boot nor boot.remove: exit 0 | **NO** | - |
| 3 | copy every regular file (incl. dotfiles) from boot/ to /boot | **NO** | - |
| 4 | skip non-files / unmatched globs (`[ -f ]` false) | **NO** | - |
| 5 | boot.remove: delete each listed name, skip blank lines | **NO** | - |
| 6 | remove staging, sync, print message | **NO** | - |
| 7 | file is installed 0755 into the image | partial | image_lichee_build::installs_files_with_modes (mode + read-back only) |

### `deploy/lichee/S95tailscaled`  (lichee_s95)

| # | branch / option | covered | test and how |
|---:|---|:--:|---|
| 1 | `live_pid`: file missing / empty / non-numeric / dead pid / live pid | yes | stale_pidfile_is_cleared_by_stop_and_ignored_by_start, stop_when_not_running_succeeds, start_twice_* |
| 2 | `start`: daemon started under start-stop-daemon with state/socket/port | yes | start_twice_runs_one_daemon_and_one_key_loop |
| 3 | `start`: authkey present, no loop alive: key-joining loop forked | yes | start_twice_*, twenty_restarts_* |
| 4 | `start`: loop already alive: no second loop | yes | start_twice_*, twenty_restarts_* |
| 5 | `start`: no authkey file: no loop | yes | stale_pidfile_*, stop_returns_only_after_the_daemon_is_gone |
| 6 | loop: `tailscale up` fails -> sleep 15, retry | yes | start_twice_*, stop_ends_the_key_loop (stub `tailscale` always exits 1) |
| 7 | loop: `tailscale up` succeeds -> delete authkey, sync, break | **NO** | - (the stub never succeeds; lines 39-41 never run) |
| 8 | loop: authkey vanished -> loop exits, removes its pid file (line 45) | **NO** | - |
| 9 | `stop`: loop alive -> killed; pid file removed | yes | stop_ends_the_key_loop |
| 10 | `stop`: nothing running | yes | stop_when_not_running_succeeds |
| 11 | `stop`: waits for the daemon to exit | yes | stop_returns_only_after_the_daemon_is_gone |
| 12 | `stop`: daemon ignores TERM -> kill -9 after STOP_WAIT | yes | stop_kills_a_daemon_that_ignores_sigterm |
| 13 | `restart` | yes | twenty_restarts_leave_one_daemon_and_one_loop |
| 14 | unknown argument: usage, exit 1 | yes | bad_argument_prints_usage_and_fails |
| 15 | real default paths (/usr/sbin/tailscaled, /boot/tailscale-authkey, ...) | **NO** | - (always overridden by environment variables) |

### `deploy/lichee/S96tailvision`  (lichee_init)

| # | branch / option | covered | test and how |
|---:|---|:--:|---|
| 1 | `start` while a loop is alive: "already running", return 0 | yes | second_start_is_a_no_op |
| 2 | `start` fresh: loop forked, runs `$BIN $TAILVISION_ARGS` through `logger` | yes | five_restarts_leave_one_loop_and_one_tailvision, stop_* |
| 3 | loop restarts tailvision after exit (sleep 3), not after `stop` marker | yes | five_restarts_*, stop_* |
| 4 | `/etc/default/tailvision` sourced and `TAILVISION_ARGS` applied | **NO** | - (tests point TAILVISION_DEFAULTS at a missing file) |
| 5 | `lower_aic_level`: sysfs file writable now | yes | aic_level_set_immediately_when_present |
| 6 | `lower_aic_level`: retried in background until the driver appears | yes | aic_level_is_retried_until_the_driver_appears |
| 7 | `lower_aic_level`: gives up after AIC_TRIES, logs once | yes | aic_failure_is_logged_once |
| 8 | `stop`: TERM, wait <= 5 s with plain `sleep` | yes | stop_gives_tailvision_its_grace_time_without_usleep |
| 9 | `stop`: tailvision ignores TERM -> `killall -9` | yes | stop_kills_a_tailvision_that_ignores_term_after_about_5s |
| 10 | `stop`: loop pid file -> kill loop | yes | five_restarts_*, stop_* |
| 11 | `stop`: AIC retry process alive -> killed, pid file removed (lines 80-81) | **NO** | -  (no test stops while the AIC retry is still running) |
| 12 | `stop`: `cvi-still` child present -> TERM, wait 3 s | yes | stop_leaves_no_capture_child |
| 13 | `stop`: `cvi-still` ignores TERM -> `killall -9` | yes | stop_kills_a_capture_child_that_ignores_term |
| 14 | `restart` | yes | five_restarts_leave_one_loop_and_one_tailvision |
| 15 | unknown argument: usage, exit 1 (line 99) | **NO** | - |

### `deploy/install-lichee.sh`  (none)

| # | branch / option | covered | test and how |
|---:|---|:--:|---|
| 1 | host argument required | **NO** | - |
| 2 | target dir absolute / relative; `LICHEE_CACHE`, `TAILSCALE_VERSION`, `SSH`/`SCP` overrides | **NO** | - |
| 3 | binary or cvi-still not built: exit 1 | **NO** | - |
| 4 | mkdir, scp of 6 files | **NO** | - |
| 5 | board has no tailscaled and cached copy present: scp it | **NO** | - |
| 6 | board has no tailscaled and no cached copy: exit 1 | **NO** | - |
| 7 | board has tailscaled: skipped | **NO** | - |
| 8 | remote: stop a running S96tailvision | **NO** | - |
| 9 | remote: install files, modes 755/644 | **NO** | - |
| 10 | remote: tailscaled copied -> install + start S95 | **NO** | - |
| 11 | remote: inittab has an `acm` getty line: sed + `kill -HUP 1` | **NO** | - |
| 12 | remote: inittab without it: untouched | **NO** | - |
| 13 | remote: start S96tailvision, log tail (`logread` or /var/log/messages) | **NO** | - |
## Data files in deploy/ (not scripts, listed for completeness)

| file | how the tests touch it |
|---|---|
| `tailvision.service` | `pi_install::service_unit_is_sane`, `unit_capabilities_and_paths_match_what_the_binary_does` (file read, plus `systemd-analyze` when present); installed by install/build-image/update-via-bridge tests |
| `dnsmasq-hotspot.conf` | `pi_build_image::dnsmasq_hotspot_conf_matches_the_probe_list`, `dnsmasq_conf_agrees_with_the_hotspot_address_and_web_port` (file read), `repository_dnsmasq_conf_passes_dnsmasq_test` (`dnsmasq --test`), `installed_dnsmasq_conf_follows_the_hostname` |
| `tailscale-firstboot.service` | only copied by the install tests (path and mode); its `ExecStart` one-liner (join, then delete the key) is never run or parsed. **Gap.** |
| `journald-persistent.conf`, `modules-gadget.conf`, `modprobe-gadget.conf` | only copied (path and mode) |
| `image.env.example` | `pi_build_image::the_example_image_env_builds` (sourced by build-image.sh); not by build-image-lichee.sh |

## Largest untested paths per script

1. **`deploy/install-lichee.sh` (38 executable lines, 0 run).** No test at all: the whole script, including the
   remote `set -e` block (stop S96, install, start S95 when a tailscaled was shipped, `sed -i` of the inittab
   `acm` line, `kill -HUP 1`, start S96). It is the only way to update a running LicheeRV and it
   duplicates, by hand, logic that `build-image-lichee.sh` (inittab line) and `S96tailvision` rely on.
   The ssh/scp overrides (`SSH`, `SCP`) were built for exactly this kind of stub; `pi_install.rs` is the template.
2. **`deploy/lichee/S05tailvision-boot` (13 lines, 0 run).** The first-boot script that applies every
   `boot/` setting the lichee image builder stages (hostname, wifi-country, hotspot-password, tailscale
   authkey, usb markers) and the `boot.remove` list. `image_lichee_build` proves the *input* files are staged and the
   script is installed 0755 and nothing proves the script consumes them (copy incl. dotfiles, blank-line
   skip, rm of `usb.dev`, removal of the staging dir). A bug here ships a board that ignores its Wi-Fi/Tailscale settings.
3. **`S95tailscaled` success path (lines 39-41, 45).** The `tailscale` stub always exits 1, so "up succeeded ->
   delete the auth key, sync, stop looping" has never run; neither has "loop ends -> pid file removed". If the
   key were not deleted the board would re-join on every boot with a stale key; if the loop did not end it would spin forever.
4. **`S96tailvision` default file and AIC kill.** `/etc/default/tailvision` (`TAILVISION_ARGS`, the documented way to give
   tailvision extra arguments) is never sourced for real; `stop` while the AIC retry subshell is alive
   (lines 80-81) and the usage branch (line 99) are not run.
5. **`build-image-lichee.sh` error exits.** Missing base image (120), `curl` failure for Tailscale (128-129), no
   root partition (217), empty file read from the image (222), no root line in `/etc/shadow` (230), `openssl`
   failure (233), no `acm` line in inittab (252), uid/gid read-back (314), `e2fsck` failure (317), quote in a path (54).
   The first-boot-bricking ones are 252/314/317 (they are the checks that the image really got what was written).
6. **`build-image.sh` interactive prompts (66, 71, 74).** Every test runs without a terminal. The three `read`
   prompts, including the `-s` silent password reads and the `[ -t 0 ]` gates, are not exercised; plus the
   tailscale tarball without `tailscaled` (146) and the empty `losetup` result (191).
7. **`update-via-bridge.sh`**: the `../microsd-ota/.../sdusb` fallback lookup and a failure after a partial mount.
8. **`fetch-sdk.sh`**: the corrupt `.tar.xz` re-download (the test exists but is `#[ignore]`d, plan #714); no libisp.so after `rdump`; default cache path.

## One-line test sketches for the important gaps

| gap | sketch (same style as the existing test file named) |
|---|---|
| install-lichee.sh (whole) | `tests/lichee_install.rs`: run with `SSH`/`SCP` = logging stubs and a fake `$LICHEE_CACHE`; assert the scp file list, "not built" exit 1, "no tailscaled" exit 1 when board lacks it and cache is empty, and re-run the remote block against a temp root (as `pi_install` does) to check the `acm` sed and modes |
| S05tailvision-boot | in `tests/lichee_init.rs` style: temp `/etc/tailvision/boot/{hostname,.hidden}` + `boot.remove`, run `sh S05... start` with the paths sed-rewritten or overridable; assert files copied into a temp `/boot`, listed names removed, staging gone, `stop` argument is a no-op |
| S95 success path | `lichee_s95`: a `tailscale` stub that fails once then succeeds; assert the authkey file is deleted, the loop exits on its own and `tailscale-up.pid` is gone, `tailscale up` was called exactly twice |
| S96 defaults / args | `lichee_init`: write `TAILVISION_DEFAULTS` with `TAILVISION_ARGS="--foo"`, assert the stub tailvision saw `--foo`; plus `stop` during the AIC retry (driver never appears) leaves no retry process; plus bad argument -> usage, exit 1 |
| build-image-lichee error exits | `image_lichee_build`: make the debugfs/sfdisk stub return an empty `cat`, a shadow without root, an inittab without `acm`, uid 1000 in `stat`, failing `e2fsck`; assert non-zero exit, message, and no `build/*.img` |
| build-image prompts | run the script under `script -qc`/a pty with piped answers and assert the written network-config, or at least `bash -n` plus a test that the prompt branches are reached with `[ -t 0 ]` forced via a function override |
| tailscale-firstboot.service | extract `ExecStart` and run it with stub `tailscale`, `tr`, in a temp `/boot/firmware`: key removed on success, kept on failure |
| update-via-bridge fallback | put `sdusb` at `$root/../microsd-ota/gateware/tools/sdusb/target/release/sdusb` (temp repo copy) and assert it is used |
| fetch-sdk corrupt tarball | un-ignore `corrupt_tarball_is_downloaded_again` with the fix of plan #714 (`tar` failure removes the `.tar.xz` and retries) |
| tailscale curl failure | `image_lichee_build`: `curl` stub exits 22 for the tailscale URL; assert exit 1, no `.tgz.part`, no image |

## lichee/cvi-still (C, plan #485): not covered by any test

Files: `cvi-still.c` (995 lines, 26 functions), `imx708.c` (859 lines, ~36 functions, the ISP sensor driver), `vcm.c` (113),
`atomic.c`, `imx708.regs` (274 lines of register table, copied into the image and checked byte for byte in
`image_lichee_build::installs_files_with_modes`, never parsed). `cargo test` does not compile any of it;
`make` is a stub; only the *Rust side* (`src/libcamera.rs`, its `describe()` and process handling) knows its command line and output.
Nothing checks that the arguments tailvision passes (`--list-cameras`, `--metadata`, ...) are the ones `parse_args` accepts.

Host-testable pieces, if #485 wants a test: the pure functions `parse_list`, `parse_args`, `again_code`/`again_lin`,
`vcm_code_for`/`vcm_dioptres_for`/`vcm_max_dioptres`, `imx708_load_regs` (needs only a path), `sharpness`. All other functions
call the SOPHGO MPI (`CVI_*`) and need the board. A sketch: a `tests/cvi_still_args.rs` that compiles `cvi-still.c`
with `-DHOST_TEST` stubs for the `CVI_*` headers (or only `parse_args`/`vcm.c` with a tiny shim) using `cc`, and
feeds it the argument vectors `src/libcamera.rs` builds, expecting exit 0 for each. Smaller step: a Rust test that builds the
argument vector in `libcamera.rs` and greps `usage()` in `cvi-still.c` for each flag (catches a flag rename on either side).

## Handoff per owning plan

* **#488 / #523 (deploy/lichee, and the Lichee build/install scripts):** items 1-5 above, in this order: S05tailvision-boot test,
  `install-lichee.sh` test, S95 success path, S96 defaults + AIC kill + usage, build-image-lichee error exits. All can
  follow `tests/lichee_s95.rs`/`lichee_init.rs` (script run with overridden paths and stubs on PATH); S05 needs
  `src=/etc/tailvision/boot` and `/boot` overridable by environment (like the other init scripts) before it can
  be tested without root, which changes the script and so belongs to that plan. Also note that the two init-script tests
  pass TAILVISION_DEFAULTS pointing at a missing file, so any default-file behaviour is untested until a case sets it.
* **#485 (lichee/cvi-still):** nothing in `cargo test` reaches it; see the section above. First candidate is a flag-contract
  test between `src/libcamera.rs` and `parse_args`.
* **Nobody (Pi scripts `install.sh`, `build-image.sh`, `update-via-bridge.sh`):** coverage is high (42/47, 13/16, 8/8). The
  gaps are the interactive prompts, the missing-`tailscaled` tarball, the empty `losetup` and the sdusb fallback. Low priority; suggest the
  planner adds one item if prompts matter.
* **Planner:** (a) the `#[ignore]`d `corrupt_tarball_is_downloaded_again` is a known fault for "plan #714"; that plan is not in the
  list of open plans I was given. (b) Every external tool is a stub, so no test checks flags passed to the *real* `debugfs`,
  `sfdisk`, `scp`, `mount`, `nbd-client`, `start-stop-daemon`: the device runs of #506/#509/#510 and the hardware plans are the only check.

## Assumptions

* The Lichee scripts outside `deploy/lichee/` (`deploy/build-image-lichee.sh`, `deploy/install-lichee.sh`, `lichee/fetch-sdk.sh`) were
  assigned to #488/#523 because they build and install exactly what `deploy/lichee/` provides; the task named only `deploy/lichee`
  and `lichee/cvi-still`. The Pi scripts have no owner among the plans I was told about.
* Branch counts are by-hand inventories, not tool output (no shell branch-coverage tool is installed); line numbers refer to commit `b1dd22d`.
* Instrumentation was done in a throw-away copy; the scripts and tests under test in the repository were not modified.
