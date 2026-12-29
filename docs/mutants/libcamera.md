# Mutation testing: src/libcamera.rs

Owner of the gaps: **open plan #495 (video recording)** — it is the only open plan currently
changing this file — see *Owner* below.

## Owner

`src/libcamera.rs` (the still-capture path: `rpicam-still`/`cvi-still` runner, cached
`describe()`, metadata-file handling) dates from the first commit (`9317ab2`) and no open plan
owns it *as a file*. But open plan #495's video-recording work already reaches into it:

- branch `connected/01a275db-…` (unmerged, based on this snapshot) carries
  `92a1e4c "rpicam_vid: rpicam-vid launcher for recording on the Pi, with stand-in tests"`,
  which makes `die_with_parent`, `hold_camera` and `tests::TURN` `pub(crate)` so the recorder
  reuses them — libcamera.rs becomes #495's shared camera-runner.
- branch `connected/01a2775a-…` (unmerged) carries
  `69fadc2 "libcamera: parse_metadata drops non-finite or out-of-range values; jpeg_size edge
  tests"`, hardening the two host-testable parse functions (a follow-up in the same recording
  work stream; its plan id is not derivable from the git metadata).

So: gaps in `parse_metadata`/`jpeg_size`/the camera runner are #495's; the rest of the still
path remains without a plan-level owner. This run was done on `main` at `b1dd22d` (neither
branch merged); where the open branches already close a gap it is noted below.

## Run

- Tool: cargo-mutants 27.1.0 (`cargo install --locked cargo-mutants --root "$CONNECTED_DEPS_DIR/cargo-tools"`),
  rustc 1.100.1, x86_64 host only, debug profile. Nothing was run on a Pi or LicheeRV unit.
- Command (from the repository root):

  ```
  cargo mutants --file src/libcamera.rs -j4 --timeout 300 --build-timeout 1200 \
      -o "$TMPDIR/mut-libcamera" -- --bin tailvision libcamera::
  ```

- Test scope: the 22 unit tests of `libcamera::tests` only (`--bin tailvision libcamera::`,
  5.7 s). The full unit suite takes 128 s per mutant (`screen::tests::measures_the_lens_from_the_screen_edges`
  alone runs > 60 s), which would have made this ~6 h. Nothing else can lose coverage here: no
  file under `tests/` exercises libcamera at runtime (`tests/pi_cli.rs` only checks that
  `--csi-still` appears in `--help`; `tests/lichee_init.rs` drives `deploy/` scripts, not this
  module), and the only cross-module users in unit tests are two `web::tests` cases that call
  `hold_camera()`/`set_still()` for their own purposes and assert nothing about libcamera
  (see the caveats under *Survivors*).
- Wall time: 1 h 43 m (baseline build 207 s, baseline test 29 s; `-j4`, 8 cores).
- Totals: 133 mutants generated, 133 tested. **69 caught, 1 timeout (caught by hang),
  49 missed, 14 unviable.**
- Re-check on the same tree (`b1dd22d`, `src/libcamera.rs` unchanged): the 49 survivors plus
  the 8 sibling mutants on their lines were re-run with one `--re '^<exact name>$'` per
  mutant and the same options (8 min); all 49 survived again, the 7 siblings were caught and
  `probe -> Some(Default::default())` was unviable — the survivor list below is reproduced
  exactly. `cargo mutants --list --file src/libcamera.rs` still yields 133 mutants.

## Survivors (49 missed, all classified)

Real gaps 33 (#1–#33) · equivalent 5 (#34–#38) · device-only 11 (#39–#49).
Every one of the 33 real gaps is killable on the host by the seven test sketches below (G1–G7).

### Global program/hang-limit accessors — real gaps (kill: G1, G2, G3)

| # | Location | Mutant | Class | Reason |
|---|----------|--------|-------|--------|
| 1 | libcamera.rs:48:5 | `still` -> `""` | real gap | No test calls `still()`. With the default unset, it returns `""`; `capture()` would then spawn `""`. |
| 2 | libcamera.rs:48:5 | `still` -> `"xyzzy"` | real gap | Same: the `"rpicam-still"` default is never asserted. |
| 3 | libcamera.rs:55:5 | `set_still` -> `()` | real gap | Nobody asserts that `set_still` reaches `STILL` or runs `sweep_meta` (`sweep_meta` itself is tested directly). Global `OnceLock` makes this awkward to test — sketch notes the constraint. |
| 4 | libcamera.rs:112:5 | `on_path` -> `true` | real gap | No test calls `on_path`; `set_still("auto")`, `netmgr` (nmcli) and `gadget` (systemctl) all trust it. |
| 5 | libcamera.rs:112:5 | `on_path` -> `false` | real gap | Same — with `false`, `auto` would silently pick `rpicam-still` even on a LicheeRV. |
| 6 | libcamera.rs:116:29 | `&&` -> `\|\|` in `on_path` | real gap | `is_file() \|\| mode&0o111 != 0` counts a *directory* on PATH as an executable. |
| 7 | libcamera.rs:116:55 | `&` -> `\|` in `on_path` | real gap | `mode\|0o111 != 0` is always true: any existing file counts as executable. |
| 8 | libcamera.rs:116:55 | `&` -> `^` in `on_path` | real gap | `mode^0o111 != 0`: `st_mode` carries the file-type bits (`0o100000` for a regular file), so the XOR is never 0 and, like #7, any existing file counts as executable. |
| 9 | libcamera.rs:116:63 | `!=` -> `==` in `on_path` | real gap | Executables become invisible, non-executables visible — inverted PATH scan. |
| 10 | libcamera.rs:123:5 | `set_hang_limit` -> `()` | real gap | `--csi-hang-limit-s` is never read back; `hang_limit`/`hang_deadline` are private and testable directly. |
| 11 | libcamera.rs:128:5 | `hang_limit` -> `None` | real gap | `None` means "never kill a hung capture"; nothing asserts the default `Some(60 s)`. (`capture()` is the only runtime caller, but the function is `fn`-private and callable from `mod tests`.) |
| 12 | libcamera.rs:136:5 | `hang_deadline` -> `None` | real gap | Same: `settle + limit` never asserted; `probe()`/`describe()` would then never kill a hung `--list-cameras`. |

### CameraLock / locked-capture argument building — real gaps (kill: G4, G6)

| # | Location | Mutant | Class | Reason |
|---|----------|--------|-------|--------|
| 13 | libcamera.rs:286:9 | `CameraLock::is_empty` -> `true` | real gap | Only the empty side is tested (`CameraLock::default().is_empty()`); a lock with values must *not* be empty. With `true`, every locked capture silently drops its lock args. |
| 14 | libcamera.rs:539:55 | delete `!` (settle override) | real gap | `settle` becomes 300 ms for *empty* locks and `req.settle` for non-empty ones (inverted). No `capture_with` test passes any `lock` at all. |
| 15 | libcamera.rs:550:20 | match guard `!l.is_empty()` -> `true` | real gap | An empty lock then takes the locked branch (skips `--autofocus-on-capture`). |
| 16 | libcamera.rs:550:20 | match guard `!l.is_empty()` -> `false` | real gap | A real lock then takes the autofocus branch: no `--shutter`/`--awbgains` ever sent. |
| 17 | libcamera.rs:550:20 | delete `!` in guard | real gap | Inverted guard: locks drop their args, autofocus runs instead. |
| 18 | libcamera.rs:480:29 | `width > 0` -> `>=` in `ScalerCrop::parse` | real gap | `"(0, 0)/0x480"` (zero-width crop) is accepted; lens correction would compute from a degenerate crop. Zero sizes never tested. |
| 19 | libcamera.rs:480:33 | `&&` -> `\|\|` in filter | real gap | A crop with one zero dimension passes. |
| 20 | libcamera.rs:480:45 | `height > 0` -> `>=` | real gap | Zero-height crop accepted, symmetric to #18. |

### JPEG acceptance guard in `capture_with` — real gaps (kill: G5)

| # | Location | Mutant | Class | Reason |
|---|----------|--------|-------|--------|
| 21 | libcamera.rs:579:19 | `jpeg.len() < 4` -> `>` | real gap | Every test JPEG is *exactly* 4 bytes, so `<` and `>` agree on the whole corpus; a valid 5-byte JPEG would be rejected as "no JPEG". |
| 22 | libcamera.rs:579:23 | first `\|\|` -> `&&` | real gap | With `&&`, a 2-byte `FF D8` stub passes the guard and is returned as a frame. No test uses a <4-byte stdout. |
| 23 | libcamera.rs:579:42 | second `\|\|` -> `&&` | real gap | A 4-byte non-JPEG whose second byte is `0xD8` (e.g. `00 D8 01 02`) is accepted as a JPEG. |

### `jpeg_size` — real gaps, one fixture family (kill: G7)

The only in-scope input is one real encoder output (SOF0 at offset 20) and `[FF D8 FF]`
(never enters the loop). All ten survivors are unexercised parser arms/boundaries.
Open-branch `69fadc2` adds edge tests (empty, truncated SOF, all-fill) but still kills at
most two of these — and only by hang.

| # | Location | Mutant | Class | Reason |
|---|----------|--------|-------|--------|
| 24 | libcamera.rs:623:13 | `i + 9 < len` -> `i * 9` | real gap | For one-input corpus `i` is 2 or 20 and both bounds agree; a short file (len between `i+10` and `9i`) misses the SOF. |
| 25 | libcamera.rs:623:17 | `<` -> `<=` | real gap | Boundary: a file ending exactly after the width byte returns `Some` (mutant) vs `None` (code). Untested either way. |
| 26 | libcamera.rs:629:13 | delete `0xFF` arm (fill bytes) | real gap | No test input contains `FF FF`; the arm never runs. |
| 27 | libcamera.rs:630:19 | `i += 1` -> `i *= 1` | real gap | Same dead arm; once a fill-byte fixture exists (G7 `d`), the mutant stops advancing and is detected by hang, not assertion (as in `mjpeg.md`). |
| 28 | libcamera.rs:630:19 | `i += 1` -> `i -= 1` | real gap | Same dead arm; G7 `d` kills it by assertion (`i` lands inside the SOI and the walk bails out). |
| 29 | libcamera.rs:633:13 | delete standalone-marker arm (`D8`/`01`/`D0..D7`) | real gap | No test JPEG contains an RSTn or stray SOI before the SOF. |
| 30 | libcamera.rs:634:19 | `i += 2` -> `i -= 2` | real gap | Same dead arm; G7 `c` kills it by assertion. |
| 31 | libcamera.rs:634:19 | `i += 2` -> `i *= 2` | real gap | Same dead arm; G7 `c` kills it by assertion. |
| 32 | libcamera.rs:639:52 | `jpeg[i + 7]` -> `jpeg[i - 7]` | real gap | Survived *by luck*: in the encoder output the byte 7 before SOF0 is `0x00`, and the width is 12 (< 256), so `(0 << 8) \| 12 == 12`. (The symmetric `i + 5 -> i - 5` on line 638 *was* caught because that byte is `0x01`.) Any synthetic SOF with non-zero context bytes kills it — at `i = 2` it even panics on the `usize` subtraction. |
| 33 | libcamera.rs:643:54 | `jpeg[i + 2]` -> `i * 2` in len read | real gap | The length-skip arm runs once in the corpus, at `i == 2`, where `2 * 2 == 2 + 2`. A second segment before the SOF diverges. |

### Equivalent mutants (5)

| # | Location | Mutant | Reason |
|---|----------|--------|--------|
| 34 | libcamera.rs:93:16 | `removed > 0` -> `<` in `sweep_meta` | Only gates the `tracing::info!` call; no test observes logs, behaviour (return value) unchanged. |
| 35 | libcamera.rs:93:16 | `>` -> `==` | Same: may log when `removed == 0`, or not log when `> 0`. |
| 36 | libcamera.rs:93:16 | `>` -> `>=` | Same. |
| 37 | libcamera.rs:178:31 | `asked.elapsed() < grace` -> `<=` in `stop_child` | Moves the SIGTERM→SIGKILL boundary by at most one 50 ms poll tick; the timing tests allow ±2 s. Equivalent at the observable resolution. |
| 38 | libcamera.rs:426:25 | `at.elapsed() < ttl` -> `<=` in `describe_cached` | `elapsed() == ttl` exactly is unmeasurable with real clocks; tests use ttl 0 and 60 s, both strict either way. |

(#34–#36 would only become "gaps" if the project wanted to test that stale-metadata cleanup
is *logged*; no host test in the suite asserts on tracing output.)

### Device-only mutants (11)

| # | Location | Mutant | Reason |
|---|----------|--------|--------|
| 39 | libcamera.rs:247:28 | `limit.is_none() && !warned && …` -> `\|\|` | This branch (the "looks hung; left running" warning for `--csi-hang-limit-s 0`) fires only with no limit *and* 60 s elapsed (const `HANG_LIMIT`); every test passes `Some(limit)`, and waiting 60 s per mutant is not a unit test. Needs a real hung program — device path. |
| 40 | libcamera.rs:247:31 | delete `!` | Same branch. |
| 41 | libcamera.rs:247:39 | second `&&` -> `\|\|` | Same branch. |
| 42 | libcamera.rs:247:50 | `elapsed >= HANG_LIMIT` -> `<` | Same branch. |
| 43 | libcamera.rs:362:5 | `probe` -> `None` | `probe` runs `<still> --list-cameras` for real; on a host without the program (or a Pi without a camera) it returns `None` anyway — no host test can distinguish. The cache-seed it also performs is covered via `describe_cached` tests. |
| 44 | libcamera.rs:370:8 | delete `!` in `probe` | Reached only when the real program *succeeded*, i.e. a camera is attached. Device-only. |
| 45 | libcamera.rs:370:30 | `\|\|` -> `&&` in `probe` | Same: the "No cameras available" / failure-status discrimination needs a real `--list-cameras`. |
| 46 | libcamera.rs:398:5 | `describe` -> `String::new()` | Thin wrapper wiring the global `CAMERA`/`DESCRIBED`/`still()` to the well-tested `describe_cached` seam; killing it on the host requires the process-wide `set_still` + a real program. (The busy/stale/refresh logic lives in the seam and *is* tested.) |
| 47 | libcamera.rs:398:5 | `describe` -> `"xyzzy".into()` | Same. |
| 48 | libcamera.rs:504:9 | delete `lock:` from the `CsiRequest` update in `calibrate` | `calibrate` → `capture()` → global `still()`/temp dir, no seam; only `capture_with` is parameterised. Real logic (must force `lock: None`) but unreachable on the host today — see testability note in *Handoff*. |
| 49 | libcamera.rs:505:9 | delete `settle:` from the `CsiRequest` update in `calibrate` | Same: the `.max(1500 ms)` convergence floor would then not be enforced. Device-only for the same reason. |

## Failing-test sketches (real gaps)

Sketches only; none was written or run (this plan changes no code). All go in
`mod tests` of `src/libcamera.rs` unless noted. G1 and G3 mutate process-wide statics, so
each must be the only such test in the process (name it uniquely / `#[serial]`-style, or
assert first-wins order); G2 mutates `PATH` (ed. 2024 `env::set_var` is `unsafe`) and likewise
needs exclusivity.

### G1 — `still()` default and `set_still` wiring (kills #1–#3)

```rust
#[test]
fn set_still_selects_the_program() {
    assert_eq!(still(), "rpicam-still"); // kills #1, #2 before anything is set
    set_still("/bin/true");
    assert_eq!(still(), "/bin/true");    // kills #3 (set_still -> () never sets the lock)
    // and the sweep_meta call set_still must not be able to skip:
    // (a file `tailvision-meta-999999-0.json` in the temp dir disappears)
}
```

Caveat: `STILL` is a process-wide `OnceLock` — this test only works while it is the first
`set_still` caller in the test binary (`web::tests::disconnect_mid_capture…` is the other one,
out of scope today but in the same process under an unscoped `cargo test`). The robust form
is an e2e in `tests/` that boots the binary with `--csi-still /bin/true` and checks the log's
`program =` field, or a small refactor taking a `&OnceLock` parameter (a code change — owner's call).

### G2 — `on_path` finds executables, and only them (kills #4–#9)

```rust
#[test]
fn on_path_requires_an_executable_file() {
    let dir = std::env::temp_dir().join(format!("tv-onpath-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("tv-exec"), "#!/bin/sh\n").unwrap();
    std::fs::set_permissions(dir.join("tv-exec"), std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(dir.join("tv-data"), "x").unwrap();          // stays mode 644
    std::fs::create_dir(dir.join("tv-dir")).unwrap();
    let old = std::env::var_os("PATH");
    unsafe { std::env::set_var("PATH", &dir) };                 // exclusive: no other test reads PATH
    assert!(on_path("tv-exec"));                                // kills #5, #9
    assert!(!on_path("tv-data"));                               // kills #4, #7, #8
    assert!(!on_path("tv-dir"));                                // kills #6
    assert!(!on_path("tv-missing"));
    unsafe { match old { Some(p) => std::env::set_var("PATH", p), None => std::env::remove_var("PATH") } };
    std::fs::remove_dir_all(&dir).unwrap();
}
```

### G3 — the hang limit flows through the globals (kills #10–#12)

```rust
#[test]
fn hang_limit_flows_into_the_deadline() {          // exclusive: mutates HANG_LIMIT_S
    assert_eq!(hang_limit(), Some(HANG_LIMIT));    // kills #11
    assert_eq!(hang_deadline(ms(300)), Some(HANG_LIMIT + ms(300))); // kills #12
    set_hang_limit(0);
    assert_eq!(hang_limit(), None);                // kills #10 (set_hang_limit -> () keeps 60)
    set_hang_limit(7);
    assert_eq!(hang_deadline(Duration::ZERO), Some(Duration::from_secs(7)));
    set_hang_limit(HANG_LIMIT.as_secs());          // restore for the rest of the process
}
```

### G4 — locked capture passes its args and its settle (kills #13–#17)

`req()` never carries a `lock`, so `capture_with`'s whole locked branch is untested.
`Fake::new` with `echo "$@" > args` as the body (`meta_fake` would not do: its own
argument loop consumes `$@` before the body runs; the metadata file is optional, so the
plain fake suffices):

```rust
#[test]
fn locked_capture_adds_lock_args_and_the_short_settle() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let f = Fake::new("lockargs", r#"echo "$@" > args; printf '\377\330\377\331'"#);
    let locked = CsiRequest {
        lock: Some(CameraLock { shutter_us: Some(2000), ..Default::default() }),
        autofocus: true, settle: ms(800), ..req(),
    };
    capture_with(f.script.to_str().unwrap(), &f.dir, &locked, Some(Duration::from_secs(5)), ms(200)).unwrap();
    let args = f.read("args");
    assert!(args.contains("--shutter 2000"), "lock args missing: {args}");      // kills #13, #16, #17
    assert!(args.contains("--timeout 300"), "locked run must settle 300 ms: {args}"); // kills #14
    assert!(!args.contains("--autofocus-on-capture"), "lock ignores autofocus: {args}");

    // and an *empty* lock must behave as no lock at all:
    let g = Fake::new("emptylock", r#"echo "$@" > args; printf '\377\330\377\331'"#);
    let empty = CsiRequest { lock: Some(CameraLock::default()), autofocus: true, ..req() };
    capture_with(g.script.to_str().unwrap(), &g.dir, &empty, Some(Duration::from_secs(5)), ms(200)).unwrap();
    let args = g.read("args");
    assert!(args.contains("--autofocus-on-capture"), "empty lock is no lock: {args}"); // kills #15
    assert!(args.contains("--timeout 1"), "empty lock keeps req.settle: {args}");
}
```

### G5 — JPEG acceptance boundaries (kills #21–#23)

Three more `meta_fake` cases beside `capture_without_jpeg_leaves_no_metadata_file`:

```rust
// fake bodies below; each asserted against capture_with(..., Some(5s), ms(200))
"printf '\\377\\330\\377\\331\\0'"  -> Ok: a 5-byte JPEG is still a JPEG (kills #21)
"printf '\\377\\330'"               -> Err "no JPEG": 2 bytes are never a frame (kills #22)
"printf '\\0\\330\\1\\2'"           -> Err "no JPEG": 4 bytes with byte 2 == D8 but no SOI (kills #23)
```

### G6 — zero-size crops are rejected (kills #18–#20)

Append to `parses_metadata_and_builds_args`:

```rust
assert_eq!(ScalerCrop::parse("(0, 0)/0x480"), None);   // kills #18, #19
assert_eq!(ScalerCrop::parse("(0, 0)/640x0"), None);   // kills #20, #19
```

### G7 — synthetic fixtures for `jpeg_size` (kills #24–#33)

`reads_sof_size` proves the happy path against a real encoder; the parser arms below appear
in no test input. These fixtures cover all ten; the length fields are the real thing (the
walk advances `2 + len` bytes from the marker), and every claim below was checked against a
faithful simulation of the function's walk.

```rust
#[test]
fn jpeg_size_walks_synthetic_markers() {
    let sof = |w: u16, h: u16| {
        vec![0xFF, 0xC0, 0x00, 0x11, 0x08,
             (h >> 8) as u8, h as u8, (w >> 8) as u8, w as u8, 0x03]
    };
    // SOF directly after SOI: every skipped arm runs at i == 2, where i * 2 == i + 2
    // (hides the length mutants) and i * 9 >= len misses the SOF — the `i * 9`
    // mutant (#24) returns None here, and the `jpeg[i - 7]` mutant (#32) panics
    // on the usize underflow at i == 2.
    let a: Vec<u8> = [&[0xFF, 0xD8][..], &sof(64, 48), &[0xFF, 0xD9]].concat();
    assert_eq!(jpeg_size(&a), Some((64, 48)));
    // two skipped segments before the SOF: the second skip runs at i == 8, where
    // `jpeg[i * 2]` (#33) reads the SOF marker's 0xFF and jumps the cursor past
    // the end (None), and the byte at i - 7 is 0xE0 — not the 0x00 that let #32
    // survive the real encoder's output, so its width reads 0xE040 there.
    let b: Vec<u8> = [
        &[0xFF, 0xD8][..],
        &[0xFF, 0xDB, 0x00, 0x04, 0xA1, 0xA2],             // DQT, length field 4
        &[0xFF, 0xE0, 0x00, 0x06, 0x11, 0x22, 0x33, 0x44], // APP0, length field 6
        &sof(64, 48),
        &[0xFF, 0xD9],
    ]
    .concat();
    assert_eq!(jpeg_size(&b), Some((64, 48)));
    // the file ending exactly with the SOF's last width byte: then i + 9 == len,
    // the loop exits before the SOF arm, and the contract is None — the `<=`
    // mutant (#25) instead returns Some((64, 48)).
    assert_eq!(jpeg_size(&b[..25]), None);
    // a standalone marker (RST0) before the SOF: deleting the arm or corrupting
    // the cursor (#29, #30, #31) misaligns the walk -> None.
    let c: Vec<u8> = [
        &[0xFF, 0xD8][..],
        &[0xFF, 0xDB, 0x00, 0x04, 0xA1, 0xA2],
        &[0xFF, 0xD0],
        &sof(64, 48),
        &[0xFF, 0xD9],
    ]
    .concat();
    assert_eq!(jpeg_size(&c), Some((64, 48)));
    // an extra fill 0xFF before the SOF: with the fill arm deleted (#26) or
    // `i -= 1` (#28) the walk misaligns -> None; `i *= 1` (#27) never advances
    // the cursor, so this fixture detects it by hang (a cargo-mutants timeout,
    // as in mjpeg.md).
    let d: Vec<u8> = [&[0xFF, 0xD8, 0xFF][..], &sof(64, 48), &[0xFF, 0xD9]].concat();
    assert_eq!(jpeg_size(&d), Some((64, 48)));
}
```

## Notes for the planner

- **1 timeout (caught):** `174:5 stop_child -> ()` — the child is never stopped, the hung-run
  test blocks joining the stderr drain and hits cargo-mutants' 300 s timeout. Detected by
  hang, not by an assertion; same remark as in `mjpeg.md` applies (a deadline around
  `run_camera_grace` would make it an assertion failure; optional, not a gap).
- **14 unviable (0..133, did not compile):** whole-body replacements needing `Default`
  for `Command`/`Output`/`Frame`/`CameraLock`/`ScalerCrop` (`run_camera`, `run_locked`,
  `take_jpeg`, `capture`, `capture_with`, `calibrate`, `probe -> Some(Default)`,
  `parse_metadata`, `ScalerCrop::parse`, `die_with_parent`), `Duration * Duration`
  (`hang_deadline`, `capture_with`'s `settle + l`), and `describe_cached`'s let-chain
  `&&` -> `||` (illegal in a let-chain). Tool limits only — no coverage information in these.
- `set_still`'s `OnceLock`, `HANG_LIMIT_S`, and `capture()`/`calibrate()`'s implicit globals
  are the recurring reason this module resists host tests (#3, G1/G3 caveats, #47–#49):
  the file's own `describe_cached`/`capture_with` seams are the established fix pattern.
- Scope caveat, honestly stated: `web::tests::camera_line_does_not_wait_for_a_capture` and
  `disconnect_mid_capture_leaves_nothing_holding_the_camera` touch `hold_camera`/`set_still`
  but assert nothing about libcamera return values, so no survivor above would die under a
  wider filter without new assertions either.

## Handoff

- **To #495 (owner of this file's changes):** you are the only open plan touching
  `src/libcamera.rs` (branch …275db / `92a1e4c`; plus branch …2775a / `69fadc2`).
  Your `69fadc2` adds `parse_metadata` and `jpeg_size` edge tests; measured here, it leaves
  8 of the 10 `jpeg_size` gaps open (#24–#33 minus the two hang-only ones) and every
  `capture_with`/`ScalerCrop`/`on_path`/globals gap open. G4 and G6 are cheap and protect
  code your recorder shares; G7 closes `jpeg_size` for both the still and the TVR1-adjacent
  parsing work.
- **To the still-path owner (currently nobody):** G1–G5 are the still path's gaps —
  mostly one-line asserts plus two small fixture tests; the `OnceLock`/global statics make
  G1/G3 process-exclusive (note that in a test name or comment so `cargo test --test-threads`
  stays parallel for the rest).
- **To `mutants-readme`:** libcamera.rs — 133 mutants: 69 caught + 1 timeout, 49 missed
  (33 real gaps → sketches G1–G7; 5 equivalent; 11 device-only), 14 unviable. Owner: #495
  for the shared camera-runner/parse gaps, unowned for the still path. Command used:
  `cargo mutants --file src/libcamera.rs -j4 --timeout 300 --build-timeout 1200 -o "$TMPDIR/mut-libcamera" -- --bin tailvision libcamera::`.

## Re-measured at 80c7f79 (plan #600)

Item `mut-libcamera` of plan #600. Host only (x86_64, rustc 1.100.1, cargo-mutants 27.1.0,
debug profile). **Nothing ran on a Pi, a LicheeRV or any other board.** No production code
changed: every new test passed on the unmodified functions, so no test exposed a fault.

### Command

Run from the repository root (the "before" run from a clean worktree of `80c7f79`, the
"after" run from the tree with the new tests):

```
CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 \
cargo mutants --file src/libcamera.rs -j2 --timeout 120 --build-timeout 1200 \
    --output "$TMPDIR/mut-<before|after>" -- --bin tailvision libcamera::
```

- Each job gets its own copy of the tree and its own `target/` (cargo-mutants' default;
  `CARGO_TARGET_DIR` is not set). Only the `tailvision` bin's `libcamera::` unit tests run,
  so `tests/lichee_init.rs` is never part of the run.
- `-j2`, no debuginfo, no incremental cache: the plan asked for `-j4`, but on this
  8-core/7.7 GB task machine `-j4` was IO-bound (83–97 % iowait, 300–1000 s per build, 20
  mutants in 45 min). With `-j2` and the defaults, two 2.3 GB target dirs still did not fit
  in the page cache. The two environment variables change only build artefacts (no debug
  info, no incremental cache), not the code under test or the test outcomes. Runtime: 66 min
  before and 52 min after.
- One first "before" attempt failed its unmutated baseline on an existing timing flake
  (`describe_never_waits_for_a_capture`: 654 ms against its 500 ms bound, while the
  machine was loaded). The retry passed. Not changed here; see *Handoff*.

### Totals

| | mutants | caught | timeout (caught by hang) | missed | unviable |
|---|---|---|---|---|---|
| b1dd22d (above) | 133 | 69 | 1 | 49 | 14 |
| **80c7f79, before** | 161 | 69 | 2 | **68** | 22 |
| **80c7f79, after** | 161 | **101** | 2 | **36** | 22 |

There are 28 more mutants at the tip than at b1dd22d. They are in code added since then:
`stream_limit`, `term_grace`, `stream_camera` and `STREAM_STDERR_KEEP`, which came with the
recording work (`record/cvi.rs` uses them), plus 8 more unviable ones. The 68 missed at the
tip are made up as follows:

- 48 of the 49 b1dd22d survivors;
- #27 (`jpeg_size` `i += 1` → `i *= 1`), which the all-fill case in
  `jpeg_size_edge_cases_terminate` already catches by timeout (the second timeout; the
  first is `stop_child -> ()`, as at b1dd22d);
- 20 new survivors in the new code.

Line numbers below are at 80c7f79 and still valid after this change, because the new tests
only add lines inside `mod tests`.

### The 33 real gaps: all caught

32 of the 33 gaps were still missed at the tip, and the new tests catch all 32 by assertion.
#27 was already caught by timeout at the tip and still is: no fixture can catch it by
assertion, because `i *= 1` never advances. Each test below fails against the mutants in its
row: the "before" run, without these tests, lists every one of them as missed, and the
"after" run lists every one as caught, with the failing test named in its log.

| # (b1dd22d) | Mutant at 80c7f79 | Caught by (new test in `libcamera::tests`) |
|---|---|---|
| 1, 2 | 48:5 `still` -> `""` / `"xyzzy"` | `still_program_and_hang_limit_globals` (+ child `globals_in_a_child_process`) |
| 3 | 55:5 `set_still` -> `()` | same |
| 4, 5 | 112:5 `on_path` -> `true` / `false` | `on_path_takes_executable_files_only` |
| 6 | 116:29 `&&` -> `\|\|` | same (a directory) |
| 7, 8 | 116:55 `&` -> `\|` / `^` | same (a 0644 file) |
| 9 | 116:63 `!=` -> `==` | same |
| 10 | 123:5 `set_hang_limit` -> `()` | `still_program_and_hang_limit_globals` |
| 11 | 128:5 `hang_limit` -> `None` | same |
| 12 | 136:5 `hang_deadline` -> `None` | same |
| 13 | 295:9 `CameraLock::is_empty` -> `true` | `locked_capture_sends_the_lock_and_the_short_settle` |
| 14 | 689:55 delete `!` (settle override) | `locked_capture_…` and `an_empty_lock_captures_as_if_there_were_none` |
| 15 | 700:20 guard -> `true` | `an_empty_lock_captures_as_if_there_were_none` |
| 16 | 700:20 guard -> `false` | `locked_capture_sends_the_lock_and_the_short_settle` |
| 17 | 700:20 delete `!` in guard | both lock tests |
| 18, 20 | 630:29 / 630:45 `>` -> `>=` | `zero_sized_crops_are_rejected` |
| 19 | 630:33 `&&` -> `\|\|` | same |
| 21 | 729:19 `<` -> `>` | `jpeg_guard_takes_any_soi_of_four_bytes_or_more_and_nothing_else` (5-byte JPEG) |
| 22 | 729:23 `\|\|` -> `&&` | same (2-byte `FF D8`) |
| 23 | 729:42 `\|\|` -> `&&` | same (`00 D8 01 02`) |
| 24 | 778:13 `+` -> `*` | `jpeg_size_walks_synthetic_markers` (SOF at i == 2) |
| 25 | 778:17 `<` -> `<=` | same (file ends at the width byte) |
| 26 | 784:13 delete `0xFF` arm | same (fill bytes) |
| 27 | 785:19 `+=` -> `*=` | caught by timeout (hang) at the tip, before and after: the cursor never moves |
| 28 | 785:19 `+=` -> `-=` | `jpeg_size_walks_synthetic_markers` |
| 29 | 788:13 delete standalone-marker arm | same (RST0) |
| 30, 31 | 789:19 `+=` -> `-=` / `*=` | same |
| 32 | 794:52 `i + 7` -> `i - 7` | same (and a width > 255) |
| 33 | 798:54 `i + 2` -> `i * 2` | same (second skipped segment at i == 8) |

How the tests stay correct under parallel test threads:

- **`STILL` (`OnceLock`) and `HANG_LIMIT_S`** are only touched in a child process.
  `still_program_and_hang_limit_globals` re-runs the test binary
  (`std::env::current_exe()`) with `libcamera::tests::globals_in_a_child_process --exact`,
  the env var `TAILVISION_LIBCAMERA_GLOBALS_CHILD=1`, and `TMPDIR` set to a private temp
  dir. The child test is a no-op without the env var. In the child it asserts the defaults
  (`"rpicam-still"`, `Some(60 s)`, settle + 60 s). It then calls `set_still("/bin/true")`
  and checks that this sets the program, sweeps another pid's metadata file from the
  private temp dir and keeps its own pid's file. Last it checks `set_hang_limit(7)` and
  `set_hang_limit(0)`. The parent process never calls `set_still` or `set_hang_limit`, so
  `web::tests::disconnect_mid_capture_leaves_nothing_holding_the_camera` (the only other
  `set_still` caller) still gets the one-shot `set_still` in a full `cargo test`. The
  mutated binary is the one re-executed, so the child runs the mutant.
- **`on_path` without touching `PATH`:** `dir.join(program)` returns `program` itself
  when it is absolute. Absolute paths to a 0755 script, a 0644 file, a 0755 directory and a
  missing name therefore test the file and mode check for any non-empty `PATH`. The test
  also checks that `sh` is found and a made-up name is not. Other tests' child processes
  read `PATH`, so changing it in-process would have been unsafe.
- The capture tests take `TURN`, as the existing ones do. `zero_sized_crops_are_rejected`,
  `jpeg_size_walks_synthetic_markers` and `on_path_…` touch no shared state.

### Verdict for every survivor after the change (36)

**Equivalent: 9.**

| Mutant at 80c7f79 | b1dd22d # | Reason |
|---|---|---|
| 93:16 `>` -> `<` / `==` / `>=` in `sweep_meta` | 34–36 | Only gates a `tracing::info!`; the return value is unchanged. |
| 187:31 `<` -> `<=` in `stop_child` | 37 | Moves the SIGTERM→SIGKILL boundary by at most one 50 ms poll. |
| 576:25 `<` -> `<=` in `describe_cached` | 38 | `elapsed() == ttl` exactly cannot be measured with a real clock. |
| 483:27 `>` -> `>=` in `stream_camera` | new | Differs only when the kept stderr is exactly 64 KiB after a read. Pipe read sizes are not deterministic, so no test can pin that boundary. |
| 528:31 `<` -> `<=` in `stream_camera` | new | `elapsed == grace` exactly cannot be measured, as for #37. |

**Log only (b1dd22d: device-only), no observable behaviour: 4.** These are 256:28, 256:31,
256:39 and 256:50 in `run_locked` (#39–#42). They change only when the "looks hung; left
running" `tracing::warn!` fires. The return value, the child and the timing stay the same,
and the branch needs a 60 s run. Classed the same way as #34–#36.

**Real gaps, host-testable, outside this item's contract (the 33): 23.** No test was
added for these. The item's contract is the 33 gaps of b1dd22d; these go to the planner.

| Mutant at 80c7f79 | b1dd22d # | Why it is a gap / how to catch it |
|---|---|---|
| 371:5 `probe` -> `None`; 379:8 delete `!`; 379:30 `\|\|` -> `&&` | 43–45 | b1dd22d called these device-only. With the child-process pattern above they are host-testable: in a child, `set_still(<fake printing "0 : imx708 [4608x2592]">)`, then `probe()` → `Some`, autofocus `true`; a fake exiting 1 or printing "No cameras available" → `None`. |
| 407:5 `describe` -> `String::new()` / `"xyzzy"` | 46, 47 | Same: in the child, `describe()` returns the fake's `--list-cameras` text. |
| 654:9 delete `lock:`; 655:9 delete `settle:` in `calibrate` | 48, 49 | Same: in the child, with `TMPDIR` private, `calibrate()` with a lock and a 1 ms settle must send `--timeout 1500` and no `--shutter` (an args-recording fake that also writes the metadata file). |
| 429:5 `stream_limit` -> `None` / `Some(0)`; 429:30, 429:47 `+` -> `-` | new | `stream_limit(30 s)` must be `Some(55 s)` (run + 10 s start-up + 15 s margin) and `None` after `set_hang_limit(0)`. Belongs in the child test. `record::tests` pass their own limit (`Opts::limit`), so no test reaches it. |
| 434:5 `term_grace` -> `Duration::ZERO` | new | `assert_eq!(term_grace(), Duration::from_secs(3))`. `record::tests` pass their own grace. |
| 424:38 `32 * 1024` -> `32 + 1024` | new | A `stream_camera` run whose program writes 60 000 bytes of stderr must return all of them (the mutant keeps about 1 KiB). |
| 483:27 `>` -> `==`; 483:31 `*` -> `+`; 484:41 `-` -> `+` / `/` | new | Stderr-tail trimming. 200 000 bytes of stderr ending in a marker must come back as 32–64 KiB ending in the marker. 60 000 bytes must come back whole. |
| 528:31 `<` -> `>` / `==` | new | After the stream ends, the program must get up to `grace` to exit by itself. A fake that closes stdout and exits 0 after 0.2 s must report a successful status, not SIGTERM. |

`record::tests`/`rpicam_vid::tests` already catch 6 of the 20 new survivors (checked with
`--re 'stream_limit|term_grace|stream_camera|:424:38:|probe|describe -> |calibrate' --
--bin tailvision -- record:: rpicam_vid::`, 28 min). Caught by assertion: 424:38 `*` → `/`,
483:27 `>` → `<`, 483:31 `*` → `/` and 528:39 `&&` → `||`. Caught by timeout: 479:18 `==` →
`!=` and 498:20 delete `!`. They are outside the `libcamera::` scope but caught, so they are
not counted above. The same check confirms that the 23 survive those modules too. (When run
together with `libcamera::` in one process, `record::tests::record_hang_is_stopped_with_sigterm_and_keeps_the_video`
missed its 2.5 s bound in the unmutated baseline, at 8.3 s. The two modules queue on the
same camera mutex. That is why the check ran the two filters separately.)

**Device-only: none left.** The 11 device-only mutants of b1dd22d are now either log-only
(4) or host-testable gaps (7). The reason they looked device-only, the process-wide
`STILL`, is what the child-process test above works around.

## Re-measured at 2a2d5fa (plan #600, every survivor named)

Item `mut-libcamera-probe` of plan #600. Host only (x86_64, rustc 1.100.1, cargo-mutants
27.1.0, debug profile without debuginfo). **Nothing ran on a Pi, a LicheeRV or any other
board.** No production code and no test changed in this item. Commit 31a72c8 (plan #604)
already added the tests for the open gaps, but did not write them up here. This section
measures them and gives a verdict for every survivor.

### Command

Run from the repository root, at the tip (2a2d5fa), and a second time from a clean worktree
of 67ab865 (the "80c7f79, after" tree above, the last one before 31a72c8):

```
CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 \
cargo mutants --file src/libcamera.rs -j2 -C --bin=tailvision \
    --timeout 120 --build-timeout 1200 --output "$TMPDIR/mut-<tip|67ab865>" -- libcamera::
```

- `CARGO_TARGET_DIR` is not set, so each `-j` job builds in its own copy of the tree with
  its own `target/` (cargo-mutants' default). Only the `tailvision` bin is built and tested,
  and only its `libcamera::` tests run, so `tests/lichee_init.rs` is never part of the run.
- Runtime: 28 min at the tip, 24 min for 67ab865 (about 12 s build and 6 s test per mutant).
- Production code in `src/libcamera.rs` is the same at 67ab865 and 2a2d5fa
  (`git diff 67ab865 2a2d5fa -- src/libcamera.rs` touches only `mod tests`). Line numbers
  therefore match between the two runs.

### Totals

| | mutants | caught | timeout (caught by hang) | missed | unviable |
|---|---|---|---|---|---|
| 67ab865 (= "80c7f79, after"), re-run | 161 | 101 | 2 | 36 | 22 |
| **2a2d5fa (tip)** | 161 | **125** | **3** | **11** | 22 |

The 67ab865 re-run gives exactly the numbers of the section above. The 25 mutants it misses
and the tip does not miss are the ones 31a72c8's tests catch. No mutant is missed at the tip
that was caught at 67ab865.

### The 6 survivors the 80c7f79 section did not name

The 80c7f79 section counted 36 survivors but named only 30 of them (see the note in
`docs/mutation-3.md` § 3.2). The 67ab865 re-run names the other 6. They are the 6 mutants
that section said `record::tests`/`rpicam_vid::tests` catch. It left them out of its tables
as "not counted above", although they were missed in the `libcamera::` scope and are part
of its 36:

| Mutant (at 67ab865 = tip lines) | Function | At the tip |
|---|---|---|
| 424:38 `32 * 1024` `*` -> `/` | `STREAM_STDERR_KEEP` | caught: `stream_keeps_stderr_below_the_cap_whole`, `stream_keeps_the_end_of_a_long_stderr` |
| 479:18 `==` -> `!=` | `stream_camera` (stderr reader) | caught by timeout (the reader stops after the first read and stderr blocks the program). The two stream stderr tests also fail. |
| 483:27 `>` -> `<` | `stream_camera` (stderr trim) | caught: both stream stderr tests |
| 483:31 `*` -> `/` | `stream_camera` (stderr trim) | caught: both stream stderr tests |
| 498:20 delete `!` | `stream_camera` (watchdog) | caught: `stream_keeps_stderr_below_the_cap_whole`, `stream_lets_the_program_exit_by_itself_after_the_stream_ends` |
| 528:39 `&&` -> `\|\|` | `stream_camera` (post-stream wait) | caught: `stream_lets_the_program_exit_by_itself_after_the_stream_ends` |

The 80c7f79 section also says "9 equivalent" and "23 real gaps", but its rows hold 7
equivalent mutants and 19 gap mutants. Its 36 is made up of 7 equivalent, 4 log-only,
19 gaps it listed and the 6 above (7 + 4 + 19 + 6 = 36).

### Caught at the tip, missed at 67ab865: 25

Each test fails against the mutants in its row. The tip run's per-mutant logs show the
test `FAILED`. The 67ab865 run, which lacks these tests, lists every one of these mutants
as missed: that is the failing-first evidence. All tests are in `libcamera::tests`.

| Mutant | Function | Caught by |
|---|---|---|
| 371:5 -> `None` | `probe` | `probe_describe_calibrate_through_the_still_program` (child: `probe_in_a_child_process`) |
| 379:8 delete `!` | `probe` | same (a successful `--list-cameras` gives `None`) |
| 379:30 `\|\|` -> `&&` | `probe` | same (the failing and the "No cameras available" modes give `Some`) |
| 407:5 -> `String::new()` / `"xyzzy"` | `describe` | same (`describe()` must return the fake's `--list-cameras` text) |
| 654:9 delete `lock:` | `calibrate` | same (`--shutter` sent) |
| 655:9 delete `settle:` | `calibrate` | same (`--timeout 1` in place of `1500`) |
| 429:5 -> `None` / `Some(Default::default())` | `stream_limit` | same (`stream_limit(30 s) == Some(55 s)`) |
| 429:30, 429:47 `+` -> `-` | `stream_limit` | same |
| 434:5 -> `Default::default()` | `term_grace` | `camera_programs_get_three_seconds_after_sigterm` |
| 424:38 `*` -> `+` / `/` | `STREAM_STDERR_KEEP` | `stream_keeps_stderr_below_the_cap_whole`, `stream_keeps_the_end_of_a_long_stderr` |
| 479:18 `==` -> `!=` | `stream_camera` | timeout (see above) |
| 483:27 `>` -> `<` / `==` | `stream_camera` | `stream_keeps_the_end_of_a_long_stderr` (`<` also `…_below_the_cap_whole`) |
| 483:31 `*` -> `+` / `/` | `stream_camera` | `stream_keeps_stderr_below_the_cap_whole` (`/` also `…_end_of_a_long_stderr`) |
| 484:41 `-` -> `+` / `/` | `stream_camera` | `stream_keeps_the_end_of_a_long_stderr` |
| 498:20 delete `!` | `stream_camera` | `stream_keeps_stderr_below_the_cap_whole`, `stream_lets_the_program_exit_by_itself_after_the_stream_ends` |
| 528:31 `<` -> `>` / `==` | `stream_camera` | `stream_lets_the_program_exit_by_itself_after_the_stream_ends` |
| 528:39 `&&` -> `\|\|` | `stream_camera` | same |

**probe, describe, calibrate: no missed mutant left.** `describe_cached` keeps the one
equivalent mutant below. The `stream_*`/`term_grace` gaps listed for `mut-libcamera-stream`
are already caught at the tip as well: of those functions, only the two boundary
mutants below survive.

### Verdict for every survivor at the tip (11)

| Mutant | Function | Verdict | Reason |
|---|---|---|---|
| 93:16 `>` -> `==` | `sweep_meta` | equivalent | Only gates a `tracing::info!`; the return value `removed` is unchanged. |
| 93:16 `>` -> `<` | `sweep_meta` | equivalent | same |
| 93:16 `>` -> `>=` | `sweep_meta` | equivalent | same |
| 187:31 `<` -> `<=` | `stop_child` | equivalent | Moves the SIGTERM-to-SIGKILL boundary by at most one 50 ms poll. `elapsed() == grace` exactly cannot be measured with a real clock. |
| 256:28 `&&` -> `\|\|` | `run_locked` | equivalent (log only) | Changes only when the "looks hung; left running" `tracing::warn!` fires (and so the `warned` flag that only that warning reads). Return value, child and timing are the same. |
| 256:31 delete `!` | `run_locked` | equivalent (log only) | same |
| 256:39 `&&` -> `\|\|` | `run_locked` | equivalent (log only) | same |
| 256:50 `>=` -> `<` | `run_locked` | equivalent (log only) | same |
| 483:27 `>` -> `>=` | `stream_camera` | equivalent (superseded: caught, see *Final run after mut-libcamera-stream*) | Differs only when the kept stderr is exactly 64 KiB after a read. It then trims to 32 KiB one read earlier, and either result stays in the 32–64 KiB the caller is promised. Pipe read sizes are not deterministic, so no test can pin that boundary. |
| 528:31 `<` -> `<=` | `stream_camera` | equivalent | `elapsed() == grace` exactly cannot be measured, as for 187:31. |
| 576:25 `<` -> `<=` | `describe_cached` | equivalent | `elapsed() == ttl` exactly cannot be measured with a real clock. |

**Device-only: none. Open: none.** No `open: stream item` verdict is needed: the
`stream_limit`, `term_grace` and `stream_camera` gaps of the 80c7f79 section are already
caught at the tip (table above). The three timeouts at the tip are `stop_child -> ()`
(183:5), `jpeg_size` `i += 1` -> `i *= 1` (785:19) and `stream_camera` 479:18 `==` -> `!=`.
Each makes a test hang, which counts as caught.

The flaky 500 ms bound in `describe_never_waits_for_a_capture` (*Command* of the 80c7f79
section) was replaced in 31a72c8. Both unmutated baselines passed here.

## Final run after mut-libcamera-stream (plan #600)

Item `mut-libcamera-stream` of plan #600. Host only (x86_64, rustc 1.100.1, cargo-mutants
27.1.0, debug profile without debuginfo). **Nothing ran on a Pi, a LicheeRV or any other
board.** No production code changed in this item. It adds one test.

### What changed

The section above calls 483:27 `>` -> `>=` (`stream_camera`, stderr trim) equivalent,
because pipe read sizes are not deterministic. That holds for a long stderr, but not for
one that is **exactly** 64 KiB in total. Then nothing can be trimmed before the last read,
since the kept bytes never pass 64 KiB. So however the pipe splits the data, the last read
leaves exactly 64 KiB. The real code keeps all of it, because it trims only above
`2 * STREAM_STDERR_KEEP`. The `>=` mutant trims it to 32 KiB. The mutant is a real gap.
It breaks the "≤ 64 KiB is kept whole" behaviour that `stream_keeps_stderr_below_the_cap_whole`
already checks below the boundary.

New test in `libcamera::tests`: `stream_keeps_a_stderr_of_exactly_twice_the_cap_whole`.
It uses the existing `Fake` stub, a per-test `sh` script with its own directory, and the
`TURN` lock, like the other stream tests. It needs no global `OnceLock` state. It writes
65 531 `e` bytes and `MARK\n` to stderr and asserts that `end.stderr.len() == 65536`.

Failing first: with line 483 changed by hand to `>=`, the test fails
(`left: 32768, right: 65536`). The three other stream tests still pass. The cargo-mutants
run below also lists 483:27 `>=` as caught by this test. The test passed 20 times in a row
on the real code.

The other `stream_limit`, `term_grace` and `stream_camera` gaps were already caught at the
tip by the 31a72c8 tests (table "Caught at the tip, missed at 67ab865" above). This run
confirms them all as caught again.

### Command

```
CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 \
cargo mutants --file src/libcamera.rs -j3 -C --bin=tailvision \
    --timeout 120 --build-timeout 1200 --output "$TMPDIR/mut-<run3|final>" -- libcamera::
```

`CARGO_TARGET_DIR` is not set, so each `-j` job builds in its own copy of the tree. Only the
`libcamera::` tests of the `tailvision` bin run, so `tests/lichee_init.rs` is never part of
the run. The run was done twice on the final tree (`mut-run3` and `mut-final`), 23 min each.
Both gave the same totals and the same 10 survivors. A run of the unchanged tip (94da800,
without the new test) gave the 2a2d5fa numbers again: 125 caught, 3 timeouts, 11 missed.

### Totals

| | mutants | caught | timeout (caught by hang) | missed | unviable |
|---|---|---|---|---|---|
| 2a2d5fa (section above) | 161 | 125 | 3 | 11 | 22 |
| **after mut-libcamera-stream** | 161 | **126** | 3 | **10** | 22 |

The timeouts are the same three as above: 183:5 `stop_child -> ()`, 479:18 `==` -> `!=` in
`stream_camera` and 785:19 `+=` -> `*=` in `jpeg_size`.

### Verdict for every survivor (10)

| Mutant | Function | Verdict | Reason |
|---|---|---|---|
| 93:16 `>` -> `==` | `sweep_meta` | equivalent | Only gates a `tracing::info!`. The return value `removed` is unchanged. |
| 93:16 `>` -> `<` | `sweep_meta` | equivalent | same |
| 93:16 `>` -> `>=` | `sweep_meta` | equivalent | same |
| 187:31 `<` -> `<=` | `stop_child` | equivalent | Moves the SIGTERM-to-SIGKILL boundary by at most one 50 ms poll. No real clock can measure `elapsed() == grace` exactly. |
| 256:28 `&&` -> `\|\|` | `run_locked` | equivalent (log only) | Changes only when the "looks hung; left running" `tracing::warn!` fires, and the `warned` flag that only that warning reads. Return value, child and timing are the same. |
| 256:31 delete `!` | `run_locked` | equivalent (log only) | same |
| 256:39 `&&` -> `\|\|` | `run_locked` | equivalent (log only) | same |
| 256:50 `>=` -> `<` | `run_locked` | equivalent (log only) | same |
| 528:31 `<` -> `<=` | `stream_camera` (post-stream wait) | equivalent | Same as 187:31: `elapsed() == grace` exactly cannot be measured. `grace = 0` does not help, because `elapsed()` is almost never exactly zero on a nanosecond clock. |
| 576:25 `<` -> `<=` | `describe_cached` | equivalent | `elapsed() == ttl` exactly cannot be measured with a real clock. |

**Caught: 483:27 `>=` (new). Device-only: none. Open: none.** In `stream_limit`, `term_grace`
and `stream_camera`, only 528:31 survives, and it is equivalent.

## Confirmed at 3a7bf31 (plan #604, item libcamera-trim-limit, 2026-12-29)

Plan #604's `libcamera-final-measure` listed 483:27 `>` -> `>=` (`stream_camera`, stderr
trim) as the one open host-testable gap, with 11 missed. That run was on a tree without
7294875. The test from the section above, `stream_keeps_a_stderr_of_exactly_twice_the_cap_whole`,
is on `main` now and catches it, so this item adds no second test.

Proved again by hand at 3a7bf31, host only: with line 483 changed to `>=` the test fails
(`left: 32768, right: 65536`) and the three other `stream_` tests pass. With the change
reverted all four pass, and `cargo test --bin tailvision -- libcamera::` gives 40 passed.
cargo-mutants was not in this machine, so there is no new mutants run. The totals are the
ones of the section above: 161 mutants, 126 caught, 3 timeouts, 22 unviable, 10 missed.
The 10 missed are all equivalent (table above), none is device-only, and `libcamera.rs`
has no open host-testable gap. No production code changed. Nothing ran on a board.

## Final state (plan #604, item docs-sup-libcam, 2026-12-29)

Plan #604's summary is [docs/mutation-4.md](../mutation-4.md) (mutation-4). It takes the numbers
of the two sections above (final run after mut-libcamera-stream, confirmed at 3a7bf31 by
`libcamera-trim-limit`). Nothing was re-measured here, and the table "Verdict for every survivor
(10)" is not repeated.

| `src/libcamera.rs` | mutants | caught | timeout (caught by hang) | missed | unviable |
|---|---|---|---|---|---|
| final (stable runs; loaded re-measure 123 / 5 / 9 / 24, see "Count reconcile") | 161 | 126 | 3 | 10 | 22 |

All 10 missed are **equivalent** (`sweep_meta` 93:16 x3, `stop_child` 187:31, `run_locked` 256 x4,
`stream_camera` 528:31, `describe_cached` 576:25). Reasons are in the table "Verdict for every
survivor (10)". **Device-only: none. Open host-testable gap: none.** The `stream_camera` stderr trim
survivor (483:27) is caught by `stream_keeps_a_stderr_of_exactly_twice_the_cap_whole`. Production code
did not change in this item. **Nothing ran on a board.**

## Count reconcile (plan #600, item libcamera-count-reconcile, 2026-12-29)

cargo-mutants 27.1.0, `--file src/libcamera.rs -j3 -- --bin tailvision libcamera::`, tree 64838f7 (libcamera.rs unchanged since 7294875), 2 h:
**161 mutants, 123 caught, 5 timeouts, 9 missed, 24 unviable.**

| | mutants | caught | timeout | missed | unviable |
|---|---|---|---|---|---|
| stable runs (above) | 161 | 126 | 3 | 10 | 22 |
| verify run | 161 | 124 | 3 | 10 | 24 |
| **this run (loaded host)** | 161 | **123** | **5** | **9** | **24** |

The split is unstable at the margin:

- **Unviable 24, not 22:** `48:5` `still -> "xyzzy"` and `576:25` `<` to `==`. Both compile. Their logs show only `signal: 9` while building the test target `fuzz_regressions` (build killed under -j3), which cargo-mutants counts as unviable. These two explain 126/22 vs 124/24.
- **Timeouts 5, not 3:** `498:20` and `528:39` in `stream_camera` timed out (42 s) under load; caught in stable runs.
- **Missed 9, not 10:** `256:50` was caught only by an `ETXTBSY` ("Text file busy") flake in `locked_capture_sends_the_lock_and_the_short_settle`. Verdict stays equivalent (log only).

Missed in this run: `sweep_meta` 93:16 x3, `stop_child` 187:31, `run_locked` 256:28/31/39, `stream_camera` 528:31, `describe_cached` 576:25 (`<=`). Verdicts are those of "Verdict for every survivor (10)", unchanged. Stable totals are the 126/3/10/22 of the sections above. Docs only; nothing ran on a board.
