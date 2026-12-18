# Host test coverage of tailvision (Track A of plan #545)

Measured on the host (x86_64 Linux) only. **Nothing was run on a board**; no device was touched. No file outside this one was changed.

## Tools and commands

- cargo-llvm-cov 0.9.4 (`cargo install --locked cargo-llvm-cov --root "$TMPDIR/tools"`), llvm-tools from the rustup component `llvm-tools-preview` (`rustup component add llvm-tools-preview` on stable; `rustup toolchain install nightly --profile minimal -c llvm-tools-preview`).
- Stable rustc 1.100.1 (20ddd0171 2026-11-25). The coverage run used nightly (cargo 1.102.0-nightly, 7eba9fe95 2026-12-11) because branch coverage (`--branch`, "unstable") needs it.
- Build tree outside /tmp: `export CARGO_TARGET_DIR=$TMPDIR/target PATH=$TMPDIR/tools/bin:$PATH`.

```
cargo +nightly llvm-cov --branch --json --output-path $TMPDIR/cov.json   # runs the whole `cargo test`
cargo +nightly llvm-cov report --branch --summary-only                   # table below
```

All tests passed in the instrumented run (unit tests 231 passed / 5 ignored, plus every tests/*.rs binary). A plain stable `cargo test` was re-run afterwards and also passes.

### Child processes are counted

`tests/http_surface.rs` and `tests/pi_cli.rs` spawn the binary via `env!("CARGO_BIN_EXE_tailvision")`. Under `cargo llvm-cov` that is the instrumented binary and `LLVM_PROFILE_FILE` is inherited by the children. Evidence: the target dir held 7 `.profraw` files with the *binary's* profile signature (distinct PIDs, one per spawned `tailvision` process) besides the one for the unit-test harness; all are merged into the numbers below. (`main.rs` is 31.9 % line-covered, which is only reachable through those child processes and a few unit tests.)

### Scope notes

- `src/screen/rig_tests.rs` and `src/screen/timing_tests.rs` are `#[cfg(test)]` code; cargo-llvm-cov drops them from the per-file report by default, so only function counts (from the JSON export) are given. `timing_tests` is 0 % because `tv02_timing` is `#[ignore]`d (a benchmark); 8 of 26 rig_tests functions are likewise not run.
- Percentages include the `#[cfg(test)]` modules inside src files, so they slightly overstate production coverage where test modules are large (screen.rs, mjpeg.rs, lens.rs, led.rs, capture.rs).
- Function lists come from the JSON export. Names are demangled by hand from v0 symbols; `lines` = source span. "Uncovered" = lines in the span executed by no region, taking the lower of the two instantiations (bin build vs test-harness build), i.e. an upper bound on what is really missed after merging. Async fn bodies appear as `closure`.
- Not in llvm-cov scope: `src/setup.html`, `lichee/cvi-still` (C), `deploy/**` (shell); see the last section.

## Per-file coverage

| File | Lines | Missed | Line % | Regions % | Functions % | Branches | Branch % | Owner |
|---|---:|---:|---:|---:|---:|---:|---:|---|
| src/board.rs | 108 | 0 | 100.00% | 100.00% | 100.00% | 10 | 100.00% | unowned |
| src/capture.rs | 306 | 71 | 76.80% | 85.88% | 74.36% | 32 | 68.75% | unowned |
| src/config.rs | 233 | 4 | 98.28% | 96.15% | 94.29% | 24 | 58.33% | unowned |
| src/gadget.rs | 708 | 237 | 66.53% | 66.26% | 69.74% | 124 | 53.23% | #520 |
| src/led.rs | 492 | 11 | 97.76% | 96.89% | 88.46% | 38 | 78.95% | #513 |
| src/lens.rs | 441 | 12 | 97.28% | 98.03% | 98.28% | 60 | 70.00% | unowned |
| src/libcamera.rs | 865 | 136 | 84.28% | 84.93% | 67.69% | 98 | 60.20% | unowned |
| src/main.rs | 564 | 384 | 31.91% | 23.62% | 30.34% | 44 | 15.91% | unowned |
| src/mjpeg.rs | 291 | 1 | 99.66% | 99.83% | 100.00% | 26 | 88.46% | unowned |
| src/netmgr.rs | 529 | 432 | 18.34% | 20.95% | 18.46% | 102 | 14.71% | #528 |
| src/netmgr/wpa.rs | 876 | 427 | 51.26% | 49.20% | 42.47% | 190 | 43.16% | #536 |
| src/pipeline.rs | 322 | 63 | 80.43% | 79.62% | 82.86% | 36 | 80.56% | unowned |
| src/screen.rs | 1587 | 104 | 93.45% | 93.18% | 93.17% | 274 | 80.29% | unowned |
| src/screen/multi.rs | 414 | 3 | 99.28% | 99.50% | 100.00% | 120 | 93.33% | unowned |
| src/supervisor.rs | 510 | 350 | 31.37% | 31.91% | 34.92% | 110 | 20.00% | #536 |
| src/tailscale.rs | 298 | 138 | 53.69% | 61.13% | 63.41% | 38 | 15.79% | unowned |
| src/touch.rs | 223 | 0 | 100.00% | 100.00% | 100.00% | 42 | 76.19% | #520 |
| src/v4l2.rs | 245 | 107 | 56.33% | 64.15% | 83.33% | 32 | 31.25% | unowned |
| src/web.rs | 664 | 207 | 68.83% | 72.18% | 57.78% | 70 | 40.00% | unowned |
| src/screen/rig_tests.rs | n/a | n/a | n/a | n/a | 18/26 fns | n/a | n/a | test-only |
| src/screen/timing_tests.rs | n/a | n/a | n/a | n/a | 0/16 fns | n/a | n/a | test-only |
| **TOTAL (19 production files)** | 9676 | 2687 | 72.23% | 73.61% | 67.97% | 1470 | 56.39% | |


Board-only code where low host coverage is **expected**: `gadget.rs` (USB gadget configfs/hidg), `led.rs` (sysfs LEDs; host tests use a fake tree), `libcamera.rs` (needs libcamera tools), `netmgr.rs` and `netmgr/wpa.rs` (nmcli / wpa_supplicant), `supervisor.rs` (boot-time Wi-Fi/hotspot orchestration), `v4l2.rs` and `capture.rs` (V4L2 ioctls on a UVC device). Low numbers that are *not* board-only and so are real host gaps: `tailscale.rs` (shells out to `tailscale`; 53.7 % lines, 15.8 % branches), `web.rs` (68.8 %), `main.rs` (31.9 %), `pipeline.rs` (80 %). Branch coverage is well below line coverage almost everywhere (`lens.rs` 97 % lines but 70 % branches, `config.rs` 98 % vs 58 %, `touch.rs` 100 % vs 76 %): error branches are not asserted.

## Largest untested functions per module

Columns: function | source lines | uncovered lines | status.

### src/board.rs, src/mjpeg.rs, src/screen/multi.rs, src/touch.rs (>= 99 % lines)
Nothing sizeable. `board::from_model` (24-33): 2 lines; `board::boot_dir_in` (54-60): 1; `mjpeg.rs`: 1 line in test helper `scan`; `multi.rs`: 3 lines (`lines`, `clip`, `intersect`); `touch.rs`: 0 uncovered lines but 10 of 42 branches missed, all in `ScreenGeometry::screenshot_to_screen` (40-67) / `frame_to_screen` (70-88). `touch.rs` is owned by **#520**.

### src/capture.rs (unowned)
| function | lines | uncovered | status |
|---|---|---:|---|
| `take_shot` | 116-209 | 43 | partly (V4L2 capture loop) |
| `formats_of` | 85-98 | 14 | never called |
| `take_shot` closure | 149-158 | 10 | never called |
| `choose_size` / `encode_yuyv` | 102-113 / 221-250 | 12 / 30 in the bin build | partly |

### src/config.rs (unowned)
Only error paths remain: `Store::save` (42-63; closures at 55 and 62), `Store::load` (33-40), `generate_key` (67-73). 98.3 % lines, but 10 of 24 branches missed.

### src/gadget.rs (owner **#520**, board-only)
| function | lines | uncovered | status |
|---|---|---:|---|
| `load_udc` | 101-140 | 40 | never called (needs /sys/class/udc) |
| `ascii_to_usage` | 613-658 | 35 | partly |
| `hidg_node` | 184-214 | 31 | never called |
| `setup` | 499-526 | 28 | never called |
| `start_console_login` closure | 242-267 | 26 | never called |
| `key_name_to_usage` | 663-698 | 16 | partly |

`configure` (379-492) and `teardown` (285-319) run against a fake configfs in the test-harness build only.

### src/led.rs (owner **#513**)
97.8 % lines; the misses are small: `Led::find` (99-101, 3 lines, never called), `read_state` (82-94, 2), closures in `soft_blink` (219) and `sleep_while` (248). 8 of 38 branches missed, in `find_in` (105-158) / `soft_blink` (206-239).

### src/lens.rs (unowned)
`measure_once` (201-308): 11 uncovered lines plus a closure at 243. 18 of 60 branches missed (guards in `measure_once`, `line_fit`, `trim_outliers`).

### src/libcamera.rs (unowned, board-only: needs libcamera tools)
| function | lines | uncovered | status |
|---|---|---:|---|
| `capture_with` | 528-596 | 69 (bin build) | partly |
| `probe` | 361-383 | 23 | never called |
| `describe_cached` | 418-451 | 34 (bin build) | partly |
| `jpeg_size` | 621-649 | 29 (bin build) | partly |
| `die_with_parent` closure | 151-167 | 17 | never called (pre_exec PDEATHSIG) |
| `calibrate` | 502-514 | 13 | never called |
| `run_locked` | 201-262 | 11 | partly |
| `on_path` | 111-120 | 10 | never called |

### src/main.rs (unowned)
The video-recording code of **#495** does not exist in this tree (b1dd22d): `grep -ri record src/` finds only comments/option names, so no function is attributable to it yet.

| function | lines | uncovered | status |
|---|---|---:|---|
| `main` closure (CLI dispatch, server start) | 842-1026 | 105 | partly |
| `Camera::calibrate` closure | 299-351 | 53 | never called |
| `Camera::request` | 193-226 | 34 (bin build) | partly |
| `Camera::screen_request` | 235-264 | 30 (bin build) | partly |
| `params_from_query` closure | 819-839 | 21 (bin build) | partly |
| `Camera::formats` closure | 364-380 | 17 | never called |
| `press_key` closure | 597-612 | 16 | never called |
| `Camera::point` | 507-521 | 15 | never called |
| `shutdown_signal` closure | 1029-1042 | 14 | never called |

### src/netmgr.rs (owner **#528**, board-only)
| function | lines | uncovered | status |
|---|---|---:|---|
| `pin_psk_only` closure | 292-391 | 100 | never called |
| `hotspot_up` closure | 220-280 | 61 | never called |
| `ensure_usb_ethernet` closure | 461-503 | 43 | never called |
| `scan` closure | 126-162 | 37 | never called |
| `wifi_status` closure | 80-106 | 27 | never called |
| `connect` closure | 186-212 | 27 | never called |

Only the pure parsers/helpers are tested (18.3 % lines, 14.7 % branches).

### src/netmgr/wpa.rs (owner **#536**, board-only)
| function | lines | uncovered | status |
|---|---|---:|---|
| `ensure_usb_ethernet` closure | 709-769 (inner 727-764) | 61 (38) | never called |
| `parse_conf` | 116-154 | 39 (bin build) | partly |
| `start_client` closure | 240-273 | 34 | never called |
| `hotspot_up` closure | 595-628 | 34 | never called |
| `decode_cli` | 283-316 | 34 (bin build) | partly |
| `bring_up` closure | 496-526 | 31 | never called |
| `wifi_status` closure | 333-362 | 30 | never called |

### src/pipeline.rs (unowned)
| function | lines | uncovered | status |
|---|---|---:|---|
| `resolve_corners` | 97-147 | 51 (bin build) / 7 (test build) | partly |
| `describe` | 223-262 | 40 (bin build) | partly |
| `take_screen` | 156-193 | 29 | partly |
| `take_debug` | 197-221 | 25 | never called |
| `frame_lens` | 150-153 | 4 | never called |
| `pick` / `CornerCache::get` | 80-89 / 57-63 | 10 / 7 (bin build) | partly |

### src/screen.rs (unowned)
93.4 % lines, 54 of 274 branches missed. Largest misses are test-only dump helpers never run by design (`tests::dump_scene` 2051-2069: 19; `tests::dump_region` 2031-2045: 15) and production `detect_in` (1355-1436: 12), `rectify` (1455-1511: 10), `refine_with_edges` (412-479: 4). The big detectors (`screen_candidates` 681-857, `line_rect_candidates` 326-404, `best_each` 1076-1131, `glowing_screens` 1186-1228) show 40-177 uncovered lines in the bin build and ~0 in the test build: the fixture-image tests cover them, the CLI/HTTP integration tests do not.

### src/supervisor.rs (owner **#536**, board-only)
| function | lines | uncovered | status |
|---|---|---:|---|
| `run` closure | 376-514 | 139 | never called |
| `join` closure | 158-222 | 65 | never called |
| `go_online` closure | 240-286 | 47 | never called |
| `write_status` closure | 336-362 | 27 | never called |
| `ensure_unique_hostname` closure | 115-140 | 26 | never called |
| `raise_hotspot` closure | 62-79 | 18 | never called |

### src/tailscale.rs (unowned; a real host gap, not board-only)
| function | lines | uncovered | status |
|---|---|---:|---|
| `Login::start` closure | 213-260 | 48 | never called |
| `parse_status` | 52-78 | 27 (bin build) | partly |
| `status` closure | 26-49 | 24 | never called |
| `is_peer` closure | 90-113 | 24 | never called |
| `up_with_key` closure | 116-137 | 22 | never called |
| `set_hostname` closure | 140-153 | 14 | never called |

### src/v4l2.rs (unowned, board-only: V4L2 ioctls)
| function | lines | uncovered | status |
|---|---|---:|---|
| `Device::start_stream` | 307-357 | 51 (bin) / 30 (test) | partly |
| `Stream::drop` | 421-442 | 22 | never called |
| `Device::enum_formats` | 238-260 | 23 (bin) / 7 (test) | partly |
| `Device::enum_framesizes` | 264-288 | 25 (bin) / 6 (test) | partly |
| `iow` | 187-189 | 3 | never called |

### src/web.rs (unowned; the mut-web item covers the handlers by mutation testing)
| function | lines | uncovered | status |
|---|---|---:|---|
| `api_state` closure | 227-300 | 74 | never called |
| `require_key` closure | 38-78 | 41 | partly |
| `tailscale_key` closure | 426-440 | 15 | never called |
| `hostname` closure | 406-419 | 14 | never called |
| `camera_backend` closure | 305-318 | 14 | never called |
| `wifi` closure | 358-367 | 10 | never called |
| `key_generate` closure | 470-479 | 10 | never called |
| `tailscale_logout` closure | 442-450 | 9 | never called |

## Files outside llvm-cov

- **src/setup.html (#537)**: not instrumentable. `tests/setup_page.rs` embeds it with `include_str!("../src/setup.html")` and asserts string/structure properties (4 tests: auth URL not interpolated, https-only login link built via the DOM, PSK cleared after a successful join, password fields ask for new-password). No JavaScript is executed, so page behaviour is untested.
- **lichee/cvi-still (#485)**: C, out of scope. `tests/image_lichee_fetch.rs` only exercises `lichee/fetch-sdk.sh`; nothing builds or runs cvi-still on the host.
- **deploy/lichee (#488/#523)** and the other deploy scripts: shell, out of scope. Run by tests: `tests/lichee_init.rs` (deploy/lichee/S96tailvision), `tests/lichee_s95.rs` (S95tailscaled), `tests/image_lichee_build.rs` (build-image-lichee.sh), `tests/pi_build_image.rs` (build-image.sh), `tests/pi_install.rs` (install.sh), `tests/pi_update_via_bridge.rs` (update-via-bridge.sh), `tests/pi_cli.rs` (tailvision.service sanity).
- **Video recording (#495)**: no recording code in this tree; nothing to measure.

## Raw summary (`cargo +nightly llvm-cov report --branch --summary-only`)

```
Filename                      Regions    Missed Regions     Cover   Functions  Missed Functions  Executed       Lines      Missed Lines     Cover    Branches   Missed Branches     Cover
-----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------
board.rs                          145                 0   100.00%          16                 0   100.00%         108                 0   100.00%          10                 0   100.00%
capture.rs                        602                85    85.88%          39                10    74.36%         306                71    76.80%          32                10    68.75%
config.rs                         286                11    96.15%          35                 2    94.29%         233                 4    98.28%          24                10    58.33%
gadget.rs                        1061               358    66.26%          76                23    69.74%         708               237    66.53%         124                58    53.23%
led.rs                            708                22    96.89%          52                 6    88.46%         492                11    97.76%          38                 8    78.95%
lens.rs                           710                14    98.03%          58                 1    98.28%         441                12    97.28%          60                18    70.00%
libcamera.rs                     1088               164    84.93%         130                42    67.69%         865               136    84.28%          98                39    60.20%
main.rs                           707               540    23.62%          89                62    30.34%         564               384    31.91%          44                37    15.91%
mjpeg.rs                          585                 1    99.83%          38                 0   100.00%         291                 1    99.66%          26                 3    88.46%
netmgr.rs                         692               547    20.95%          65                53    18.46%         529               432    18.34%         102                87    14.71%
netmgr/wpa.rs                    1376               699    49.20%         146                84    42.47%         876               427    51.26%         190               108    43.16%
pipeline.rs                       520               106    79.62%          35                 6    82.86%         322                63    80.43%          36                 7    80.56%
screen.rs                        2361               161    93.18%         205                14    93.17%        1587               104    93.45%         274                54    80.29%
screen/multi.rs                   599                 3    99.50%          34                 0   100.00%         414                 3    99.28%         120                 8    93.33%
supervisor.rs                     752               512    31.91%          63                41    34.92%         510               350    31.37%         110                88    20.00%
tailscale.rs                      355               138    61.13%          41                15    63.41%         298               138    53.69%          38                32    15.79%
touch.rs                          365                 0   100.00%          16                 0   100.00%         223                 0   100.00%          42                10    76.19%
v4l2.rs                           357               128    64.15%          24                 4    83.33%         245               107    56.33%          32                22    31.25%
web.rs                            895               249    72.18%          90                38    57.78%         664               207    68.83%          70                42    40.00%
-----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------
TOTAL                           14164              3738    73.61%        1252               401    67.97%        9676              2687    72.23%        1470               641    56.39%
```
