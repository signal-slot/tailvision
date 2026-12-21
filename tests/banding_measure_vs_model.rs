//! Measured banding (`refresh_measure`) agrees with the predicted beat
//! (`banding::predict`) on synthetic rolling-shutter frames (plan #495, c5/c9).
//!
//! Row `y` of frame `k` is exposed at `t = k / fps + y * line_time`, where the
//! display brightness varies at its refresh rate. Frames are 1296 rows (IMX708
//! sensor height); the line time is chosen so a 60 Hz band is 180 rows wide.
//! Sign convention: both modules report a drift in rows per frame; the test
//! asserts that they agree in sign as well as magnitude.

#[path = "../src/banding.rs"]
mod banding;
#[path = "../src/refresh_measure.rs"]
mod refresh_measure;

const ROWS: usize = 1296;
const FRAMES: usize = 12;
/// 60 Hz band spacing = 1 / (60 * LINE_TIME) = 180 rows.
const LINE_TIME: f64 = 1.0 / (60.0 * 180.0);

/// Row profiles of `FRAMES` rolling-shutter frames (mean removed like `row_profile`; flicker is a cosine of the
/// display refresh phase, exposure shorter than a period).
fn frames(refresh_hz: f64, fps: f64) -> Vec<Vec<f64>> {
    (0..FRAMES)
        .map(|k| {
            (0..ROWS)
                .map(|y| {
                    let t = k as f64 / fps + y as f64 * LINE_TIME;
                    40.0 * (2.0 * std::f64::consts::PI * refresh_hz * t).cos()
                })
                .collect()
        })
        .collect()
}

/// Smallest signed difference of `a` and `b` modulo `period`.
fn wrapped_diff(a: f64, b: f64, period: f64) -> f64 {
    let d = (a - b).rem_euclid(period);
    if d > period / 2.0 { d - period } else { d }
}

fn check(refresh_hz: f64, fps: f64) {
    let pred = banding::predict(
        LINE_TIME as f32,
        (1.0 / fps) as f32,
        (1.0 / 120.0) as f32,
        refresh_hz as f32,
    );
    let rep = refresh_measure::measure(&frames(refresh_hz, fps), LINE_TIME, fps);
    let tag = format!("{refresh_hz} Hz @ {fps} fps");
    assert!(rep.banding, "{tag}: banding not found: {rep:?}");
    let spacing = pred.spacing_rows as f64;
    assert!(
        (rep.period_rows - spacing).abs() < 0.03 * spacing,
        "{tag}: period {} vs predicted {spacing}",
        rep.period_rows
    );
    // Drift is only defined modulo one band; compare the wrapped difference.
    let d = wrapped_diff(
        rep.drift_rows_per_frame,
        pred.drift_rows_per_frame as f64,
        spacing,
    );
    assert!(
        d.abs() < 2.0,
        "{tag}: drift {} vs predicted {}",
        rep.drift_rows_per_frame,
        pred.drift_rows_per_frame
    );
    assert!(rep.steady(), "{tag}: drift not steady: {rep:?}");
    // The spatial band frequency is the refresh frequency aliased by the row clock.
    assert!((rep.band_hz - 1.0 / (spacing * LINE_TIME)).abs() < 0.03 * refresh_hz);
}

#[test]
fn measured_period_and_drift_match_model() {
    for &hz in &[60.0, 59.94, 50.0] {
        for &fps in &[30.0, 48.0, 56.0] {
            // 60 Hz at 30 fps is the static case, tested separately.
            if hz == 60.0 && fps == 30.0 {
                continue;
            }
            check(hz, fps);
        }
    }
}

#[test]
fn drift_direction_agrees_with_model() {
    // 60 Hz at 48 fps: 1.25 periods per frame, wraps to +0.25 -> bands move up.
    // 50 Hz at 30 fps: 1.667 periods per frame -> -0.333 -> bands move down.
    for &(hz, fps) in &[(60.0, 48.0), (60.0, 56.0), (50.0, 30.0), (50.0, 56.0)] {
        let pred = banding::predict(LINE_TIME as f32, (1.0 / fps) as f32, 0.001, hz as f32);
        let rep = refresh_measure::measure(&frames(hz, fps), LINE_TIME, fps);
        assert!(
            pred.drift_rows_per_frame * rep.drift_rows_per_frame as f32 > 0.0,
            "{hz} Hz @ {fps} fps: sign differs, measured {} predicted {}",
            rep.drift_rows_per_frame,
            pred.drift_rows_per_frame
        );
    }
}

#[test]
fn beat_matches_model() {
    // beat_hz = fps * |drift| / period must equal |refresh - k*fps| aliased.
    for &(hz, fps) in &[(60.0, 48.0), (60.0, 56.0), (50.0, 48.0), (59.94, 56.0)] {
        let rep = refresh_measure::measure(&frames(hz, fps), LINE_TIME, fps);
        let k = (hz / fps).round();
        let expect = (hz - k * fps).abs();
        assert!(
            (rep.beat_hz - expect).abs() < 0.05 * expect + 0.1,
            "{hz} Hz @ {fps} fps: beat {} vs {expect}",
            rep.beat_hz
        );
    }
}

#[test]
fn fps_dividing_refresh_is_stationary() {
    // 60 Hz at 30 fps: exactly two refreshes per frame, bands do not move.
    let pred = banding::predict(LINE_TIME as f32, 1.0 / 30.0, 0.001, 60.0);
    assert_eq!(pred.drift_rows_per_frame, 0.0, "model must say static");
    let profiles = frames(60.0, 30.0);
    let rep = refresh_measure::measure(&profiles, LINE_TIME, 30.0);
    assert!(rep.banding, "{rep:?}");
    assert!(
        (rep.period_rows - pred.spacing_rows as f64).abs() < 0.03 * pred.spacing_rows as f64,
        "{rep:?}"
    );
    assert!(rep.drift_rows_per_frame.abs() < 0.5, "{rep:?}");
    assert!(rep.beat_hz < 0.1, "{rep:?}");
    assert!(rep.steady(), "{rep:?}");

    // The model's own estimator calls it steady with no drift too.
    let p32: Vec<Vec<f32>> = profiles
        .iter()
        .map(|p| p.iter().map(|&v| v as f32).collect())
        .collect();
    let est = banding::estimate(&p32);
    assert!(est.is_steady(), "{est:?}");
    assert!(est.drift_rows_per_frame.abs() < 0.5, "{est:?}");
}

#[test]
fn model_estimate_agrees_with_measure() {
    for &(hz, fps) in &[(60.0, 48.0), (60.0, 56.0), (50.0, 30.0)] {
        let profiles = frames(hz, fps);
        let rep = refresh_measure::measure(&profiles, LINE_TIME, fps);
        let p32: Vec<Vec<f32>> = profiles
            .iter()
            .map(|p| p.iter().map(|&v| v as f32).collect())
            .collect();
        let est = banding::estimate(&p32);
        assert!(est.is_steady(), "{hz}@{fps}: {est:?}");
        assert!(
            (est.spacing_rows as f64 - rep.period_rows).abs() < 0.03 * rep.period_rows,
            "{hz}@{fps}: {est:?} vs {rep:?}"
        );
        assert!(
            wrapped_diff(
                est.drift_rows_per_frame as f64,
                rep.drift_rows_per_frame,
                rep.period_rows
            )
            .abs()
                < 2.0,
            "{hz}@{fps}: {est:?} vs {rep:?}"
        );
    }
}
