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

| Module | File(s) | Generated | Caught | Missed | Timeout | Unviable | Real gaps | Equivalent | Device-only | Report |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| lens | `src/lens.rs` | 366 | 299 | 58 | 2 | 7 | **49** | 9 | – | [lens.md](lens.md) |
| pipeline | `src/pipeline.rs` | 56 | 33 | 10 | 0 | 13 | **7** | 3 | – | [pipeline.md](pipeline.md) |
| screen *(partial)* | `src/screen.rs`, `src/screen/multi.rs` | 218 run / **1814** | 167 | 31 | 3 | 17 | **26** | 8 | – | [screen.md](screen.md) |
| mjpeg | `src/mjpeg.rs` | 41 | 35 | 3 | 3 | 0 | **2** | 1 | – | [mjpeg.md](mjpeg.md) |
| config | `src/config.rs` | 7 | 7 | 0 | 0 | 0 | **0** | 0 | – | [config.md](config.md) |
| board-tailscale | `src/board.rs`, `src/tailscale.rs` | 54 | 24 | 26 | 0 | 4 | **25** | 1 | – | [board-tailscale.md](board-tailscale.md) |
| capture-v4l2 | `src/capture.rs`, `src/v4l2.rs` | 118 | 71 | 38 | 0 | 9 | **2** | 6 | 30 | [capture-v4l2.md](capture-v4l2.md) |
| web | `src/web.rs` (HTTP/MCP handlers) | 78 | 38 | 16 | 0 | 24 | **16** | 0 | – | [web.md](web.md) |
| gadget | `src/gadget.rs` | 200 | 64 | 131 | 0 | 5 | **108** | 6 (log-only) | 17 | [gadget.md](gadget.md) |
| touch | `src/touch.rs` | 57 | 55 | 0 | 0 | 2 | **0** | 0 | – | [touch.md](touch.md) |
| led | `src/led.rs` | 49 | 40 | 2 | 0 | 7 | **1** | 0 | 1 | [led.md](led.md) |
| netmgr | `src/netmgr.rs` | 89 | 59 | 29 | 0 | 1 | **18** | 0 | 11 | [netmgr.md](netmgr.md) |
| wpa | `src/netmgr/wpa.rs` | 239 | 118 | 106 | 2 | 12 | **39** | 2 | 65 | [wpa.md](wpa.md) |
| supervisor | `src/supervisor.rs` | 65 | 9 | 47 | 0 | 9 | **21** | 4 | 22 | [supervisor.md](supervisor.md) |
| libcamera | `src/libcamera.rs` | 133 | 69 | 49 | 1 | 14 | **33** | 5 | 11 | [libcamera.md](libcamera.md) |
| main | `src/main.rs` | 74 | 18 | 50 | 1 | 5 | **44** | 1 | 5 | [main.md](main.md) |
| **Total** | | **1844** | **1106** | **596** | **12** | **129** | **391** | **46** | **162** | |

Over the 1844 generated mutants: 1106 caught, 596 missed, 12 timeout, 129 unviable, plus 1
wpa mutant that ended FAILED (a signal to the process group) and is counted as detected. The
596 missed plus screen's 3 timeouts are the 599 survivors, split 391 real gaps / 46 equivalent /
162 not host-testable.

Roughly **two thirds of every viable mutant the suite ran was killed**, but the per-module spread
is wide and the number is not comparable across rows: the test oracle differed per module (see
*Comparability caveats* below), and screen only got through 12 % of its mutants.

Three modules are effectively clean and need nothing: **`src/touch.rs`** (55/55),
**`src/config.rs`** (7/7) and **`src/board.rs`** (10/10 viable, inside board-tailscale).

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