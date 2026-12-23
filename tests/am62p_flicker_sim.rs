//! The measured AM62P flicker, synthesised: whole screen dark for 2-3 frames
//! about every 1.85 s (1.74-2.08 s) at 56 fps, seen as ~470x410 px of luma
//! with a moving UI element, mild noise and steady rolling-shutter banding.
//! Runs the frames through the glitch finder, the period analysis and the
//! classifier. A second scenario at 30 fps, where a 2-frame event may show
//! as one frame. Fixed seed, no external crates beyond the crate's own.

#[path = "../src/glitch.rs"]
mod glitch;
#[path = "../src/glitch_period.rs"]
mod glitch_period;

use glitch::{Class, Config, Finder, Report};

const W: u32 = 470;
const H: u32 = 410;

#[derive(Clone)]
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

struct Scenario {
    fps: f64,
    seconds: f64,
    /// (first frame, frames) of each injected event.
    events: Vec<(u32, u32)>,
    n: u32,
    bg: Vec<f32>,
    noise: Vec<f32>,
    /// Generator state after the events and the noise table; each frame
    /// draws from it in order, so frames are made on demand.
    rng: Rng,
}

impl Scenario {
    /// The frames, one at a time; none is kept after the consumer drops it.
    fn frames(&self) -> impl Iterator<Item = Vec<u8>> + '_ {
        let mut rng = self.rng.clone();
        (0..self.n).map(move |i| self.frame(&mut rng, i))
    }
}

fn synth(fps: f64, seconds: f64, durations: &[u32], seed: u64) -> Scenario {
    let mut rng = Rng(seed);
    let n = (fps * seconds) as u32;
    let mut events = Vec::new();
    let mut t = 0.9 + rng.range(0, 300) as f64 / 1000.0;
    while t < seconds - 0.5 {
        let dur = durations[rng.range(0, durations.len() as u64 - 1) as usize];
        events.push(((t * fps) as u32, dur));
        t += rng.range(1740, 1960) as f64 / 1000.0;
    }
    let bg = background();
    let noise: Vec<f32> = (0..65_521).map(|_| rng.range(0, 4) as f32 - 2.0).collect();
    Scenario {
        fps,
        seconds,
        events,
        n,
        bg,
        noise,
        rng,
    }
}

impl Scenario {
    fn frame(&self, rng: &mut Rng, i: u32) -> Vec<u8> {
        let (bg, noise, events) = (&self.bg, &self.noise, &self.events);
        let hit = events.iter().any(|&(f, d)| i >= f && i < f + d);
        // Moving element: 40x30 block along a smooth path.
        let ph = i as f32 * 0.04;
        let bx = (215.0 + 150.0 * ph.sin()) as i32;
        let by = (60.0 + 20.0 * (ph * 0.7).cos() + 20.0) as i32;
        let mut out = Vec::with_capacity(bg.len());
        let gain = if hit { 0.6 } else { 1.0 };
        // Per-frame offset into a fixed noise table (cheap in debug).
        let noff = rng.range(0, noise.len() as u64 - 1) as usize;
        for y in 0..H as i32 {
            // Steady band, 2 % of brightness, drifting slowly.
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
        out
    }
}

fn analyse(s: &Scenario) -> (Report, glitch_period::Summary) {
    let mut f = Finder::new(Config { max_events: 64 });
    let step = 1_000_000.0 / s.fps;
    let mut ts = Vec::new();
    for (i, fr) in s.frames().enumerate() {
        let pts = (i as f64 * step) as u64;
        ts.push(pts);
        f.push(i as u32, pts, W, H, &fr);
    }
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

fn run(s: &Scenario, label: &str, min_dur: u32, max_dur: u32) {
    let (r, sum) = analyse(s);
    println!(
        "== {label}: {} frames, {} injected, baseline median {:.2} p95 {:.2} max {:.2}",
        r.frames,
        s.events.len(),
        r.baseline.median,
        r.baseline.p95,
        r.baseline.max
    );
    println!("inj_frame dur | found_frame frames score  class   kind");
    let glitches: Vec<_> = r
        .events
        .iter()
        .filter(|e| e.score >= glitch::GLITCH_THRESHOLD)
        .collect();
    for &(f, d) in &s.events {
        let e = glitches
            .iter()
            .find(|e| (e.seq as i64 - f as i64).abs() <= 1);
        match e {
            Some(e) => println!(
                "{f:9} {d:3} | {:11} {:6} {:6.1}  {:7} {}",
                e.seq,
                e.classification.frames,
                e.score,
                e.classification.class.as_str(),
                e.kind.as_str()
            ),
            None => println!("{f:9} {d:3} | MISSING"),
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
            (min_dur..=max_dur).contains(&fr),
            "event at {f}: {fr} frames"
        );
        let c = e.classification.class;
        assert!(
            matches!(c, Class::Black | Class::Dip),
            "event at {f} classified {}",
            c.as_str()
        );
    }
    // Nothing else is reported as a glitch.
    assert_eq!(
        glitches.len(),
        s.events.len(),
        "extra events: {}",
        r.summary()
    );
    for e in &glitches {
        assert!(
            s.events
                .iter()
                .any(|&(f, _)| (e.seq as i64 - f as i64).abs() <= 1),
            "spurious event at seq {}",
            e.seq
        );
    }
    let p = sum.period_us.expect("period") as f64 / 1e6;
    println!(
        "period {p:.3} s jitter {:?} us, occurrences {}, {}",
        sum.jitter_us,
        sum.occurrences.len(),
        sum.text
    );
    assert!((p - 1.85).abs() <= 0.1, "period {p}");
    assert_eq!(sum.occurrences.len(), s.events.len());
}

#[test]
fn am62p_56fps() {
    let s = synth(56.0, 18.0, &[2, 3], 0xA62);
    assert!(s.events.len() >= 8);
    run(&s, "56 fps", 2, 3);
}

#[test]
fn am62p_30fps() {
    let s = synth(30.0, 18.0, &[1, 2], 0x30F);
    assert!(s.events.len() >= 8);
    // 33 ms event may show as one frame.
    run(&s, "30 fps", 1, 2);
}
