# Mutation testing of the host test suite — summary and gap handoff

Track B of plan #545: what the host test suite (unit tests in `src/*.rs` plus `tests/*.rs`)
actually *catches*. Measurement only — **no code, no test and no other document was changed**, and
nothing here was verified on a board.

Every mutation run used `cargo-mutants 27.1.0` on x86_64 Linux, and each module has its own
report with the exact command, the test scoping, the per-mutant table and a failing-test sketch
for every real gap. This file only sums them up and hands the gaps to the plan that owns the file.

Companion documents from the same plan:

- [`docs/test-coverage.md`](../test-coverage.md) — line, region and branch coverage per file from
  `cargo llvm-cov --branch`, plus the largest untested function of each module. Its owner column is
  the authority used below.
- [`docs/test-coverage-deploy.md`](../test-coverage-deploy.md) — hand-built map of the shell
  scripts in `deploy/` and `lichee/` (cargo-mutants cannot see shell), including `lichee/cvi-still`.
- [`docs/test-coverage-setup-html.md`](../test-coverage-setup-html.md) — hand map of `src/setup.html`
  (HTML/JS, likewise not a cargo-mutants target).

The last two cover files that no mutation run touches, so their gaps appear below only in the
handoff sections for #537, #485 and #488/#523.

## Reading the classes

Each report sorts every survivor into:

- **real gap** — the mutant changes behaviour a host test could observe, and no test fails.
  Cheap when a sketch exists, which is the case for almost all of them.
- **equivalent** — no test can tell the mutant from the original (only a log line changes, or a
  one-instant tie). No test is owed.
- **device-only / not host-testable** — needs a camera, V4L2 device, configfs/sysfs, `/dev/hidg*`,
  NetworkManager, `tailscaled`, wpa_supplicant or the real network. Either a seam comes first or
  it stays a board check (#506/#509/#510).
- **unviable** — the mutant does not compile (`Default::default()` for a type without `Default`,
  `||` in a let-chain). Compiler-caught; says nothing about the tests and is not counted anywhere.

## Per-module results

"Generated" is what cargo-mutants produced for the file(s); the outcome columns are summed exactly
as each report recorded them, so a mutant whose report counted a timeout as detected is not
double-counted here.

**Refreshed for plan #604** (summary: [`docs/mutation-4.md`](../mutation-4.md)). Rows other than
screen, wpa, config, board-tailscale, web and touch now carry the latest re-measured section of
their report instead of the b1dd22d figures; the "Real gaps" of those rows are what is still open
(0 each: every gap was closed by a test or classified). Nothing ran on a board. Notes:

- **main** sums four shards measured at different tips (179 mutants: 142 caught, 13 missed, 0
  timeout, 24 unviable). The 13 missed are the survivors shards 2 to 4 found; later tests closed
  them (see [main.md](main.md)), and the equivalent/device-only cells are the b1dd22d
  classification. Shard 1 (at 0d65564, bin only) has 50 mutants: 38 caught, 0 missed, 0 timeout,
  12 unviable. Shard figures: 50 / 38 / 0 / 12 / 0, 44 / 35 / 3 / 6 / 0, 44 / 41 / 2 / 1 / 0
  (bin + `http_surface`) and 41 / 28 / 8 / 5 / 0. Details in [../mutation-4.md](../mutation-4.md).
- **gadget**: whole-file result derived from the 2025-12-25 partial re-run and the `load_udc` run
  (see [gadget.md](gadget.md)); capture-v4l2: capture.rs 81 / 72 / 3 / 0 / 6 plus v4l2.rs
  305 / 261 / 14 / 1 / 29 (the last step derived from verdict rows). libcamera uses the stable
  runs (a loaded run gives 123 / 5 / 9 / 24 for caught / timeout / missed / unviable).
- **screen** and **wpa** are unchanged and still open (plans #472 and #591).

| Module | File(s) | Generated | Caught | Missed | Timeout | Unviable | Real gaps | Equivalent | Device-only | Report |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| lens | `src/lens.rs` | 534 | 523 | 2 | 0 | 9 | **0** | 2 | – | [lens.md](lens.md) |
| pipeline | `src/pipeline.rs` | 220 | 186 | 3 | 3 | 28 | **0** | 3 | – | [pipeline.md](pipeline.md) |
| screen *(partial; open, plan #472)* | `src/screen.rs`, `src/screen/multi.rs` | 218 run / **1814** | 167 | 31 | 3 | 17 | **26** | 8 | – | [screen.md](screen.md) |
| mjpeg | `src/mjpeg.rs` | 44 | 43 | 1 | 0 | 0 | **0** | 1 | – | [mjpeg.md](mjpeg.md) |
| config | `src/config.rs` | 7 | 7 | 0 | 0 | 0 | **0** | 0 | – | [config.md](config.md) |
| board-tailscale | `src/board.rs`, `src/tailscale.rs` | 54 | 24 | 26 | 0 | 4 | **25** | 1 | – | [board-tailscale.md](board-tailscale.md) |
| capture-v4l2 | `src/capture.rs`, `src/v4l2.rs` | 386 | 333 | 17 | 1 | 35 | **0** | 11 | 6 | [capture-v4l2.md](capture-v4l2.md) |
| web | `src/web.rs` (HTTP/MCP handlers) | 78 | 38 | 16 | 0 | 24 | **16** | 0 | – | [web.md](web.md) |
| gadget | `src/gadget.rs` | 266 | 238 | 14 | 3 | 11 | **0** | 8 | 6 | [gadget.md](gadget.md) |
| touch | `src/touch.rs` | 57 | 55 | 0 | 0 | 2 | **0** | 0 | – | [touch.md](touch.md) |
| led | `src/led.rs` | 52 | 44 | 1 | 0 | 7 | **0** | 0 | 1 | [led.md](led.md) |
| netmgr | `src/netmgr.rs` | 181 | 170 | 4 | 0 | 7 | **0** | 2 | 2 | [netmgr.md](netmgr.md) |
| wpa *(open, plan #591)* | `src/netmgr/wpa.rs` | 239 | 118 | 106 | 2 | 12 | **39** | 2 | 65 | [wpa.md](wpa.md) |
| supervisor | `src/supervisor.rs` | 117 | 50 | 44 | 5 | 18 | **0** | 4 | 40 | [supervisor.md](supervisor.md) |
| libcamera | `src/libcamera.rs` | 161 | 126 | 10 | 3 | 22 | **0** | 10 | 0 | [libcamera.md](libcamera.md) |
| main | `src/main.rs` | 179 | 142 | 13 | 0 | 24 | **0** | 1 | 5 | [main.md](main.md) |
| **Total** | | **2793** | **2264** | **288** | **20** | **220** | **106** | **53** | **125** | |

Over the 2793 generated mutants: 2264 caught, 288 missed, 20 timeout, 220 unviable, plus 1
wpa mutant that ended FAILED (a signal to the process group) and is counted as detected. The
288 missed plus screen's 3 timeouts are the 291 survivors. 284 of them are classified in the
table, split 106 real gaps / 53 equivalent / 125 not host-testable; the other 7 are main.rs
shard survivors that later tests closed. The 106 open real gaps are all in the files still held by
other plans: screen 26, board-tailscale 25, web 16 and wpa 39.

Roughly **nine tenths of every viable mutant the suite ran was killed** (2247 of 2535, counting timeouts and the one FAILED), but the per-module spread
is wide and the number is not comparable across rows: the test oracle differed per module (see
*Comparability caveats* below), and screen only got through 12 % of its mutants.

Three modules are effectively clean and need nothing: **`src/touch.rs`** (55/55),
**`src/config.rs`** (7/7) and **`src/board.rs`** (10/10 viable, inside board-tailscale).

## Index of every report at the tip

All 38 `docs/mutants/*.md` files. *Totals* are quoted from the report's own latest "after" (or
only) measurement with cargo-mutants 27.1.0: generated / caught / missed / timeout / unviable. A
timeout is a detected hang unless the report says otherwise. *Open* is the number of survivors
the report still lists as missed (all of them are classified in the report itself; open does not
mean a host test is owed). Counts are copied from each file as it is; where a file keeps an older
table next to a re-measurement, the re-measurement is quoted. Everything ran on the host: **nothing
ran on a board.**

The first sixteen rows are the reports summed in *Per-module results* above; their "Totals" here
are the later re-measurement if the report has one, otherwise the b1dd22d figures from that table.
The plan #604 re-measurements are summarised in [`docs/mutation-4.md`](../mutation-4.md).

| Report | Module(s) | Totals (gen / caught / missed / timeout / unviable) | Open |
|---|---|---|---:|
| [lens.md](lens.md) | `src/lens.rs` | 534 / 523 / 2 / 0 / 9 (b8a19cc, plan #604) | 2 |
| [pipeline.md](pipeline.md) | `src/pipeline.rs` | 220 / 186 / 3 / 3 / 28 (tip, plan #604) | 3 |
| [screen.md](screen.md) | `src/screen.rs`, `src/screen/multi.rs` | 218 run of 1814 / 167 / 31 / 3 / 17 (partial run; **open, plan #472**) | 34 |
| [mjpeg.md](mjpeg.md) | `src/mjpeg.rs` | 44 / 43 / 1 / 0 / 0 (dec4768, plan #604) | 1 |
| [config.md](config.md) | `src/config.rs` | 27 / 25 / 0 / 0 / 2 | 0 |
| [board-tailscale.md](board-tailscale.md) | `src/board.rs`, `src/tailscale.rs` | board 54 / 24 / 26 / 0 / 4 (b1dd22d); tailscale re-measured at 41bfa94: 71 / 67 / 1 / 0 / 3 | 26 + 1 |
| [capture-v4l2.md](capture-v4l2.md) | `src/capture.rs`, `src/v4l2.rs` | capture 81 / 72 / 3 / 0 / 6; v4l2 305 / 261 / 14 / 1 / 29 (3a7bf31 plus the BITRATE_PEAK test, derived) | 3 + 14 |
| [web.md](web.md) | `src/web.rs` | 201 / 165 / 2 / 2 / 32 (839907c) | 2 |
| [gadget.md](gadget.md) | `src/gadget.rs` | 266 / 238 / 14 / 3 / 11 (derived: partial re-run plus the `load_udc` run, see the report) | 14 |
| [touch.md](touch.md) | `src/touch.rs` | 62 / 60 / 0 / 0 / 2 | 0 |
| [led.md](led.md) | `src/led.rs` | 52 / 44 / 1 / 0 / 7 (3a7bf31, plan #604) | 1 |
| [netmgr.md](netmgr.md) | `src/netmgr.rs` | 181 / 170 / 4 / 0 / 7 (dec4768, plan #604, nothing excluded) | 4 |
| [wpa.md](wpa.md) | `src/netmgr/wpa.rs` | 239 / 118 / 106 / 2 / 12 (b1dd22d; **open, plan #591**) | 106 |
| [supervisor.md](supervisor.md) | `src/supervisor.rs` | 117 / 50 / 44 / 5 / 18 (04ab79f, plan #604) | 44 |
| [libcamera.md](libcamera.md) | `src/libcamera.rs` | 161 / 126 / 10 / 3 / 22 (stable runs, 3a7bf31, plan #604) | 10 |
| [main.md](main.md) | `src/main.rs` | per shard, no single total (plan #604): 50 / 38 / 0 / 12 / 0, 44 / 35 / 3 / 6 / 0, 44 / 41 / 2 / 1 / 0, 41 / 28 / 8 / 5 / 0 (shards 1–4; 179 / 142 / 13 / 0 / 24 summed); the survivors were closed by later tests | 0 open host-testable |
| [mp4.md](mp4.md) | `src/mp4.rs`, `src/mp4_probe.rs` | 362 / 341 / 10 / 3 / 8 (the one real gap, `MAX_MOOV`, later closed by `probe_with_limit`) | 9 equivalent |
| [h264_sps.md](h264_sps.md) | `src/h264_sps.rs` | 255 / 244 / 3 / 2 / 6 | 3 equivalent |
| [rpicam_vid.md](rpicam_vid.md) | `src/rpicam_vid.rs` | 264 / 221 / 11 / 18 / 14 | 11 equivalent |
| [tvr1.md](tvr1.md) | `src/tvr1.rs` | 102 / 80 / 0 / 12 / 10 | 0 |
| [frame_timing.md](frame_timing.md) | `src/frame_timing.rs` | 128 / 120 / 2 / 0 / 6 | 2 |
| [luma_region.md](luma_region.md) | `src/luma_region.rs` | 679 / 640 / 38 / 0 / 1 | 38 equivalent |
| [recordings.md](recordings.md) | `src/recordings.rs` | 173 / 166 / 2 / 1 / 4 | 2 |
| [record-caps-params.md](record-caps-params.md) | `src/record_caps.rs`, `src/record_params.rs` | 84 / 75 / 2 / 0 / 7 | 2 equivalent |
| [record-cleanup-report.md](record-cleanup-report.md) | `src/record_cleanup.rs`, `src/record_report.rs` | 141 / 130 / 6 / 1 / 4 | 6 equivalent |
| [board-lock.md](board-lock.md) | `src/board.rs`, `src/camera_lock.rs` | 54 mutants in total; after: board 15 / 4 / 1 timeout / 4 unviable, camera_lock 21 / 0 / 0 / 9. The 4 board survivors are the version-log ones that `wants_version` later closed. | 4 (closed since) |
| [sheets.md](sheets.md) | `src/contact_sheet.rs`, `src/event_sheet.rs` | 260 / 248 / 1 / 7 / 4 | 1 equivalent |
| [encode-exposure.md](encode-exposure.md) | `src/encode_params.rs`, `src/exposure_plan.rs` | 92 / 89 / 1 / 2 / 2 | 1 equivalent |
| [event-occlusion.md](event-occlusion.md) | `src/event_area.rs`, `src/occlusion.rs` | 373 / 368 / 2 / 0 / 3 | 2 equivalent |
| [serve.md](serve.md) | `src/file_serve.rs`, `src/http_serve.rs` | 132 / 108 / 1 / 1 / 22 | 1 |
| [mcp-sensor.md](mcp-sensor.md) | `src/mcp_content.rs`, `src/sensor_modes.rs` | 67 / 57 / 1 / 0 / 9 | 1 |
| [record-meta.md](record-meta.md) | `src/record_headers.rs`, `src/record_meta.rs`, `src/record_preflight.rs` | 62 / 55 / 2 / 0 / 5 | 2 |
| [record-progress-queue.md](record-progress-queue.md) | `src/record_progress.rs`, `src/record_queue.rs` | 63 / 36 / 1 / 6 / 20 (progress 19 / 11 / 0 / 4 / 4; queue 44 / 25 / 1 / 2 / 16) | 1 |
| [refresh-motion.md](refresh-motion.md) | `src/refresh_measure.rs`, `src/scene_motion.rs` | 385 / 371 / 8 / 0 / 6 | 8 equivalent |
| [score.md](score.md) | `src/score_csv.rs`, `src/score_plot.rs` | 208 / 194 / 6 / 6 / 2 | 6 equivalent |
| [record-cvi-keep.md](record-cvi-keep.md) | `src/record/cvi.rs`, `src/record/keep.rs` | 96 / 87 / 0 / 4 / 5 (cvi 27, keep 69; timeouts counted as caught) | 0 |
| [record-mod.md](record-mod.md) | `src/record/mod.rs` | 494 generated, 56 survived the first tests (3 + 53); then `scene_region` (11 killed) and `Analysis` (11 missed to 1) leave about 35 (derived); 14 unviable | ~35 |
| [record-rpicam.md](record-rpicam.md) | `src/record/rpicam.rs` | 313 / 276 / 28 / 0 / 9 | 28 |

Notes on the counts:

- Files in the second block were measured by plan #604 or #600 items, each with a before and an
  after run. Their "Open" figures are the survivors left after the new tests; nearly all are
  classified in the report as equivalent or device-only, and only `record-mod.md`, `gadget.md`
  (`load_udc`) and `capture-v4l2.md` (the `m2m::Encoder` mutants, ~65) hold known host-testable
  work, which running items are changing now. Check those three reports for their latest numbers.
- The first block's rows for `screen` and `wpa` still show the b1dd22d / partial measurement; they
  stay open for plans #472 and #591. Every other row is the plan #604 re-measurement.
- The summed totals in *Per-module results* are the sum of the rows of that table, with the
  caveats listed under it.
- The *Handoff by owning plan* and *Highest-value tests* sections below are the b1dd22d handoff,
  kept for screen, wpa, tailscale, web and the other open files; their gaps in files that plan #604
  closed (main, pipeline, supervisor, libcamera, lens, mjpeg, led, netmgr, gadget, capture) are done.

## Running cargo-mutants 27.1.0

Lessons from the plan #604 items. They supersede the older bullets under *Reproducing a run*
where the two differ. Nothing here ran on a board.

1. **Invocation.** `cargo-mutants mutants --file <f> -j N -- --bin tailvision -- <mod>::`. `cargo
   test` takes one positional filter before the second `--`; with several filters
   (`-- --bin tailvision -- contact_sheet:: event_sheet::`) the second `--` is required, or the
   baseline fails with `unexpected argument` and no mutant is tested. The binary is at
   `$CONNECTED_DEPS_DIR/cm/bin/cargo-mutants` (27.1.0; `cargo install --locked cargo-mutants
   --version 27.1.0 --root "$CONNECTED_DEPS_DIR/cm"` if missing).
2. **Target dirs.** Give each `-j` job its own `CARGO_TARGET_DIR`, or leave it unset (then every
   job builds in its own scratch copy, which is simplest). One shared directory makes the jobs
   reuse each other's test binaries: false timeouts, mutants tested against the unmutated build
   (false survivors), and unviable mutants reported as missed. Sharding (`--shard k/n`, `-j 1`
   per process, own target dir each) is the other safe form. Discard any run made that way.
3. **Filtering `delete field` mutants.** `--re` / `--exclude-re` do not filter them. Use
   `--in-diff` with a made-up diff touching the lines you want. `-F` cannot select unnamed const
   mutants (for example `CID_*`), and it matches on line numbers, which shift after edits.
4. **Speed.** `-C --bin=tailvision` (build only the bin) and `CARGO_PROFILE_DEV_DEBUG=0` shorten
   a run a lot. A first build takes 200–300 s and a mutant 10 s or more on a busy host, so shard.
5. **`tests/lichee_init.rs`.** Keep it out of `-j` > 1 runs unless it has been made robust: its
   timing assertions fail under load and give false catches. The module-scoped runs above never
   include it.
6. **Timeouts.** Under `-j 2` the automatic 20 s timeout (derived from a warm baseline) can
   misreport: slow builds and fsync-heavy tests become false timeouts. Set `--timeout` (and
   `--build-timeout`) explicitly: 120 s for most files, 300 s for the fsync tests of
   `record_meta`. Re-run a surprising survivor or timeout alone at `-j 1` and apply the mutant by
   hand before writing a test for it.
7. **Files included with `#[path]`.** `src/h264_sps.rs`, `mp4_probe.rs`, `rpicam_vid.rs`,
   `frame_timing.rs` and `luma_region.rs` are also compiled into integration-test crates. The
   `--bin tailvision <mod>::` scope does not run those crates, so kills are only undercounted;
   `frame_timing` needs a scratch `mod frame_timing;` in `main.rs` and
   `cargo test --test frame_timing_cases`.
8. **Housekeeping.** `pkill -f cargo-mutants` kills your own shell (the pattern matches its
   command line). Remove `mutants.out/` before committing. A full `cargo test` takes ~15 min
   here, so scope every run to the module.

## Comparability caveats

These matter when reading the table, and every one of them is recorded in the module report:

- **The oracle was not always the whole suite.** `config`, `board-tailscale`, `web` and `touch`
  ran the full `cargo test`; the other twelve scoped it, because the unscoped baseline takes
  145–200 s and the `screen::` tests alone are ~150 s of that. A mutant caught only by a test
  outside a scoped run would show as missed. `supervisor.md` goes further and shows that
  `tests/lichee_init.rs` — which drives a **stub** tailvision and never runs the Rust binary —
  fails under load: its failures produced 23 *false* catches in a first pass. Any mutation run
  that includes `lichee_init` at `-j` > 1 needs its results re-checked.
- **`screen` is partial**: 218 of 1814 mutants (all of `src/screen.rs` up to line 349). All 551
  mutants of `src/screen/multi.rs` and the rest of `screen.rs` were **not run**; nothing in
  [screen.md](screen.md) says anything about them.
- **`netmgr` was run with `--exclude-re 'set_hostname|write_local_dns'`** because those two
  functions write the real hostname and `/etc`. Their mutants were classified by hand instead, so
  `netmgr.rs`'s 18 gaps are a lower bound.
- **A timeout is not always a gap**: mjpeg's 3, wpa's 2 and libcamera's 1 were detected (hang /
  process killed); screen's 3 are survivors; main's 1 is unverified load, not re-run alone.
- **Opt-level made the difference between finishing and not.** Setting
  `CARGO_PROFILE_TEST_OPT_LEVEL`/`CARGO_PROFILE_DEV_OPT_LEVEL` (environment only, no
  `Cargo.toml` change) is ~10× faster for the test run and is what let lens and screen get
  anywhere. Making it permanent needs a `[profile.test]` entry, which is a code change and so
  belongs to a later plan.

## Handoff by owning plan

Only `src/netmgr/wpa.rs`, `src/supervisor.rs`, `src/netmgr.rs`, `src/gadget.rs`, `src/touch.rs`,
`src/led.rs` and `src/setup.html` have an open owner among the mutated files. Everything else is
listed separately below.

### #536 — `src/netmgr/wpa.rs` and `src/supervisor.rs`

| File | Real gaps | Equivalent | Device-only | Report |
|---|---:|---:|---:|---|
| `src/netmgr/wpa.rs` | 39 (14 distinct gaps G1–G14) | 2 | 65 | [wpa.md](wpa.md) |
| `src/supervisor.rs` | 21 (17 host-today + 4 needing a test `App`) | 4 | 22 | [supervisor.md](supervisor.md) |

- wpa: **G1, G2, G4–G9, G11, G12 are hermetic with no refactor** — 26 of the 39. G3, G10, G13, G14
  (13 mutants) each need a small pure extraction first (`rewrite_hosts`, and the other three the
  report names). The 65 device-only mutants need an injectable command runner plus a base-directory
  argument for `CONF`, `RUN_DIR`, the pid files and `/sys`/`/proc` reads; #536 decides whether to
  add them.
- supervisor: **G1, G2, G3, G5, G7 are the 16 cheap host-only mutants, about 40 lines of tests.**
  G4 needs a shared test `App`; G6 needs a seam for `netmgr`/`tailscale`, to be coordinated with
  #528.
- Safety note carried over from wpa.md: a mutant at `66:5` showed `stop_pidfile` can `kill(0, …)`
  and signal the whole process group. Keep `pid_of`'s `pid > 0` guard pinned (G2 pins the use).

### #528 — `src/netmgr.rs`

18 real gaps, 0 equivalent, 11 device-only — [netmgr.md](netmgr.md). The whole gap is one theme:
every function that talks to NetworkManager has no test, because the pure decision logic is
inlined in `async fn`s that call `nmcli()` directly.

- Extract `parse_wifi_status`, `parse_scan`, `parse_saved`, `any_online_from`, `usb_exists`,
  `connect_args`, `valid_hostname`, `local_dns_text` as pure functions → **17 of the 29 missed**.
- `set_hostname` is only tested for *rejections*; nothing accepts a valid name or checks the
  63/64 boundary. `write_local_dns`'s text is untested. Both were excluded from the run for
  safety; after the extraction, re-run `cargo mutants --file src/netmgr.rs` **without**
  `--exclude-re`.
- #528 also shares two web.rs gaps (#537 shares two more) — see below.

### #520 — `src/gadget.rs` and `src/touch.rs`

| File | Real gaps | Equivalent | Device-only | Report |
|---|---:|---:|---:|---|
| `src/gadget.rs` | 108 (91 direct + 17 after a pure extraction) | 6 (log-only) | 17 | [gadget.md](gadget.md) |
| `src/touch.rs` | **0** | 0 | 0 | [touch.md](touch.md) |

`src/touch.rs` needs nothing: 55 of 55 viable mutants killed, 2 unviable. `src/gadget.rs` is the
weakest file measured (score 33 %) — the whole USB report-encoding path has no test. Suggested
order, from gadget.md: **G7** (report encoding; needs a small seam so `send` can write to a temp
file or pipe, and the sketches give exact expected bytes), then **G8 and G9** (two table-driven
tests kill 55 of the 131 survivors), then **G3 and G2** (extract two pure helpers), then G1, G4,
G5, G6 as fake-tree tests in the existing style. Rerun the same command afterwards to check the
score.

### #513 — `src/led.rs`

1 real gap, 1 device-only — [led.md](led.md). The gap is `read_state` line 92: after an unclean
exit the tests assert the restored *trigger* but never the restored *brightness*, so a deleted
`!` in `.filter(|b| !b.is_empty())` survives. One assert in the existing
`find_after_unclean_exit_soft_keeps_first_original`, or a direct `read_state` unit test, kills it.
`Led::find` stays a board check.

### #537 — `src/setup.html`

No mutation run covers this file (it is HTML/JS). Its gaps are in
[`docs/test-coverage-setup-html.md`](../test-coverage-setup-html.md): do **sketch 1** (ban
`innerHTML`) and **sketch 3** (check the page's routes and state fields against `src/main.rs` and
`StateJson`) first — both fit in `tests/setup_page.rs` with no new dependency. The JS-engine
sketches (2, 6–11) need a dev-dependency such as `boa_engine`, which touches `Cargo.toml` and is
outside plan #545.

From the mutation side, `src/web.rs` hands #537 **2 of its 16 survivors** (rows #9–#10,
`index` returning empty/`"xyzzy"` for `GET /`): nothing reads the page's content on an allowed
path, because the integration server only ever sees loopback. The handler itself is unowned.

### #495 — the video-recording files

`src/libcamera.rs` is the only mutated file whose gaps #495 owns: of its 33 real gaps, **G4
(locked-capture arguments), G6 (zero-size crops) and G7 (synthetic `jpeg_size` fixtures)** are the
cheap fixes protecting recorder-shared code; G1–G3 touch process-wide statics (`OnceLock`,
`HANG_LIMIT_S`, `PATH`) and need process-exclusive tests. The file's own `capture_with` /
`describe_cached` parameterized seams are the pattern for making the device-only wrappers
(`calibrate`, `describe()`, `probe()`) host-testable. The still path of `libcamera.rs` has no
owner; #495 does not take it.

`src/capture.rs` and `src/pipeline.rs` hold **no** video-recording code, so #495 does not apply to
them — see the unowned group.

### #485 — `lichee/cvi-still`

No mutation run: `cargo test` does not compile any of it (C, ~2000 lines across `cvi-still.c`,
`imx708.c`, `vcm.c`, `atomic.c`). From
[`docs/test-coverage-deploy.md`](../test-coverage-deploy.md): nothing checks that the arguments
`src/libcamera.rs` passes (`--list-cameras`, `--metadata`, …) are the ones `parse_args` accepts.
First candidate is a flag-contract test between the two; the pure functions
(`parse_list`, `parse_args`, `again_code`/`again_lin`, `vcm_code_for`, `imx708_load_regs`,
`sharpness`) are host-testable, everything else calls the SOPHGO MPI and needs the board.

### #488 / #523 — `deploy/lichee`

No mutation run (shell). From
[`docs/test-coverage-deploy.md`](../test-coverage-deploy.md), in this order: an S05
`tailvision-boot` test, an `install-lichee.sh` test, the S95 success path, S96 defaults + AIC
kill + usage, and the build-image-lichee error exits. S05 needs `/etc/tailvision/boot` and `/boot`
overridable by environment before it can be tested without root — a change to the script, so it
belongs to this plan. Every external tool in the tests is a stub, so **no host test checks the
flags passed to the real `debugfs`, `sfdisk`, `scp`, `mount`, `nbd-client`,
`start-stop-daemon`**; only the device runs of #506/#509/#510 cover that.

## Grouped with no open owner

These files have no open plan, so nothing above picks up their gaps. Sorted by how many real gaps
they carry:

| File | Real gaps | Equivalent | Not host-testable | Coverage note ([test-coverage.md](../test-coverage.md)) | Report |
|---|---:|---:|---:|---|---|
| `src/main.rs` | 44 | 1 | 5 | 31.91 % lines, 15.91 % branches — the weakest file in the crate | [main.md](main.md) |
| `src/tailscale.rs` | 25 | 1 | 0 | 53.69 % lines, 15.79 % branches | [board-tailscale.md](board-tailscale.md) |
| `src/web.rs` | 14 unowned (+2 to #537, +1 to #528) | 0 | 0 | 68.83 % lines, 40.00 % branches | [web.md](web.md) |
| `src/lens.rs` | 49 | 9 | 0 | 97.28 % lines but **70.00 % branches** — error branches unasserted | [lens.md](lens.md) |
| `src/screen.rs` + `src/screen/multi.rs` | 26 (of a partial run) | 8 | 0 | 93.45 % / 99.28 % lines | [screen.md](screen.md) |
| `src/pipeline.rs` | 7 | 3 | 0 | 80.43 % lines | [pipeline.md](pipeline.md) |
| `src/capture.rs` + `src/v4l2.rs` | 2 | 6 | 30 | 76.80 % / 56.33 % lines | [capture-v4l2.md](capture-v4l2.md) |
| `src/mjpeg.rs` | 2 | 1 | 0 | 99.66 % lines | [mjpeg.md](mjpeg.md) |
| `src/config.rs` | 0 | 0 | 0 | 98.28 % lines but **58.33 % branches** — error branches unasserted | [config.md](config.md) |
| `src/board.rs` | 0 | 0 | 0 | 100 % — mutation-clean | [board-tailscale.md](board-tailscale.md) |

Per-file notes for whoever picks these up:

- **`src/tailscale.rs`** — all 25 gaps are closable by ~10 tests in its own `mod tests` (this is a
  bin crate, so integration tests cannot import it) with **one shared helper**: an executable
  `tailscale` stub script on a temp `PATH`, the pattern `tests/lichee_s95.rs` and
  `tests/pi_update_via_bridge.rs` already use. `PATH` is process-global, so guard it with a
  `static Mutex`. No survivor needs a board or a live `tailscaled`. #536, #520 and #528 all call
  into it, so whoever lands the tailscale work — or the `web.rs` owner, since `classify` and
  `tailscale_logout` depend on it — should take this.
- **`src/web.rs`** — the peer-dependent gaps (link-local hotspot peer, `classify` for hotspot and
  tailnet peers, `fallback` for a hotspot peer) **cannot** be reached from
  `tests/http_surface.rs`: that binary only sees loopback, which `classify` always calls `Other`.
  They have to be unit tests inside `src/web.rs` using the existing `test_app()` helper. The
  `web.rs` test router does not register the `/api/*` routes, so any mutant in
  `wifi`, `go_online`, `tailscale_key`, `forget` or `key_generate` will survive until it does.
  `main.md` separately asks that `test_app` be shared.
- **`src/lens.rs`** — almost all 49 gaps are in `measure_once`'s success path; the report's Notes
  section says which sketches reach 45 of them, and most are new tests plus one tightened existing
  test.
- **`src/screen.rs`** — the 26 gaps are direct unit tests of the pure helpers (`dist`,
  `is_convex`, `Quad::ordered`, `median`, `invert`); no fixture images are needed. Sketches G3–G12
  need the `synthetic_scene` helper from `screen.rs`'s test module, so those tests either move the
  helper to a shared `#[cfg(test)]` location or live in `screen.rs`. Finishing the run needs
  `--shard k/4` for k = 1..3 plus the rest of shard 0, on a quiet machine (1.5–3 h per shard).
- **`src/pipeline.rs`** — all 7 gaps are cheap unit tests in the file's own `mod tests`; none needs
  a camera or a device. Gap 5 (`frame_lens`) needs a way to build `capture::Shot`, which may be a
  small refactor. `take_screen`/`take_debug` have no host coverage at all (they call
  `capture::take_shot`); real coverage would need a test seam.
- **`src/capture.rs`** — the report's seam note S1 proposes extracting `pick_format`, `want_size`
  and `skip_until_keepable`, which would convert 11 of the 30 not-host-testable mutants into
  testable ones. Suggestion only; nothing was changed.
- **`src/main.rs`** — `main.rs` has no `#[cfg(test)]` module of its own. Sketches S4, S6, S7, S8,
  S9, S11, S12, S13, S14, S15 and S18 need neither a device nor a refactor and together kill **29
  of the 44** real gaps. S16/S17 need the password and country checks extracted; S10(b) needs a way
  to put a known geometry into `CornerCache` (touches `pipeline.rs`); S5 needs a fake still program
  that `libcamera::calibrate` accepts. The gadget tool success paths need a `Gadget` test double,
  which goes to #520.

## Highest-value tests to write next

Ranked by gaps killed per unit of work. Everything except the last item is a test-only change.

1. **`src/tailscale.rs` — ~10 tests, kills all 25 gaps.** One shared `PATH`-stub helper, no
   refactor, no device. The largest single block of closable gaps in any unowned file, and it sits
   behind the auth path that #536, #528 and #520 all use.
2. **`src/main.rs` — S4, S6–S9, S11–S15, S18: 11 sketches, kills 29 of 44 gaps**, no device and no
   refactor.
3. **`src/netmgr/wpa.rs` — G1, G2, G4–G9, G11, G12: 26 mutants, hermetic, no refactor** (#536).
4. **`src/supervisor.rs` — G1, G2, G3, G5, G7: 16 mutants, ~40 lines of tests** (#536).
5. **`src/lens.rs` — the sketches in the report's Notes, reaching 45 of the 49 gaps.** Also the
   place where the coverage doc's branch gap (97 % lines, 70 % branches) is concentrated.
6. **`src/gadget.rs` — G8 and G9: two table-driven tests kill 55 of 131 survivors**; then G7 for
   the untested report-encoding path (#520).
7. **`src/web.rs` — one `classify`/link-local test module using `test_app()`, kills 8 of the 16**,
   and registering the `/api/*` routes in the test router unblocks the rest.
8. **`src/netmgr.rs` — extract the pure parsers, then 17 of the 29 gaps** (#528). Also un-blocks a
   re-run without `--exclude-re`.
9. **`src/screen.rs` — direct unit tests of `dist`, `is_convex`, `Quad::ordered`, `median`,
   `invert`**, no images needed. Cheap, but only 26 known gaps because the run was partial.
10. **`src/libcamera.rs` — G4, G6, G7**, the fixture tests that protect recorder-shared code (#495).
11. **The small ones, all one- or two-line asserts:** `src/capture.rs` (2 gaps: the `choose_size`
    area ordering, the `encode_yuyv` stride check), `src/mjpeg.rs` (2, both in `ensure_dht`),
    `src/pipeline.rs` (7, all in the file's own `mod tests`), `src/led.rs` (1, the restored
    brightness).
12. **Structural, so the next measurement is affordable** — each needs a decision outside the
    tests themselves: a `[profile.test] opt-level` in `Cargo.toml` (~10× faster test runs);
    stabilising `tests/lichee_init.rs`, whose timing assertions flake under ≥3 concurrent full
    suites and produced false catches; and one shared stub-CLI helper for the `tailscale`, `nmcli`
    and `wpa_cli` PATH-shim patterns, which three modules independently reinvented.

Not worth a test: the 46 equivalent mutants, the 129 unviable ones (they do not compile), and the
162 device-only mutants, which stay board checks under #506/#509/#510 unless an owner adds the
seams named above.

## Reproducing a run

Each report carries its own command; the recurring pitfalls, gathered here so the next run does
not repeat them:

- Do **not** share `CARGO_TARGET_DIR` between `cargo mutants` and a plain `cargo test`: the plain
  run reuses artifacts built in cargo-mutants' temporary copy, bakes the wrong
  `CARGO_MANIFEST_DIR` into the tests and fails ~60 of them with ENOENT. Let cargo-mutants use its
  own per-job build directories, and do not use `--copy-target=false`.
- Pass explicit `--build-timeout` and `--timeout` when running several jobs: the auto timeouts come
  from a warm baseline, and the full-suite baseline needs at least ~300 s (or `-- --skip screen::`).
- A mutant that hangs is detected, not missed — but only if the timeout is short enough to be worth
  waiting for.
- `pkill -f cargo-mutants` can kill the calling shell.
- Never run the netmgr mutants on a host with `nmcli` installed without the
  `set_hostname`/`write_local_dns` exclusions; they would drive the real network and `/etc`.