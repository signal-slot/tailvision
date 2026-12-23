//! More AM62P flicker shapes through finder + period estimator + classifier:
//! 40 and 30 fps capture of a 60 Hz panel, a full-black frame per event, a
//! band-only event, an event straddling two camera frames, and a sequence
//! with skipped events. Events are defined in time; each camera frame
//! integrates the fraction of its exposure the event covers. Fixed seed.
//! Helpers are copied from am62p_flicker_sim.rs (they are private there).

#[path = "../src/glitch.rs"]
mod glitch;
#[path = "../src/glitch_period.rs"]
mod glitch_period;

use glitch::{Class, Config, Finder, Report};

const W: u32 = 470;
const H: u32 = 410;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn range(&mut self, lo: u64, hi: u64) -> u64 {
        lo + self.next() % (hi - lo + 1)
    }
}

/// Static content: gradient with a few panels (a Slint-demo-like screen).
fn background() -> Vec<f32> {
    let mut v = vec![0f32; (W * H) as usize];
    for y in 0..H {
        for x in 0..W {
            let mut l = 70.0 + 60.0 * (x as f32 / W as f32);
            if (40..200).contains(&y) && (30..220).contains(&x) {
                l = 200.0;
            }
            if (230..380).contains(&y) && (240..440).contains(&x) {
                l = 30.0 + ((x / 20 + y / 20) % 2) as f32 * 40.0;
            }
            v[(y * W + x) as usize] = l;
        }
    }
    v
}

#[derive(Clone, Copy, PartialEq)]
enum Shape {
    /// Whole screen at this gain.
    Whole(f32),
    /// Rows [y0, y1) at this gain.
    Band(f32, u32, u32),
}

struct Ev {
    start: f64,
    dur: f64,
}

struct Scenario {
    fps: f64,
    seconds: f64,
    events: Vec<Ev>,
    /// Number of camera frames in the clip. The frames themselves are made
    /// on demand by `for_each_frame`, so a clip never sits in memory whole.
    n: u32,
    shape: Shape,
    bg: Vec<f32>,
    noise: Vec<f32>,
    /// Generator state after the noise table, so every pass draws the same
    /// per-frame noise offsets.
    rng_state: u64,
}

impl Scenario {
    fn coverage(&self, i: u32, e: &Ev) -> f64 {
        let (a, b) = (i as f64 / self.fps, (i as f64 + 1.0) / self.fps);
        ((b.min(e.start + e.dur) - a.max(e.start)).max(0.0)) / (b - a)
    }
    /// (frames covered at least 90 %, frames covered at all) for event `k`.
    fn span(&self, k: usize) -> (u32, u32, u32) {
        let mut first = u32::MAX;
        let (mut full, mut any) = (0, 0);
        for i in 0..self.n {
            let c = self.coverage(i, &self.events[k]);
            if c > 0.02 {
                first = first.min(i);
                any += 1;
                if c >= 0.9 {
                    full += 1;
                }
            }
        }
        (first, full, any)
    }
}

/// Events every 2 s (jitter +-`jitter_ms`; 0 = snapped to a frame boundary) starting at 1 s; `skip` indexes
/// are left out. `dur` is the event length in seconds, `offset` shifts the
/// start in seconds (to land between camera frames).
#[allow(clippy::too_many_arguments)]
fn synth(
    fps: f64,
    seconds: f64,
    shape: Shape,
    dur: f64,
    offset: f64,
    skip: &[usize],
    jitter_ms: u64,
    seed: u64,
) -> Scenario {
    let mut rng = Rng(seed);
    let n = (fps * seconds) as u32;
    let mut events = Vec::new();
    let mut k = 0;
    let mut t = 1.0;
    while t < seconds - 1.0 {
        if !skip.contains(&k) {
            let j = rng.range(0, 2 * jitter_ms) as f64 / 1000.0 - jitter_ms as f64 / 1000.0;
            let mut start = t + j;
            if jitter_ms == 0 {
                // Aligned: starts exactly on a camera frame boundary.
                start = (start * fps).round() / fps;
            }
            events.push(Ev {
                start: start + offset,
                dur,
            });
        }
        k += 1;
        t += 2.0;
    }
    let bg = background();
    let noise: Vec<f32> = (0..65_521).map(|_| rng.range(0, 4) as f32 - 2.0).collect();
    Scenario {
        fps,
        seconds,
        events,
        n,
        shape,
        bg,
        noise,
        rng_state: rng.0,
    }
}

impl Scenario {
    /// Calls `f(i, frame)` for each camera frame in order, building one frame
    /// at a time into a reused buffer.
    fn for_each_frame(&self, mut f: impl FnMut(u32, &[u8])) {
        let mut rng = Rng(self.rng_state);
        let (bg, noise, shape, fps) = (&self.bg, &self.noise, self.shape, self.fps);
        let mut out = Vec::with_capacity(bg.len());
        for i in 0..self.n {
            let cov: f64 = self
                .events
                .iter()
                .map(|e| self.coverage(i, e))
                .sum::<f64>()
                .min(1.0);
            let ph = i as f32 * 0.04 * 56.0 / fps as f32;
            let bx = (215.0 + 150.0 * ph.sin()) as i32;
            let by = (60.0 + 20.0 * (ph * 0.7).cos() + 20.0) as i32;
            out.clear();
            let noff = rng.range(0, noise.len() as u64 - 1) as usize;
            for y in 0..H as i32 {
                let gain = match shape {
                    Shape::Whole(g) => 1.0 - cov as f32 * (1.0 - g),
                    Shape::Band(g, y0, y1) if (y0 as i32..y1 as i32).contains(&y) => {
                        1.0 - cov as f32 * (1.0 - g)
                    }
                    Shape::Band(..) => 1.0,
                };
                let band = (1.0 + 0.02 * ((y as f32 + i as f32 * 3.0) * 0.12).sin()) * gain;
                let row = &bg[(y as u32 * W) as usize..((y as u32 + 1) * W) as usize];
                let in_y = (by..by + 30).contains(&y);
                for (x, &b) in row.iter().enumerate() {
                    let l = if in_y && (bx..bx + 40).contains(&(x as i32)) {
                        250.0
                    } else {
                        b
                    };
                    let nz = noise[(noff + y as usize * W as usize + x) % noise.len()];
                    out.push((l * band + nz).clamp(0.0, 255.0) as u8);
                }
            }
            f(i, &out);
        }
    }
}

fn analyse(s: &Scenario) -> (Report, glitch_period::Summary) {
    let mut f = Finder::new(Config { max_events: 64 });
    let step = 1_000_000.0 / s.fps;
    let mut ts = Vec::new();
    s.for_each_frame(|i, fr| {
        let pts = (i as f64 * step) as u64;
        ts.push(pts);
        f.push(i, pts, W, H, fr);
    });
    let r = f.finish();
    let evs: Vec<glitch_period::Event> = r
        .events
        .iter()
        .filter(|e| e.classification.class.is_glitch() && e.score >= glitch::GLITCH_THRESHOLD)
        .map(|e| glitch_period::Event {
            frame: e.seq,
            ts_us: e.pts_us,
            score: e.score,
            duration_frames: e.classification.frames.max(1),
        })
        .collect();
    let sum = glitch_period::analyze(&evs, (s.seconds * 1e6) as u64, &ts);
    (r, sum)
}

/// Run a scenario and check: every injected event found at its first covered
/// frame (+-1), nothing else reported, duration in frames within the covered
/// range, class in `classes`, period within 10 % of 2 s.
fn run(s: &Scenario, label: &str, classes: &[Class]) -> (Report, glitch_period::Summary) {
    let (r, sum) = analyse(s);
    println!(
        "== {label}: {} frames, {} injected, baseline median {:.2} p95 {:.2} max {:.2}",
        r.frames,
        s.events.len(),
        r.baseline.median,
        r.baseline.p95,
        r.baseline.max
    );
    println!("inj_frame cover(half/any) | found_frame frames score  class   kind");
    let glitches: Vec<_> = r
        .events
        .iter()
        .filter(|e| e.score >= glitch::GLITCH_THRESHOLD)
        .collect();
    for k in 0..s.events.len() {
        let (f, half, any) = s.span(k);
        let e = glitches
            .iter()
            .find(|e| (e.seq as i64 - f as i64).abs() <= 1);
        match e {
            Some(e) => println!(
                "{f:9} {half}/{any} | {:11} {:6} {:6.1}  {:7} {}",
                e.seq,
                e.classification.frames,
                e.score,
                e.classification.class.as_str(),
                e.kind.as_str()
            ),
            None => println!("{f:9} {half}/{any} | MISSING"),
        }
        let e = e.unwrap_or_else(|| panic!("event at frame {f} not found:\n{}", r.summary()));
        assert!(
            e.score > 3.0 * r.baseline.p95,
            "score {} vs p95 {}",
            e.score,
            r.baseline.p95
        );
        let fr = e.classification.frames;
        assert!(
            (half.max(1)..=any).contains(&fr),
            "event at {f}: {fr} frames, expected {half}..={any}"
        );
        let c = e.classification.class;
        assert!(
            classes.contains(&c),
            "event at {f} classified {}",
            c.as_str()
        );
    }
    assert_eq!(
        glitches.len(),
        s.events.len(),
        "extra events: {}",
        r.summary()
    );
    let p = sum.period_us.expect("period") as f64 / 1e6;
    println!(
        "period {p:.3} s jitter {:?} us, occurrences {}, missing {}, {}",
        sum.jitter_us,
        sum.occurrences.len(),
        sum.missing_count,
        sum.text
    );
    assert!((p - 2.0).abs() <= 0.2, "period {p}");
    assert_eq!(sum.occurrences.len(), s.events.len());
    (r, sum)
}

const DIP: &[Class] = &[Class::Dip, Class::Black];
const BAND_OK: &[Class] = &[Class::Band, Class::Local, Class::Other];

fn all_glitches(r: &Report) -> impl Iterator<Item = &glitch::Event> {
    r.events
        .iter()
        .filter(|e| e.score >= glitch::GLITCH_THRESHOLD)
}

fn s40(j: u64) -> Scenario {
    // 2 panel frames (33 ms) dark; at 40 fps (25 ms) that is 1.33 camera frames.
    synth(40.0, 20.0, Shape::Whole(0.6), 2.0 / 60.0, 0.0, &[], j, 0x40)
}

fn s30(j: u64) -> Scenario {
    synth(30.0, 20.0, Shape::Whole(0.6), 2.0 / 60.0, 0.0, &[], j, 0x30)
}

fn sband(j: u64) -> Scenario {
    // Rows 150..260 (about 1/4 of 410) go dark.
    let sh = Shape::Band(0.1, 150, 260);
    synth(56.0, 20.0, sh, 2.0 / 56.0, 0.0, &[], j, 0xBA)
}

fn sskip(j: u64) -> Scenario {
    synth(
        56.0,
        20.0,
        Shape::Whole(0.6),
        2.0 / 56.0,
        0.0,
        &[3, 6],
        j,
        0x5C,
    )
}

fn check_band(s: &Scenario) {
    let (r, _) = run(s, "band", BAND_OK);
    for e in all_glitches(&r) {
        // Whole-screen classes must not claim a partial event.
        assert!(
            !matches!(e.classification.class, Class::Dip | Class::Black),
            "band event called {}",
            e.classification.class.as_str()
        );
        // The area points at the dark rows (150..260 of 410), not the screen.
        let a = e.classification.area;
        assert!((0.15..=0.4).contains(&a), "area {a}");
    }
}

fn check_skipped(s: &Scenario) {
    assert!(s.events.len() >= 6);
    let (_, sum) = run(s, "skipped", DIP);
    assert_eq!(sum.missing_count, 2, "{}", sum.text);
}

// ---- frame-aligned events: the finder must get all of these ----

#[test]
fn capture_40fps_of_60hz_panel() {
    run(&s40(0), "40 fps", DIP);
}

#[test]
fn capture_30fps_of_60hz_panel() {
    run(&s30(0), "30 fps", DIP);
}

#[test]
fn full_black_frame_per_event() {
    let s = synth(56.0, 20.0, Shape::Whole(0.0), 2.0 / 56.0, 0.0, &[], 0, 0xB1);
    let (r, _) = run(&s, "black", &[Class::Black]);
    for e in all_glitches(&r) {
        assert!(e.classification.mean_change < -0.8);
    }
}

#[test]
fn horizontal_band_per_event() {
    check_band(&sband(0));
}

#[test]
fn event_straddles_two_camera_frames() {
    // One 56 fps frame interval of darkness, starting half a frame late:
    // half the exposure of each of two frames.
    let off = 0.5 / 56.0;
    let s = synth(56.0, 20.0, Shape::Whole(0.2), 1.0 / 56.0, off, &[], 0, 0x57);
    let (r, _) = run(&s, "straddle", DIP);
    for e in all_glitches(&r) {
        assert!((1..=2).contains(&e.classification.frames));
    }
}

#[test]
fn two_skipped_events_in_20s() {
    check_skipped(&sskip(0));
}

// ---- random phase (+-20 ms jitter): events land at any point of a frame ----
// A partially exposed first or last camera frame is a half-way step. The
// finder scores such a phase-split run by its strongest frame against the
// frames just outside the whole run (src/glitch.rs, `phase_split`), so each
// event is one report at its first affected frame. Before that fix these
// scored "weak" (40 fps: 6.4 for a -23 % dip; 30 fps: 3.2; band: 4.5) or
// were missed. Run with `--nocapture` to see the scores.

#[test]
fn random_phase_40fps() {
    run(&s40(20), "40 fps random phase", DIP);
}

#[test]
fn random_phase_30fps() {
    run(&s30(20), "30 fps random phase", DIP);
}

#[test]
fn random_phase_band() {
    check_band(&sband(20));
}

#[test]
fn random_phase_two_skipped_events() {
    check_skipped(&sskip(20));
}
