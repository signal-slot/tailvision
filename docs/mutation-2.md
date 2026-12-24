<!-- SPDX-License-Identifier: MIT -->

# Mutation testing 2: the "No open plan" survivors of `src/lens.rs`, `src/mjpeg.rs`, `src/touch.rs` and `src/netmgr.rs`

Follows [mutation.md](mutation.md) section 6.2 ("No open plan: new plan
needed"), plan #594 Track A. Host only: nothing here was run on a board.

Every number in this file was measured again for it, at the baseline and at
the tip, rather than copied from the commit messages (they are cross-checked
in [section 6](#6-cross-check-against-the-commit-messages)).

## 1. Method

- cargo-mutants **27.1.0** (`cargo install cargo-mutants --locked --version
  27.1.0 --root "$CONNECTED_DEPS_DIR/cm"`).
- **Baseline** `100365f` (a `git worktree` of it) and **tip** `9baf58d`. The
  tests added by plan #594 are the only difference in `src/touch.rs`,
  `src/lens.rs` and `src/mjpeg.rs`; in `src/netmgr.rs` the tests plus one
  test seam (`local_dns_conf`, see section 5). The production lines of
  `lens.rs` are the same at both commits; in `mjpeg.rs` a comment above the
  `ensure_dht` check moves the equivalent mutant from line 72 to 74.
- Every run built in cargo-mutants' own scratch copy under `$TMPDIR`
  (never `/tmp`); no `CARGO_TARGET_DIR` was shared between `-j` jobs.
- `touch.rs`, `mjpeg.rs`, `netmgr.rs`:

  ```
  cargo mutants --file src/<f>.rs --timeout-multiplier 3 -j 2 -- --bin tailvision -- <f>::
  ```

  The tests are restricted to the unit-test binary and the file's own module.
  In cargo-mutants' scratch copy, which is not a git checkout,
  `tests/lichee_s25_patch.rs script_header_and_git_mode` fails, so an
  unrestricted run stops at the unmutated baseline.
- `lens.rs`, measure side (see the scope note in section 3):

  ```
  cargo mutants --file src/lens.rs --timeout 300 -j 3 \
    --exclude-re "lens.rs:([0-9]|[1-9][0-9]|1[0-6][0-9]|17[0-6]):" \
    -- --bin tailvision -- lens:: screen::tests::measures_the_lens_from_the_screen_edges
  ```

  A fixed `--timeout 300` instead of the multiplier: the whole-suite test
  takes 80 to 110 s under three parallel jobs, and the automatic timeout is
  too short then. `lens::` plus the one `screen::` test are the only tests
  that reach `measure`.

## 2. Results

| File | Commit | Mutants | Caught | Missed | Unviable | Timeout |
|---|---|---:|---:|---:|---:|---:|
| `src/touch.rs` | baseline `100365f` | 62 | 57 | 3 | 2 | 0 |
| `src/touch.rs` | tip `9baf58d` | 62 | 60 | 0 | 2 | 0 |
| `src/lens.rs` (lines 177+) | baseline `100365f` | 258 | 218 | 37 | 3 | 0 |
| `src/lens.rs` (lines 177+) | tip `9baf58d` | 258 | 253 | 2 | 3 | 0 |
| `src/mjpeg.rs` | baseline `100365f` | 44 | 43 | 1 | 0 | 0 |
| `src/mjpeg.rs` | tip `9baf58d` | 44 | 43 | 1 | 0 | 0 |
| `src/netmgr.rs` | baseline `100365f` | 141 | 83 | 56 | 2 | 0 |
| `src/netmgr.rs` | tip `9baf58d` | 142 | 138 | 2 | 2 | 0 |

Missed at the tip (4 in all, none open as a test gap except the two
`internet_reachable` ones, which need a production change):

- `lens.rs:224:22` `<` -> `<=` in `measure_quad`: equivalent.
- `lens.rs:273:14` `<` -> `<=` in `measure_quad`: equivalent.
- `mjpeg.rs:74:20` `<` -> `<=` in `ensure_dht`: equivalent.
- `netmgr.rs:494:5` `internet_reachable` -> `true` and -> `false`: a real TCP
  connect to `login.tailscale.com:443`, not a command wrapper (section 5).

## 3. `src/lens.rs`

**Scope.** Lines 177 and up: `Display for Measurement`, `measure`,
`measure_once`, `measure_quad`, `downscale_factor`, `assign_side`,
`search_lambda`, `undistort_normalised`, `line_fit`, `trim_outliers`,
`straightness`, `median` (258 of the file's 378 mutants). Not measured:
lines 1 to 176 (`Profile`, `Lens`; 120 mutants). None of the survivors that
section 6.2 lists is in them. The mut-lens item reported that an interrupted earlier run had tested 47 of
them with 0 missed; that is not part of the numbers above.

Line numbers: section 6.2 and the table in mutation.md use the numbering from
before `f3c6e13` (which extracted `downscale_factor`, `assign_side` and
`search_lambda`). The "now" column is the numbering at `100365f` and at the
tip (identical, only the tests differ). Rows match by function and operator.

Mutants missed at the baseline, 37 (the tip run lists every one of them as
caught except the two equivalents):

| Section 6.2 row | Now | Mutants missed at baseline | Verdict at the tip |
|---|---|---|---|
| tiny-screen bail (`reach`, doc 282/284) | 271:23, 271:29, 271:35, 273:14 | 271: `*` -> `+`, `/`, `+` -> `-` (5); 273:14 `<` -> `==`, `<=` | 271 and 273 `==`: caught by `measure_rejects_a_tiny_screen`. **273:14 `<=`: equivalent**, it differs only when the farthest edge point is at exactly 0.6 focal lengths, an exact float tie |
| three-sides minimum (doc 273) | 262:20 | `<` -> `==`, `<=` | caught by `measure_needs_three_sides` |
| rms units (doc 317-319) | 285:30, 286:42, 287:39 | `*` -> `/` (285), `*` -> `+`, `/` (286, 287) | caught by `rms_values_are_in_pixels_and_ordered` |
| blank/too-small guard (doc 198) | 198:22, 198:44, 198:73, 198:26, 198:48 | `<` -> `==`, `<=` (6); `\|\|` -> `&&` (2) | caught by `measure_rejects_tiny_and_blank_frames_with_the_right_reason` |
| edge threshold (doc 232) | 238:20 | `1.33 * median` `*` -> `+`, `/` | caught by `edge_threshold_scales_with_the_median_brightness` |
| edge band (doc 234) | 240 | none missed | already caught at baseline; `edge_band_scales_with_frame_size` pins it explicitly |
| `trim_outliers` (doc 355/365) | 388:18, 398:38 | `<` -> `<=` (min points), `/` -> `%` (median index) | caught by `trim_outliers_at_exactly_min_points` and `trim_outliers_keeps_noisy_but_straight_points`; `trim_outliers_keeps_every_point_of_an_exact_line` guards the exact-line case |
| doc 204 | 204:9 | delete `rms_px_before` | caught by `measure_reports_the_starting_lambdas_error_as_before` |
| doc 179 | 179:9 | `Display::fmt` -> `Ok(Default)` | caught by `display_formats_all_fields` |
| doc 249:21 | 308:17 | `len2 < 1.0` -> `==`, `<=` | caught by `assign_side_skips_a_side_shorter_than_a_pixel` and `assign_side_keeps_a_side_of_exactly_a_pixel` |
| doc 257 (nearest side) | 316:52 | `d < bd` -> `<=`, `==`, `>` | caught by `assign_side_takes_the_nearer_of_two_sides` |
| doc 257 (band limit) | 316:14 | `d < band` -> `<=` | caught by `assign_side_band_excludes_its_limit` |
| doc 302/306 (tie in the search) | 339:14, 348:20 | `c < best_cost` -> `<=`; `cost(a) < cost(b)` -> `<=` | both caught by `search_lambda_on_a_flat_cost_stays_by_the_start` (checked by hand on each mutant: the test fails) |
| doc 217-229 (downscale) | 223-235, 295 | `k < 1.0` (224:22) -> `<=` | **224:22 equivalent**: `imageops::resize` copies the image when the size is unchanged, so `k == 1.0` gives the same pixels either way |

Rows of section 6.2 that were **already caught at the baseline** (no mutant
of them is in the baseline missed list), by the tests of `f3c6e13`:

| Section 6.2 row | Test |
|---|---|
| 217-229 downscale (now 223-235 and `downscale_factor` at 295, except the tie above) | `measure_on_a_frame_wider_than_1024` |
| 295 pincushion grid bound (now `GRID_*` in `search_lambda`) | `measure_recovers_a_pincushion_lens` |
| 302/306 golden-section window and direction (now 342-350) | `measured_lambda_is_refined_below_the_grid_step` |
| 252 side window 8 % to 92 % (now `assign_side`) | `edge_points_cover_the_middle_84_percent_of_each_side` |
| 300 grid loop timeouts (2 mutants) | the loop is bounded since `f3c6e13`: no timeout at either commit |

The two lens misses at the tip are therefore both equivalent ties
(224:22 and 273:14 `<=`). The 37 baseline misses are 35 in `measure*`,
`assign_side` and `search_lambda`, and 2 in `trim_outliers`.

## 4. `src/touch.rs` and `src/mjpeg.rs`

`touch.rs`, `frame_to_screen` (62 mutants). Section 6.2 item 1 names lines
72 and 84; they are 75 and 96 at the baseline. A third survivor, 87:38, was
not on the list.

| Section 6.2 row | Now | Mutant | Verdict |
|---|---|---|---|
| touch.rs:72 | 75:37 | `\|\|` -> `&&` (frame bound) | caught by `frame_bound_rejects_one_axis_even_when_the_screen_extends_past_it` (the frame bound is shadowed by the screen bound unless the quad extends past the frame) |
| touch.rs:84 | 96:41 | `\|\|` -> `&&` (detected-screen bound) | caught by `one_axis_out_of_range_is_rejected` |
| not listed | 87:38 | `&&` -> `\|\|` (all-finite corners) | caught by `a_single_non_finite_corner_coordinate_is_rejected` (runs on a deadline thread: a defeated guard would hang the SVD) |

The assignment of the first two tests to the two mutants is the one in
`b1cc5a7`'s message; I measured that all three mutants are missed before and
caught after, not which of the new tests kills which.

`mjpeg.rs` (44 mutants, identical before and after):

| Section 6.2 row | Now | Mutant | Verdict |
|---|---|---|---|
| mjpeg.rs:97 | `i += 2` (standalone marker) | `-= 2` and the like | caught at the baseline by `standalone_marker_after_a_segment_is_skipped_by_two` |
| mjpeg.rs:72 | 72:44 | `\|\|` -> `&&` | caught at the baseline by `half_matching_soi_passes_through` |
| mjpeg.rs:72 | 72:20 (74:20 at the tip) | `<` -> `<=` in `ensure_dht` | **equivalent**: a 4-byte frame ends the scan at once and the same bytes come out; the reason is a comment above the check since `2a396d9` |

Section 6.2 item 8 ("mjpeg.rs:97, 72") and item 9 ("5 mjpeg timeouts") are
stale: those survivors were caught, and the five timeouts were removed,
already by `fee30b6` (bounded scan loop; the rows are in mutation.md section
5). At `100365f` there are 0 timeouts in `mjpeg.rs`, and 0 in `lens.rs`.
No test was added for `mjpeg.rs` by plan #594.

## 5. `src/netmgr.rs`

141 mutants at the baseline, 56 of them missed: `nm`, `nmcli`,
`nmcli_owned`, the async wrappers, `pin_psk_only`, `ensure_usb_ethernet`,
`set_hostname`, `write_local_dns` and so on, because nothing ran a command.
`8a09a86` adds a command shim: each test re-runs the test binary as a child
for that one test, with `PATH` set to a fresh directory under `$TMPDIR` that
holds only fake `nmcli`, `busctl`, `hostname`, `hostnamectl`, `raspi-config`,
`iw`, `rfkill` (and `wpa_cli`, `udhcpc` for the case without NetworkManager)
scripts. They log their argv; the tests assert on those calls. No real
command is run and the parent's `PATH` is never changed. `nm()` has a
per-process `OnceLock`, so every child starts fresh. The one test seam
is `local_dns_conf()`, which is `LOCAL_DNS_CONF` in every build and, in test
builds only, the path in `TAILVISION_NETMGR_SHIM_DNS_CONF`, so no test writes
`/etc`; it adds the 142nd mutant (`local_dns_conf` -> `Default`), caught.

| Section 6.2 row | Mutants missed at baseline | Verdict at the tip |
|---|---|---|
| `nm` | `-> true`, `-> false` | caught by `shim_nm_is_true_with_nmcli_on_path` and `shim_nm_is_false_without_nmcli_and_set_country_goes_to_wpa` |
| `nmcli`, `nmcli_owned` | `-> Ok(String::new())`, `Ok("xyzzy")`, `delete !` | caught by the shim tests below (every wrapper goes through them) |
| `wifi_status` | `delete !`, `-> Ok(Default)`, `==` -> `!=` | caught by `shim_wifi_status_reads_state_then_address` |
| `any_online` | `-> Ok(true)`, `Ok(false)`, `delete !` | caught by `shim_any_online_parses_dev_status` |
| `ensure_client` | `delete !`, `-> Ok(())` | caught by `shim_scan_saved_forget_and_activate` (NetworkManager) and `shim_nm_is_false_without_nmcli_and_set_country_goes_to_wpa` (wpa backend) |
| `scan`, `saved_networks`, `forget`, `activate` | `delete !`, `-> Ok(vec![...])`, `-> Ok(())` | caught by `shim_scan_saved_forget_and_activate` |
| `connect` | `-> Ok(())`, `delete !` | caught by `shim_connect_replaces_then_adds_and_activates` |
| `hotspot_up`, `hotspot_down` | `delete !`, `-> Ok(())` | caught by `shim_hotspot_up_and_down` |
| `pin_psk_only` | `-> ()`, guard `p != "/"` -> `true`, `false`, `!=` -> `==`, `&&` -> `\|\|` (2) | caught by `shim_pin_psk_only_restarts_the_ap_network_as_wpa_psk` (success, failing first and last `set-property`, `GetInterface` failure, a `/` as `CurrentNetwork` before the real one, checked through captured tracing output) |
| `set_country`, `radio_on` | `-> ()`, `delete !` | caught by `shim_set_country_and_radio_on` |
| `ensure_usb_ethernet` | `-> ()`, `delete !` (2) | caught by `shim_ensure_usb_ethernet_adds_once_then_brings_up` |
| `hostname`, `set_hostname`, `write_local_dns` | `-> Ok(String::new())`, `Ok("xyzzy")`, `delete !` (3 + 2), `-> ()`, guard `cur == text` -> `true`, `false`, `==` -> `!=` | caught by `shim_hostname_and_set_hostname` |
| `internet_reachable` (494:5) | `-> true`, `-> false` | **still missed**: a real TCP connect to `login.tailscale.com:443`, which is not a command wrapper. To catch them the address has to become a parameter (a production change) or the test needs network access |

The two misses are the only ones in the file; there are 0 timeouts.

## 6. Cross-check against the commit messages

| Commit | Their numbers | My numbers | Difference |
|---|---|---|---|
| `b1cc5a7` touch | 62: 57/3/2/0 before, 60/0/2/0 after | same | none |
| `2a396d9` mjpeg | 44: 43 caught, 1 missed, 0 timeouts, before and after | same | line 72:20 is 74:20 at the tip (a comment was added) |
| `8a09a86` netmgr | 141: 83/56/0 timeouts/2 unviable before; 142: 138/2/0/2 after | same | none |
| `9baf58d` lens | before: 150 mutants (lines 177-347 plus `trim_outliers`): 36 missed, 3 unviable; after: 145 caught, 2 missed, 3 unviable | 258 mutants (all of lines 177+): 37 missed, 3 unviable before; 253 caught, 2 missed, 3 unviable after | scope is wider, not different: the 108 extra mutants are `line_fit`, `straightness`, `median`, `undistort_normalised` and the like, all caught at both commits. The one more baseline miss is `348:20` (`cost(a) < cost(b)` -> `<=`), which the message does not list; it is caught at the tip by the same test that catches 339:14 |

The sources of these numbers are the four commits in `git log
100365f..HEAD -- src/touch.rs src/lens.rs src/mjpeg.rs src/netmgr.rs`; the
runs themselves are in `$TMPDIR` of the task that wrote this file
(`out-{base,tip}-<file>/mutants.out`) and are not kept.

## 7. Still open

- `src/netmgr/wpa.rs` G2 to G13 belong to plan #591, which is also changing
  `docs/mutation.md`. **G10 (`wpa.rs` `network_id`) stays open until #591 has
  merged.** Nothing in this file touches `wpa.rs`.
- `netmgr.rs` `internet_reachable` (two misses): split it into a version that
  takes the address and test that against a local socket. New work, not done.
- `lens.rs` lines 1 to 176 (`Profile`, `Lens`) were not re-measured.
- Section 6.2 of mutation.md itself still shows the old rows; it was not
  edited (plan #591 owns that file).
