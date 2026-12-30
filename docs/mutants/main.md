# Mutation testing: src/main.rs

Track B+ of plan #545. Host only, x86_64, no device. Nothing was changed except this file.

## Command

```sh
cargo install --locked cargo-mutants --root "$CONNECTED_DEPS_DIR/cargo-tools"   # cargo-mutants 27.1.0
cargo mutants --file src/main.rs --timeout 400 --build-timeout 900 -j3 \
    -- --bin tailvision --test http_surface --test pi_cli --test setup_page
```

* cargo-mutants **27.1.0**, rustc stable x86_64-unknown-linux-gnu.
* The test command was narrowed from the full `cargo test` to the targets that can see
  `main.rs`: the unit tests of the binary (`src/web.rs` tests use `crate::Cli`, `crate::Camera`,
  `crate::TailvisionServer`, `crate::shot_jpg`, `crate::jpeg_response`), `http_surface` and
  `pi_cli` (both run the real binary) and `setup_page`. The other integration tests
  (`image_lichee_*`, `lichee_*`, `pi_build_image`, `pi_install`, `pi_update_via_bridge`) only drive
  shell scripts and never reach code in `main.rs`; leaving them out only saved time.
  `main.rs` has no `#[cfg(test)]` module of its own.
* Baseline (unmutated): 87 s build + 152 s test. Mutant runs took 3 h wall with 3 jobs.
* The default `cargo test` of an unmutated tree passes in a clean target directory. Pitfall found on the
  way: if `CARGO_TARGET_DIR` is shared between `cargo mutants` and a plain `cargo test`, the plain run
  reuses artifacts built in cargo-mutants' temporary copy, bakes the wrong `CARGO_MANIFEST_DIR` into
  the tests and fails ~60 of them with ENOENT (fixtures, scripts). Do not share a target dir.

## Totals

| generated | caught | missed | unviable | timeout |
|---:|---:|---:|---:|---:|
| 74 | 18 | 50 | 5 | 1 |

Of the 50 missed: **44 real gaps**, **1 equivalent**, **5 device-only / wiring**.

Timeout (not counted as missed): `main.rs:365 Camera::formats -> Ok(String::new())`. Its test run
took longer than the 400 s limit (other mutants needed up to 291 s under load with 3 jobs), so this
is most likely load, not a hang caused by the mutant; it was not re-run alone. Treat as unverified;
`list_formats` is covered by the gap below anyway.

## What is already killed

The 18 caught mutants are in `Camera::request`, `screen_request` (whole body), `formats` (`Ok("xyzzy")`),
`take_screenshot`, `get_info`, `shot_jpg`, `HttpError::into_response`, `jpeg_response`, the `w` query
parameter and `params_from_query` (whole body), `main` (`Ok(())`, the `!`, `&&` and `<`→`>` in the password
check) and `shutdown_signal`. Two `calibrate` constants (`vec![1]` with `None` / `Some(String::new())`) and
`press_key`'s `|=`→`&=` were also reported caught although no test in the repository calls `calibrate`
or reaches `press_key`'s modifier code without a gadget; those three are unexplained (probably failures of
the mutated tree under load, or the sibling mutants masking them) and are not relied on.
The existing tests reach `main.rs` through `web.rs` (HTTP gate, `/shot.jpg` 500s, `jpeg_response`
headers), `http_surface` (`initialize`, `tools/list`, 401s) and `pi_cli` (`--help` flags).
Nothing calls an MCP tool other than `tools/list`, and nothing exercises `/screen.jpg` or
`/debug.jpg` past the 401, which is where most gaps below come from.

## Missed mutants

"Sketch" numbers refer to the sketches below the table. Location is `src/main.rs:line:col`.

| # | Location | Mutant | Class | Why |
|---|---|---|---|---|
| 1 | 238:24 | `Camera::screen_request`: guard `v.len() == 4` → `true` | real gap | S1 |
| 2 | 238:24 | same guard → `false` | real gap | S1: four points are rejected and nobody notices |
| 3 | 238:32 | `==` → `!=` | real gap | S1 |
| 4 | 252:67 | delete `-` in `clamp(-0.5, 0.5)` | real gap | S2: negative margin (grow) is forced to +0.5 |
| 5 | 268:9 | `lens_profile` → `None` | real gap | S3 |
| 6 | 269:25 | `lens_profile`: delete `!` (`lens_fixed`) | real gap | S3 |
| 7-13 | 300:9 | `Camera::calibrate` → `Ok((Default, vec, None/Some))` (7 variants) | real gap | S4: the UVC refusal ("calibration needs the CSI camera") is never asserted |
| 14 | 340:28 | `calibrate`: guard `self.lens_fixed` → `false` | real gap (hard) | S5: needs a fake still program and a measurable frame |
| 15 | 340:28 | same → `true` | real gap (hard) | S5 |
| 16 | 354:9 | `Camera::unlock` → `Ok(())` | real gap | S6: the lock is never cleared nor saved |
| 17 | 420:5 | `csi_backend` → `Default::default()` (= `Backend::V4l2`) | real gap | S7: pure function, untested |
| 18 | 481:5 | `tool_error` → `Default::default()` | real gap | S8 |
| 19 | 485:5 | `image_result` → `Default::default()` | real gap | S9 |
| 20-23 | 508:9 | `TailvisionServer::point` → `Ok((0,0))`, `(0,1)`, `(1,0)`, `(1,1)` | real gap | S10: screen→digitizer mapping and the "take_screenshot first" error unasserted |
| 24 | 529:9 | `tap` → `Ok(Default)` | real gap | S11 |
| 25 | 553:9 | `swipe` → `Ok(Default)` | real gap | S11 |
| 26 | 577:9 | `type_text` → `Ok(Default)` | real gap | S11 |
| 27 | 598:9 | `press_key` → `Ok(Default)` | real gap | S11 |
| 28 | 653:9 | `capture_debug` → `Ok(Default)` | real gap | S12 |
| 29 | 667:12 | `calibrate_camera`: delete `!` | real gap | S13 |
| 30 | 667:9 | `calibrate_camera` → `Ok(Default)` | real gap | S13 |
| 31 | 688:9 | `list_formats` → `Ok(Default)` | real gap | S12 |
| 32 | 787:5 | `screen_jpg` → `Ok(Default)` | real gap | S14: `/screen.jpg` has no test past the 401 |
| 33 | 798:5 | `debug_jpg` → `Ok(Default)` | real gap | S14 |
| 34 | 830:9 | `params_from_query`: delete field `height` | real gap | S15 |
| 35 | 831:9 | delete field `skip_frames` | real gap | S15 |
| 36 | 832:9 | delete field `quality` | real gap | S15 |
| 37 | 833:9 | delete field `output_width` | real gap | S15 |
| 38 | 834:9 | delete field `output_height` | real gap | S15 |
| 39 | 835:9 | delete field `reuse_detection` | real gap | S15 |
| 40 | 835:64 | `v == "1"` → `!=` | real gap | S15 |
| 41 | 868:63 | `main`: `len() < 8` → `<=` | real gap | S16: an 8-character hotspot password is the boundary |
| 42 | 868:63 | `<` → `==` | real gap | S16: a short password is accepted |
| 43 | 875:33 | `main`: wifi country filter `len() == 2` → `!=` | real gap | S17: no test seam, see sketch |
| 44 | 884:9 | delete match arm `("uvc", _)` | **equivalent** | the fall-through arm `_` yields the same `Backend::V4l2` for every input the deleted arm matched (`"uvc"` with or without a CSI probe result matches neither the `"csi"` nor the `"auto"` arm) |
| 45 | 885:9 | delete arm `("csi", _) \| ("auto", Some(_))` | real gap | S18: `--camera csi` must select the CSI backend even with no module found |
| 46 | 904:30 | `main`: lens filter `p.lambda != 0.0` → `==` | device-only | needs `libcamera::probe()` to return a camera whose model has a lens profile; `lens::for_model` and `with_lambda` are tested in `lens.rs` (see mut-lens) |
| 47 | 918:36 | `extra.ethernet`: `\|\|` → `&&` | device-only | `extra` is only read when `Gadget::setup` returned a gadget, which needs a UDC / configfs |
| 48 | 919:34 | `extra.console`: `\|\|` → `&&` | device-only | same |
| 49 | 963:25 | `gadget.is_some() && extra.ethernet` → `\|\|` | device-only (wiring) | observable only as a spawned `netmgr::ensure_usb_ethernet` (nmcli calls) on a host with `--no-gadget --usb-ethernet`; a PATH shim for `nmcli` could see it, low value |
| 50 | 967:25 | `gadget.is_some() && extra.console` → `\|\|` | device-only (wiring) | same, for `gadget::start_console_login` |

## Failing-test sketches for the real gaps

The tests would live in a new `#[cfg(test)] mod tests` in `main.rs` (or next to `web.rs`'s tests) and
reuse the `test_app(dir, backend)` helper that already builds an `App`/`Camera` with a missing V4L2
device (`src/web.rs`, near line 602; it would have to become `pub(crate)` or be copied). "Over MCP"
means the `Server::start` / `request` helpers of `tests/http_surface.rs`: initialize, send
`notifications/initialized`, then `tools/call`.

* **S1 `screen_request` manual corners** (#1-3). `p.manual_corners = Some(vec![[1.,2.],[3.,4.],[5.,6.],[7.,8.]])`
  → `Ok` with `manual_corners == Some([(1.,2.),(3.,4.),(5.,6.),(7.,8.)])`; with 3 points and with 5 points
  → `Err` whose text contains "exactly four". Kills `true` (3 points would index `v[3]` and panic), `false`
  (4 points rejected) and `!=`.
* **S2 margin clamp** (#4). `margin_ratio: Some(-0.3)` → `options.margin_ratio == -0.3`; also `Some(2.0)` → `0.5`
  and `Some(-2.0)` → `-0.5`. Likewise assert `min_area_ratio: Some(7.0)` → `1.0` while there.
* **S3 lens_profile** (#5-6). Build a `Camera` with `lens: lens::for_model("imx708_wide")` (any profile),
  `config.lens_lambda = Some(0.123)`. `lens_fixed = false` → `lens_profile().unwrap().lambda == 0.123`;
  `lens_fixed = true` → the profile's own lambda; `lens: None` → `None`. Kills `None` and the deleted `!`.
* **S4 calibrate on UVC** (#7-13). `test_app(dir, Backend::V4l2).camera.calibrate().await` →
  `Err` containing "calibration needs the CSI camera". One test kills all seven `Ok(...)` replacements.
* **S5 calibrate lens note** (#14-15, hard). With a fake `--csi-still` script (as `fake_still` in `web.rs`
  does) printing a decodable fixture JPEG of a bright screen, a `Camera` with a lens profile and
  `lens_fixed = true` returns a note starting "lens measured" and ending "not applied because --lens-lambda is set",
  and `config.lens_lambda` stays `None`; with `lens_fixed = false` the note says "applied" and
  `config.lens_lambda == Some(_)` and the store file holds it. Needs `libcamera::calibrate` to work against the
  fake program; if that is not practical, mark device-only.
* **S6 unlock** (#16). Config with `camera_lock = Some(CameraLock{..})` saved in the store;
  `camera.unlock().await.unwrap()`; assert `config.read().camera_lock.is_none()` **and** that `Store::load()`
  from the same directory also has `camera_lock == None`.
* **S7 csi_backend** (#17). `Cli::parse_from(["tailvision","--csi-settle-ms","250","--csi-args","--hflip  --vflip"])`,
  `csi_backend(&cli, Some(&CameraInfo{autofocus:true, ..}))` equals
  `Csi{settle:250ms, autofocus:true, lock:None, extra_args:["--hflip","--vflip"]}`; with `None` → `autofocus:false`.
  Kills `Default::default()` (= `V4l2`).
* **S8 tool_error** (#18). `tool_error(anyhow!("inner").context("outer"))` → `code == INTERNAL_ERROR`,
  `message == "outer: inner"`.
* **S9 image_result** (#19). `image_result(&[0xff,0xd8,0xff,0xd9], "note".into())` → two content blocks: image with
  `mime_type == "image/jpeg"` and base64 `"/9j/2Q=="`, then text `"note"`.
* **S10 point** (#20-23). (a) `TailvisionServer::new(camera, None).point(1.,1.,false)` on a fresh `CornerCache` →
  `Err` with "call take_screenshot first". (b) Fill the cache with a known geometry (via `pipeline::take_screen`
  on a fixture, or a `CornerCache` setter if `mut-pipeline` proposes one) and assert the exact `(u16,u16)` for
  the screen's centre and a corner in both `frame_coords` modes, e.g. centre → `to_digitizer` midpoint (about
  `(16384, 16384)`), top-left → `(0, 0)` and bottom-right → `(32767, 32767)` (check the real range in `touch.rs`);
  distinct values kill all four constant mutants.
* **S11 gadget tools without a gadget** (#24-27). Over MCP, `tools/call` for `tap {x:1,y:1}`, `swipe {x1,y1,x2,y2}`,
  `type_text {text:"a"}` and `press_key {key:"a"}` on a server started with `--no-gadget` (as `http_surface` does) →
  JSON-RPC error with code -32603 and message containing "USB gadget is not active". Today a mutant returning
  `Ok(Default)` is indistinguishable. The success paths need a real `Gadget` (UDC) and stay device-only; but the
  argument checks run after `gadget()` and so are unreachable on the host unless `Gadget` gets a test double:
  worth raising with the owner of `gadget.rs` (#520).
* **S12 capture_debug / list_formats errors** (#28, #31). Over MCP with the nonexistent `--device`:
  `tools/call capture_debug {}` and `tools/call list_formats {}` → an error (not a result) whose message contains
  the device path (as `shot_jpg_failure_is_a_500_with_the_reason` does for HTTP). The `Ok(Default)` mutant returns an
  empty success.
* **S13 calibrate_camera** (#29-30). Over MCP on the UVC backend: `calibrate_camera {}` → error containing
  "calibration needs the CSI camera" (kills `Ok(Default)` and the deleted `!`, which would take the unlock branch);
  `calibrate_camera {"lock":false}` → success text "camera back to automatic focus, exposure and white balance".
* **S14 /screen.jpg and /debug.jpg** (#32-33). Copy `shot_jpg_failure_is_a_500_with_the_reason` for `/screen.jpg`
  and `/debug.jpg`: 500, `text/plain`, body contains the device path; `?w=wide` → body contains "query parameter w".
  Also assert 401 without the key for `/screen.jpg` (only `/shot.jpg` and `/debug.jpg` are checked today).
* **S15 params_from_query** (#34-40). `params_from_query(&app, &HashMap::from([("w","640"),("h","480"),("skip","3"),
  ("q","250"),("ow","800"),("oh","600"),("reuse","1")])).await.unwrap()` → `shot.width == Some(640)`,
  `shot.height == Some(480)`, `shot.skip_frames == 3`, `shot.quality == 100` (clamped), `jpeg_quality == 100`,
  `options.output_width == Some(800)`, `options.output_height == Some(600)`, `reuse_detection == true`; with
  `reuse=0` or absent → `false`; with `h=x` → `Err` containing "query parameter h". Only `w` is covered today.
* **S16 hotspot password length** (#41-42). Process-level, like `http_surface::Server::start`: run the binary with
  `--hotspot-password abcdefg` (7 chars) → exits non-zero, stderr contains "at least 8 characters", and no listener;
  `--hotspot-password abcdefgh` (8) → starts and serves; `--hotspot-password ""` → starts (empty is allowed).
  A smaller, faster alternative is to extract the check into `fn hotspot_password(cli) -> Result<String>` and unit-test it.
* **S17 wifi country** (#43). `wifi_country` only reaches `App` and is used by netmgr/supervisor, so no host
  assertion sees it. Extract `fn wifi_country(cli) -> Option<String>` and test: file `"jp\n"` → `Some("JP")`,
  file `"JPN"` → `None`, `--wifi-country de` wins over the file, missing file → `None`.
* **S18 `--camera csi`** (#45). Start the binary with `--camera csi` and no CSI module (host default) and call
  `calibrate_camera` over MCP: the error must **not** be "calibration needs the CSI camera" (the CSI backend was
  chosen, so it fails later trying to run the still program); with `--camera uvc` it must be that message.
  Companion cases: `auto` with no module → UVC message.

## Handoff

* `src/main.rs` has no open owning plan in the git log (the open plans own `netmgr/wpa.rs`, `supervisor.rs`,
  `netmgr.rs`, `gadget.rs`, `touch.rs`, `led.rs`, `setup.html`, video recording, `cvi-still`, `deploy/lichee`).
  The test gaps above can go to whichever plan next edits `main.rs`, or to a small standalone plan; no plan blocks it.
* Cheapest wins, none of which need a device or a refactor: S4, S6, S7, S8, S9, S11 (no-gadget errors), S12,
  S13, S14, S15, S18. They kill 29 of the 44 real gaps.
* Needs a small seam in `main.rs` first: S16/S17 (extract the password and country checks out of `main`), S10(b)
  (a way to put a known geometry into `CornerCache`; touches `pipeline.rs`, see mut-pipeline), S5 (a fake still
  program that `libcamera::calibrate` accepts).
* Handoff by file: `main.rs` (all of the above); `web.rs` (`test_app` should be shared; mut-web owns that file's
  report); `gadget.rs`/`touch.rs` (#520) for a gadget test double that would let the success paths of
  `tap`/`swipe`/`type_text`/`press_key` be tested; `pipeline.rs` for the geometry setter.
* Device-only code left untested on purpose: lens filter on a probed CSI model (#46), USB Ethernet/console
  enablement (#47-50).
* mutants-readme: totals for this module are 74 / 18 caught / 50 missed / 5 unviable / 1 timeout; 44 real gaps,
  1 equivalent, 5 device-only.

## Re-measured (plan #604, cargo-mutants 27.1.0)

The plan's report is [docs/mutation-4.md](../mutation-4.md) (mutation-4); it holds the before/after totals,
the verdicts and the production changes. **Nothing ran on a board.** Host only, in four shards
(`--shard n/4`), each scoped to the root-module tests of the bin, with `tests/http_surface.rs` added where noted;
the whole bin suite is too slow per mutant (about 610 s). Match survivors by function, not by line; the lines
above are from b1dd22d.

| | mutants | caught | missed | unviable | timeout |
|---|---:|---:|---:|---:|---:|
| b1dd22d (Totals above) | 74 | 18 | 50 | 5 | 1 |
| shard 2/4 | 44 | 35 | 3 | 6 | 0 |
| shard 3/4 (bin + `http_surface`) | 44 | 41 | 2 | 1 | 0 |
| shard 4/4 | 41 | 28 | 8 | 5 | 0 |
| shard 1/4 (re-run at 0d65564, bin only; half A 25/15/0/10, half B 25/23/0/2) | 50 | 38 | 0 | 12 | 0 |

The shard survivors were closed afterwards by tests (`0d8c9f3`, `33a8f5f`, `f78707a`, `6724bf9`, `41cd25b`,
`390906a`, `f76cbd9`) and by two extractions. Status of the old rows, by function:

* #46 (lens filter) is now `startup_lens`; #49 and #50 (`gadget.is_some() && extra.*`) are now `usb_start`.
  All are tested in `startup_decision_tests` and caught (741b5a5).
* `press_key` `|=`: caught by `press_key_ors_the_key_and_requested_modifiers`. The b1dd22d "caught" was false.
* `screen_request` `v.len() == 4`: caught by a bin-only test (f76cbd9).
* `record_mp4` body, `record_mp4` `!=` to `==` and the `("csi", _) | ("auto", Some(_))` arm are caught, but only
  when `tests/http_surface.rs` is in the test scope.
* #44 (`("uvc", _)` arm) stays equivalent. The inline USB Ethernet and console spawns in `main` stay device-only.

Shard 1 was re-run at 0d65564 in two parallel halves with cargo-mutants 27.1.0 (`-f src/main.rs --shard 0/8` and `--shard 1/8`, default slice sharding, `-C --bin=tailvision --timeout 600`, `--skip screen::`; their union is the old `--shard 0/4`): half A 25 tested, 15 caught, 0 missed, 0 timeout, 10 unviable; half B 25 tested, 23 caught, 0 missed, 0 timeout, 2 unviable (`Camera::lens_profile`, `Camera::screen`). Shard 1 is 50 mutants, 38 caught, 12 unviable, no survivor (an earlier serial run at 6aa7186 found 49: 37 caught, 12 unviable), so no shard 1 verdict is open. The four shards sum to 179 mutants (142 caught, 13 missed before their closing tests, 24 unviable); see [mutation-4](../mutation-4.md). Nothing ran on a board.
