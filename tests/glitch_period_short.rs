//! Short recordings: 2-3 occurrences are "too few to judge", not "not periodic".

#[path = "../src/glitch_period.rs"]
mod glitch_period;

use glitch_period::{Event, analyze};

const FRAME_US: u64 = 16_667;

fn run(n: usize) -> glitch_period::Summary {
    let ts: Vec<u64> = (0..1200u64).map(|i| i * FRAME_US).collect();
    let evs: Vec<Event> = (0..n)
        .map(|i| {
            let t = 1_000_000 + i as u64 * 2_000_000;
            let f = (t / FRAME_US) as usize;
            Event {
                frame: f as u32,
                ts_us: ts[f],
                score: 10.0,
                duration_frames: 1,
            }
        })
        .collect();
    analyze(&evs, 20_000_000, &ts)
}

#[test]
fn three_events_too_short() {
    let s = run(3);
    assert!(!s.periodic);
    assert!(s.too_few);
    assert!(
        s.text.starts_with("too few events to judge a period"),
        "{}",
        s.text
    );
    assert!(!s.text.contains("not periodic"), "{}", s.text);
    assert!(s.text.contains("at least 4"), "{}", s.text);
}

#[test]
fn four_events_periodic() {
    let s = run(4);
    assert!(s.periodic);
    assert!(!s.too_few);
    assert!(
        s.text.starts_with("periodic: 4 occurrences every 2.00"),
        "{}",
        s.text
    );
}

#[test]
fn two_events_too_short_one_is_single() {
    assert!(run(2).too_few);
    let s = run(1);
    assert!(!s.too_few);
    assert!(s.text.starts_with("single occurrence"));
}
