# Glitch finder thresholds on real camera footage (glitch-tuning-2)

Plan #597, track A. This answers the "Open points" of `docs/glitch-tuning.md`:
the thresholds were only tuned on synthetic scenes. Detail notes (inputs of
this summary, not edited here): `docs/glitch-tuning-2/rt1170.md` and
`docs/glitch-tuning-2/existing.md`.

**Status: draft.** The RT1170 and the already-existing footage are done. The
M5Stack DTR-blackout footage from tailvision-02 is pending (see its section).
No constant was changed.

## The two constants

Both are in `src/glitch.rs`:

| Constant | Value | Line | Meaning |
|---|---|---|---|
| `GLITCH_THRESHOLD` | 8.0 | `src/glitch.rs:127` | an event scoring at or above it is a glitch |
| `MIN_EVENT_SCORE` | 2.0 | `src/glitch.rs:129` | an event below it is not reported at all; between 2.0 and 8.0 it is "weak" |

Scores are percent of screen contrast. A **detection** is a real glitch whose
score reaches the threshold. A **false positive** (FP) is an event that reaches
the threshold while the screen showed no glitch.

## Source 1: RT1170 LCD, real noise, no glitches

Camera: `rt1170-01-tailvision` (LicheeRV Nano W + Camera Module 3 Wide) looking
at the lit RT1170 LCD, region `[960,450,1400,1060]`, observation only. 211 stills
kept (about 4 s apart, not video), 209 of them in eight clips A1-A7, B1. The
RT1170 showed a static Slint printer screen the whole time, so there are **0
true glitches** and every event is a false positive. Details and caveats
(stills, not video; one scene; panel ~6 % of the frame):
`docs/glitch-tuning-2/rt1170.md`.

| Clips | Frames | d1 noise median / p95 / max | True glitches | Events >= `MIN_EVENT_SCORE` 2.0 (FP) | Events >= `GLITCH_THRESHOLD` 8.0 (FP) |
|---|---|---|---|---|---|
| A1-A7 | 183 | 0.68-0.73 / 0.77-1.12 / 0.77-1.23 (A1: 4.44 after a 22 s gap) | 0 | 0 | 0 |
| B1 | 26 | 0.62 / 3.53 / 3.81 | 0 | 1 (frame 15, 10.29) | 1 (same event) |
| **Total** | **209** | | **0** | **1** | **1** |

- The one false positive (10.29, `d_prev 3.81, d_next 3.53, d_skip 0.85`) is a
  frame where the camera was out of focus (autofocus hunt or vibration after
  the camera was moved). Neighbouring frames are sharp, so by score it looks
  like a one-frame corruption. 1 of 208 frame pairs.
- Plain noise is well below both constants: p95 <= 1.12 against 2.0, nothing
  sharp near 8.0.
- Detection count is 0 of 0 (no glitch was present), so these rows say
  nothing about sensitivity, only about false alarms.

## Source 2: real recordings already in the repository

The repository holds **no real recorded video**; only real stills and the
numbers copied into `docs/recording-check.md`. So nothing could be rescored.
The table quotes the scores that note records (not recomputed). Counts
against both constants (from `docs/glitch-tuning-2/existing.md`):

| Recording | Truth | Event scores | >= 2.0 | >= 8.0 | Verdict |
|---|---|---|---|---|---|
| rec3, 120 fps, gain 512 | no glitch | 3.4, 3.2, 3.1, 2.9, 2.7 | 5 FP | 0 | noise/animation |
| rec5, 30 fps, gain 512 | no glitch | **9.9**, 7.1, 5.5, 5.3, 5.1 | 5 FP | **1 FP** | noise at gain 512 |
| rec1, 3.2 s real panel blanking, gain 512 | 1 real glitch | host: 3.4-4.6 (encoder I-frames); on-board: none | 5 FP, 0 detected | 0 detected (**miss**) | blanking below the 26-30 % noise |
| try 1, unlit TFT (AM62P) | no glitch | **9.8** | 1+ FP | **1 FP** | not screen content |
| try 8, room light off | real scene change (`dip`) | **10.8** | 1 | 1 (true change, not a one-frame glitch) | real |
| five AM62P recordings, 85 s | no glitch | 2.6-5.1 (first 0.45 s) | 4 FP | 0 | exposure start-up |
| verify02, injected frames 300 and 600 | 2 injected glitches | 4.7-8.3 times over threshold | 2 detected | 2 detected | true positives |
| single-event reports (4.9, 6.4/7.9, 3.5) | dips/exposure changes | as listed | 3 FP | 0 | weak |

Tally: 2 false positives at 8.0 (rec5 9.9, try 1 9.8), both at gain 512 in a
dark room, a condition `calibrate_camera` plus `full_exposure:false` avoids;
2 true detections at 8.0 (the injected frames); 1 real small-step event
missed (rec1). Weak (2.0-8.0) events are all false positives in this set.

### Synthetic reference (`tests/fixtures/glitch-clip/*.mp4`, not real footage)

The clip `smooth` has no glitch and scores 8.2 at frame 132 (the sweeping bar
wrapping): 1 FP at 8.0, 5 at 2.0. `dip`, `black` and `tear` detect their one
glitch each (29.0/13.6, 39.1, 10.9) plus that same 8.2. `band` scores 2.1 only
(0 at 8.0). This is a property of the animated synthetic scene; it is not
real-footage evidence.

## Which tests pin which fixture

Run with ffmpeg on `PATH` (without it they print SKIP and pass).

| Fixture | Test | What it asserts |
|---|---|---|
| `tests/fixtures/glitch-real/rt1170/quiet.mp4` (clip A3, 26 frames, 152x264) | `rt1170_quiet_has_no_glitch` in `tests/glitch_real_fixture.rs` | decodes like `glitch_scan`, no event (so none >= `GLITCH_THRESHOLD`), baseline max < `MIN_EVENT_SCORE`; measured `d1 median 0.62 p95 0.72 max 0.72, 0 events` |
| `tests/fixtures/glitch-clip/{smooth,dip,black,tear,band}.mp4` (synthetic) | `clips_match_expected_json` and `decoded_pixels_match_glitch_list` in `tests/glitch_clip_fixture.rs` | container/stream facts against `expected.json`; decoded pixels match the glitch list |
| `docs/recording-check.md` real recordings, the other RT1170 clips, the 10.29 defocused frame | none | MP4s are not in the repository; the defocused frame is not cut into a fixture |

Only `quiet.mp4` is real footage under test, and it pins the quiet case (0
events), not the 10.29 false positive.

### Test run

ffmpeg 7.0.2-static (johnvansickle.com amd64, md5
`7fa72b652e19bf84c9461e332ea1cdf3`, matches the published `.md5`) was installed
into `$CONNECTED_DEPS_DIR/ffmpeg-static/current` as `docs/glitch-tuning-2/rt1170.md`
describes, and put on `PATH`.

```text
PATH=$CONNECTED_DEPS_DIR/ffmpeg-static/current:$PATH \
  cargo test --test glitch_real_fixture --test glitch_clip_fixture -- --nocapture
glitch_clip_fixture: clips_match_expected_json ok, decoded_pixels_match_glitch_list ok
                     test result: ok. 5 passed; 0 failed
glitch_real_fixture: rt1170/quiet.mp4: 26 frames, d1 median 0.62 p95 0.72 max 0.72,
                     0 events, threshold 8 / min event 2
                     rt1170_quiet_has_no_glitch ok
                     test result: ok. 28 passed; 0 failed
```

(The 5 and 28 include the unit tests of the library and binary crates that
the two integration targets also compile; the fixture tests are the named
ones.) No test was skipped.

## tailvision-02 (M5Stack DTR blackouts)

**Pending.** The plan asked for real glitches: clips of the M5Stack LCD from
`resource:tailvision-02` while the M5Stack is blacked out with the DTR reset
pulse of `docs/glitch-inducer.md`. `resource:tailvision-02` is **not registered
on the farm** (only `tailvision-02-console` and `tailvision-02-console-power`
are), and no other device can stand in. So there is no footage, no scores, no
detection count and no fixture for it here. Nothing has been estimated.

To fill in when it exists (item `a-analysis`): the table of event scores against
8.0 and 2.0, detections (blackouts found / blackouts induced) and false
positives, the fixture and its test name, after re-checking the region with
`capture_debug` (`docs/recording-check.md` says the tailvision-02 view and
regions are stale).

## Conclusion

**No constant is changed on this evidence.**

- `MIN_EVENT_SCORE` 2.0: real RT1170 noise is far below it (p95 <= 1.12, max
  <= 1.23 apart from a post-gap step of 4.44), so it hides ordinary noise.
  Raising it has no support, and lowering it would only add the weak events
  that the other recordings already show as false positives.
- `GLITCH_THRESHOLD` 8.0: on real, in-focus, static footage nothing reached it
  (0 FP in 208 pairs apart from the defocused frame). The false positives
  that do exist are a defocused camera frame (10.29, above 8.0 by a margin, so
  no plausible constant removes it without losing real glitches such as 10.9
  or 13.6) and gain-512 dark-room noise (9.9, 9.8), also above any sensible
  threshold. The synthetic `smooth` 8.2 comes from a synthetic animation, not
  real footage. The rule for this plan is to change a constant only when real
  footage proves it wrong; this footage does not.
- What the evidence cannot say: sensitivity on real glitches (the only real
  detections are the two injected frames; the real 3.2 s blanking was missed),
  video-rate effects (RT1170 data are stills 4 s apart), and the M5Stack
  blackout case. These need the tailvision-02 footage.
