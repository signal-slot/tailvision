# Mutation testing of the host-testable modules (plan #521, Track B)

Status: **frame only. Results pending.** Every survivors table below is empty
until item `mutation-doc` fills it from the per-module cargo-mutants runs.
Host-only: no board was used and nothing here claims behaviour on a device.

## 1. Method

- Tool: **cargo-mutants 27.1.0** (`cargo install cargo-mutants --locked`,
  installed with `--root $CONNECTED_DEPS_DIR/cargo`; add its `bin/` to `PATH`).
  Toolchain at measurement: cargo 1.100.1.
- Why host-only: the modules chosen are pure logic (geometry, parsing, config,
  state machines) that the unit tests already exercise on x86_64 with no
  device. A mutant that survives there means a missing test, not a missing
  board. Code that needs V4L2, libcamera, LEDs or a real network is excluded.
- Command per module (one `--file` each, so runs stay separable and the
  per-module counts below stay comparable):

  ```
  cargo mutants --file src/lens.rs --timeout-multiplier 3 -j 2
  cargo mutants --file src/netmgr/wpa.rs --timeout-multiplier 3 -j 2
  ```

  Use `--list --file <f>` to enumerate without running (that is how the counts
  in section 4 were taken); `--list` prints one `file:line:col: description`
  per mutant. For netmgr parsing, restrict with `--re 'parse|…'` if the I/O
  parts are not testable, and say so in the section.
- Baseline `cargo test` on this machine (x86_64, warm target
  dir): **about 2 m 25 s wall** (first build from cold: 4 m 18 s). Most of it is
  compile and link of the test profile; the test run itself is a few seconds
  (largest suite 2.1 s). cargo-mutants rebuilds incrementally per mutant, so
  expect roughly 30 to 150 s per mutant unless a module is cheap to relink:
  budget `count x ~1 min / jobs` and prefer small modules first.
- Reading `mutants.out/`:
  - `caught.txt`: a test failed; the mutant is covered. Good.
  - `missed.txt`: all tests passed with the mutant applied. **These are the
    survivors this document ranks.**
  - `timeout.txt`: tests hung or exceeded the limit (baseline x multiplier).
    Counted as detected by cargo-mutants, but check for a mutation that turns
    a loop endless; it is not a survivor unless the timeout was spurious.
  - `unviable.txt`: the mutant did not compile; ignore.
  - `outcomes.json` / `log/`: per-mutant detail and the test output.
  - Score = caught / (caught + missed). Timeouts and unviable are excluded.
- Equivalent mutants (same behaviour for every input) are listed as Low and
  not turned into test sketches.

## 2. Owner map

Open plans are editing these files; this plan changes none of them. Plan
numbers come from the plan #521 task statement (the repository has no document
that names them).

| File | Owning plan | Note |
|---|---|---|
| src/v4l2.rs | #495 / #472 / #503 (screen work) | not mutated here (device I/O, unsafe) |
| src/screen.rs, src/screen/** (multi.rs, rig_tests.rs, timing_tests.rs) | #495 / #472 / #503 | screen.rs counts as `screen*` |
| src/glitch.rs, src/mp4.rs | #495 / #472 / #503 | **do not exist at b1dd22d**; plans may add them |
| src/web.rs | #491 | not mutated here |
| src/led.rs | #513 | not mutated here |
| src/board.rs, src/tailscale.rs | #501 | |
| src/pipeline.rs | #493 | |
| lichee/cvi-still | #485 | not Rust-host-testable here |
| src/lens.rs | no open plan: new plan needed | |
| src/mjpeg.rs | no open plan: new plan needed | |
| src/config.rs | no open plan: new plan needed | |
| src/touch.rs | no open plan: new plan needed | |
| src/netmgr.rs | no open plan: new plan needed | |
| src/netmgr/wpa.rs | no open plan: new plan needed | |

## 3. Ranking rubric

- **High**: a wrong value reaches the user or the device. Touch coordinates,
  screen geometry or lens maths that moves pixels, config values that are
  stored or loaded, network or credential parsing (SSID, PSK, wpa_supplicant
  and tailscale output).
- **Medium**: degraded behaviour or an error path: wrong fallback, swallowed
  error, retry or timeout off by one, state machine that recovers wrongly.
- **Low**: logging, `Display`/`Debug` text, and equivalent mutants.

Within a rank, order by blast radius (credential or coordinate first), then by
how cheap the test is. Each row needs a sketch of a test that would fail.

## 4. Mutants per module (`cargo mutants --list --file <f>`, at b1dd22d)

| Module | File | Mutants | Owner |
|---|---|---:|---|
| lens | src/lens.rs | 366 | no open plan: new plan needed |
| mjpeg | src/mjpeg.rs | 41 | no open plan: new plan needed |
| pipeline | src/pipeline.rs | 56 | #493 |
| screen | src/screen.rs | 1263 | #495 / #472 / #503 |
| screen/multi | src/screen/multi.rs | 551 | #495 / #472 / #503 |
| config | src/config.rs | 7 | no open plan: new plan needed |
| touch | src/touch.rs | 57 | no open plan: new plan needed |
| tailscale | src/tailscale.rs | 41 | #501 |
| board | src/board.rs | 13 | #501 |
| netmgr | src/netmgr.rs (parsing) | 108 | no open plan: new plan needed |
| netmgr/wpa | src/netmgr/wpa.rs (parsing) | 239 | no open plan: new plan needed |
| **total** | | **2742** | |

Counts are for the whole file; netmgr counts include non-parsing code, which
the netmgr item may exclude with `--re`/`--exclude-re` (it must state that).
Screen test files (rig_tests.rs, timing_tests.rs) are tests, not mutated.

## 5. Results per module

Table columns are fixed so the final writer only appends rows.

### lens (`src/lens.rs`)

Owner: no open plan: new plan needed. Mutants: 366. Run: *results pending*.

| Rank | file:line | Mutation | Why it matters | Owner | Sketch of a test that would fail |
|---|---|---|---|---|---|
| | | | | | *results pending* |

### mjpeg (`src/mjpeg.rs`)

Owner: no open plan: new plan needed. Mutants: 41. Run: *results pending*.

| Rank | file:line | Mutation | Why it matters | Owner | Sketch of a test that would fail |
|---|---|---|---|---|---|
| | | | | | *results pending* |

### pipeline (`src/pipeline.rs`)

Owner: #493. Mutants: 56. Run: *results pending*.

| Rank | file:line | Mutation | Why it matters | Owner | Sketch of a test that would fail |
|---|---|---|---|---|---|
| | | | | | *results pending* |

### screen (`src/screen.rs`)

Owner: #495 / #472 / #503. Mutants: 1263. Run: *results pending*.

| Rank | file:line | Mutation | Why it matters | Owner | Sketch of a test that would fail |
|---|---|---|---|---|---|
| | | | | | *results pending* |

### screen/multi (`src/screen/multi.rs`)

Owner: #495 / #472 / #503. Mutants: 551. Run: *results pending*.

| Rank | file:line | Mutation | Why it matters | Owner | Sketch of a test that would fail |
|---|---|---|---|---|---|
| | | | | | *results pending* |

### config (`src/config.rs`)

Owner: no open plan: new plan needed. Mutants: 7. Run: *results pending*.

| Rank | file:line | Mutation | Why it matters | Owner | Sketch of a test that would fail |
|---|---|---|---|---|---|
| | | | | | *results pending* |

### touch (`src/touch.rs`)

Owner: no open plan: new plan needed. Mutants: 57. Run: *results pending*.

| Rank | file:line | Mutation | Why it matters | Owner | Sketch of a test that would fail |
|---|---|---|---|---|---|
| | | | | | *results pending* |

### tailscale (`src/tailscale.rs`)

Owner: #501. Mutants: 41. Run: *results pending*.

| Rank | file:line | Mutation | Why it matters | Owner | Sketch of a test that would fail |
|---|---|---|---|---|---|
| | | | | | *results pending* |

### board (`src/board.rs`)

Owner: #501. Mutants: 13. Run: *results pending*.

| Rank | file:line | Mutation | Why it matters | Owner | Sketch of a test that would fail |
|---|---|---|---|---|---|
| | | | | | *results pending* |

### netmgr (`src/netmgr.rs (parsing)`)

Owner: no open plan: new plan needed. Mutants: 108. Run: *results pending*.

| Rank | file:line | Mutation | Why it matters | Owner | Sketch of a test that would fail |
|---|---|---|---|---|---|
| | | | | | *results pending* |

### netmgr/wpa (`src/netmgr/wpa.rs (parsing)`)

Owner: no open plan: new plan needed. Mutants: 239. Run: *results pending*.

| Rank | file:line | Mutation | Why it matters | Owner | Sketch of a test that would fail |
|---|---|---|---|---|---|
| | | | | | *results pending* |

## 6. Handoffs by owning plan

Layout (one subsection per owner, ordered as in the owner map; list High first):

```
### #NNN  <plan topic>  (files: ...)
Score: caught/(caught+missed) per file.
1. [High] file:line  mutation  -> test to add (name, input, expected value)
2. [Medium] ...
```

Owners: #495/#472/#503 (screen.rs, screen/multi.rs), #493 (pipeline.rs),
#501 (board.rs, tailscale.rs), and **new plan needed** (lens.rs, mjpeg.rs,
config.rs, touch.rs, netmgr.rs, netmgr/wpa.rs). *Results pending.*
