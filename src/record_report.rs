//! Compact reply for the MCP `record` tool: a short text an agent can act on
//! without watching the video, and a compact JSON of the same facts.
//!
//! The input structs are plain data, independent of the glitch finder; the
//! recording engine maps its own types onto them.

use serde::Serialize;
use std::fmt::Write;

/// Default number of events listed individually.
pub const DEFAULT_MAX_EVENTS: usize = 10;

// Noise warning thresholds, from tests/glitch_dark_scene.rs: the baseline p95
// of the change score is about 3.9 at 1x gain and about 19 at 32x gain, and
// there a real dip still scores only about 1.5x p95 or less (it is still
// caught by the fixed glitch threshold). A baseline p95 of 8 lies between the
// two (about 8x gain); a score/p95 ratio under 2 means the event does not
// stand out from the noise by much. Either condition adds the warning.
pub const NOISY_BASELINE_P95: f64 = 8.0;
pub const NOISY_MIN_RATIO: f64 = 2.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum EventKind {
    Dip,
    /// Whole-screen brightness rise.
    Rise,
    Black,
    /// Uniform fill at a level other than black (no content).
    Blank,
    Band,
    Tear,
    Shift,
    Local,
    /// None of the shapes fits.
    Other,
    /// The recording's steady rolling-shutter / refresh banding.
    Banding,
    Animation,
}

impl EventKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Dip => "dip",
            Self::Rise => "rise",
            Self::Black => "black",
            Self::Blank => "blank",
            Self::Band => "band",
            Self::Tear => "tear",
            Self::Shift => "shift",
            Self::Local => "local",
            Self::Other => "other",
            Self::Banding => "banding",
            Self::Animation => "animation",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct VideoFacts {
    pub url: String,
    pub codec: String,
    pub width: u32,
    pub height: u32,
    pub fps_requested: Option<f64>,
    pub fps_actual: f64,
    pub duration_s: f64,
    pub frames: u32,
    pub dropped: u32,
    pub sensor_mode: Option<String>,
    pub exposure_ms: Option<f64>,
    pub frame_interval_ms: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Event {
    pub frame: u32,
    pub t_s: f64,
    pub score: f64,
    /// Camera frames the event lasts; 0 = a lasting change.
    pub frames: u32,
    pub kind: EventKind,
    /// Affected fraction of the screen area (0..1).
    pub area_fraction: Option<f64>,
    /// Affected box in region pixels: x, y, w, h.
    pub area_box: Option<[u32; 4]>,
    pub stills: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct AnalysisFacts {
    /// Analysed region, e.g. "screen" or "x,y,w,h".
    pub region: String,
    pub baseline_p50: f64,
    pub baseline_p95: f64,
    pub events: Vec<Event>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PeriodFacts {
    pub mean_s: f64,
    pub min_s: f64,
    pub max_s: f64,
    pub count: u32,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct RecordReport {
    pub video: VideoFacts,
    /// `None` = analysis unavailable (see notes).
    pub analysis: Option<AnalysisFacts>,
    pub period: Option<PeriodFacts>,
    pub notes: Vec<String>,
}

fn f1(v: f64) -> String {
    format!("{v:.1}")
}

fn fnum(v: f64) -> String {
    // Trim trailing zeros: 30.0 -> "30", 29.97 -> "29.97".
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

impl RecordReport {
    /// Human/agent text. Lists at most `max_events` events, counts the rest.
    pub fn text(&self, max_events: usize) -> String {
        let v = &self.video;
        let mut o = String::new();
        let fps = match v.fps_requested {
            Some(r) if (r - v.fps_actual).abs() > 0.05 => {
                format!("{} fps (requested {})", fnum(v.fps_actual), fnum(r))
            }
            _ => format!("{} fps", fnum(v.fps_actual)),
        };
        let _ = writeln!(
            o,
            "Recorded {}s: {} {}x{} {}, {} frames, {} dropped",
            fnum(v.duration_s),
            v.codec,
            v.width,
            v.height,
            fps,
            v.frames,
            v.dropped
        );
        let _ = writeln!(o, "Video: {}", v.url);
        if v.sensor_mode.is_some() || v.exposure_ms.is_some() {
            let mut p = Vec::new();
            if let Some(m) = &v.sensor_mode {
                p.push(format!("mode {m}"));
            }
            match (v.exposure_ms, v.frame_interval_ms) {
                (Some(e), Some(i)) => p.push(format!(
                    "exposure {} ms of {} ms frame interval{}",
                    f1(e),
                    f1(i),
                    if e + 0.5 >= i {
                        " (no gaps)"
                    } else {
                        " (gaps between exposures)"
                    }
                )),
                (Some(e), None) => p.push(format!("exposure {} ms", f1(e))),
                _ => {}
            }
            let _ = writeln!(o, "Sensor: {}", p.join(", "));
        }
        o.push_str(&self.analysis_section(max_events));
        for n in &self.notes {
            let _ = writeln!(o, "Note: {n}");
        }
        o
    }

    /// The analysis part of [`Self::text`] alone (analysis, events and
    /// period, without the video lines and notes), for a reply that states
    /// the video facts itself.
    pub fn analysis_section(&self, max_events: usize) -> String {
        let mut o = String::new();
        match &self.analysis {
            None => {
                let _ = writeln!(
                    o,
                    "Analysis unavailable: no glitch analysis was done; view the video to look for glitches."
                );
            }
            Some(a) => self.analysis_text(&mut o, a, max_events),
        }
        if let Some(p) = &self.period {
            let _ = writeln!(
                o,
                "Periodic: {} events about every {} s (min {}, max {})",
                p.count,
                f1(p.mean_s),
                f1(p.min_s),
                f1(p.max_s)
            );
        }
        o
    }

    /// Plain warning when the scene is noisy (dark or high gain), else `None`.
    pub fn noise_warning(&self) -> Option<String> {
        let a = self.analysis.as_ref()?;
        let p95 = a.baseline_p95;
        let high = p95 >= NOISY_BASELINE_P95;
        let low = p95 > 0.0 && a.events.iter().any(|e| e.score / p95 < NOISY_MIN_RATIO);
        if !(high || low) {
            return None;
        }
        Some(format!(
            "Warning: the scene is noisy (dark or high gain): baseline p95 {}{}. Raw scores are still shown for every event; judge events by the absolute score, not by the x p95 ratio.",
            fnum(p95),
            if low && !high {
                ", some events score under 2x p95"
            } else {
                ""
            }
        ))
    }

    fn analysis_text(&self, o: &mut String, a: &AnalysisFacts, max_events: usize) {
        let base = a.baseline_p95;
        let _ = writeln!(
            o,
            "Analysis region {}: change score baseline p50 {} p95 {}",
            a.region,
            fnum(a.baseline_p50),
            fnum(a.baseline_p95)
        );
        if let Some(w) = self.noise_warning() {
            let _ = writeln!(o, "{w}");
        }
        if a.events.is_empty() {
            let _ = writeln!(
                o,
                "No glitch found: no frame stood out from the baseline (p95 {}).",
                fnum(base)
            );
            return;
        }
        let n = a.events.len();
        let _ = writeln!(o, "{n} event{}:", if n == 1 { "" } else { "s" });
        for e in a.events.iter().take(max_events) {
            let lasts = match e.frames {
                0 => "lasting change".to_string(),
                1 => "1 frame".to_string(),
                n => format!("{n} frames"),
            };
            let mut l = format!(
                "- frame {} t={}s score {} ({}x p95) {lasts} {}",
                e.frame,
                fnum(e.t_s),
                fnum(e.score),
                fnum(if base > 0.0 { e.score / base } else { 0.0 }),
                e.kind.as_str()
            );
            if let Some(b) = e.area_box {
                let _ = write!(l, " box {},{} {}x{}", b[0], b[1], b[2], b[3]);
            } else if let Some(f) = e.area_fraction {
                let _ = write!(l, " area {}%", (f * 100.0).round());
            }
            if e.kind == EventKind::Animation {
                l.push_str(" [looks like normal UI animation]");
            }
            let _ = writeln!(o, "{l}");
            for s in &e.stills {
                let _ = writeln!(o, "  still: {s}");
            }
        }
        if n > max_events {
            let _ = writeln!(o, "+{} more (see JSON for all)", n - max_events);
        }
        if a.events
            .iter()
            .any(|e| matches!(e.kind, EventKind::Band | EventKind::Banding))
        {
            let _ = writeln!(
                o,
                "Band: horizontal bands that drift or beat between frames are usually rolling-shutter/refresh aliasing, not corruption; a real glitch does not repeat at the beat period and appears in the stills as changed content."
            );
        }
    }

    /// Compact JSON of the same facts; events are capped like the text.
    pub fn json(&self, max_events: usize) -> String {
        let mut r = self.clone();
        let mut extra = 0usize;
        if let Some(a) = r.analysis.as_mut()
            && a.events.len() > max_events
        {
            extra = a.events.len() - max_events;
            a.events.truncate(max_events);
        }
        let mut v = serde_json::to_value(&r).unwrap_or_default();
        if let Some(w) = self.noise_warning() {
            v["noise_warning"] = w.into();
        }
        if extra > 0 {
            v["events_omitted"] = extra.into();
        }
        v.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video() -> VideoFacts {
        VideoFacts {
            url: "http://tv/recordings/r1.mp4".into(),
            codec: "h264".into(),
            width: 1280,
            height: 720,
            fps_requested: Some(60.0),
            fps_actual: 50.0,
            duration_s: 10.0,
            frames: 500,
            dropped: 2,
            sensor_mode: Some("1280x720@50".into()),
            exposure_ms: Some(20.0),
            frame_interval_ms: Some(20.0),
        }
    }

    fn ev(frame: u32, score: f64, kind: EventKind) -> Event {
        Event {
            frame,
            t_s: frame as f64 / 50.0,
            score,
            frames: 1,
            kind,
            area_fraction: Some(0.5),
            area_box: None,
            stills: vec![],
        }
    }

    #[test]
    fn no_event() {
        let r = RecordReport {
            video: video(),
            analysis: Some(AnalysisFacts {
                region: "screen".into(),
                baseline_p50: 0.4,
                baseline_p95: 1.2,
                events: vec![],
            }),
            ..Default::default()
        };
        assert_eq!(
            r.text(10),
            "Recorded 10s: h264 1280x720 50 fps (requested 60), 500 frames, 2 dropped\n\
Video: http://tv/recordings/r1.mp4\n\
Sensor: mode 1280x720@50, exposure 20.0 ms of 20.0 ms frame interval (no gaps)\n\
Analysis region screen: change score baseline p50 0.4 p95 1.2\n\
No glitch found: no frame stood out from the baseline (p95 1.2).\n"
        );
    }

    #[test]
    fn unavailable() {
        let r = RecordReport {
            video: video(),
            notes: vec!["this board cannot analyse".into()],
            ..Default::default()
        };
        assert_eq!(
            r.text(10),
            "Recorded 10s: h264 1280x720 50 fps (requested 60), 500 frames, 2 dropped\n\
Video: http://tv/recordings/r1.mp4\n\
Sensor: mode 1280x720@50, exposure 20.0 ms of 20.0 ms frame interval (no gaps)\n\
Analysis unavailable: no glitch analysis was done; view the video to look for glitches.\n\
Note: this board cannot analyse\n"
        );
    }

    #[test]
    fn periodic_flicker() {
        let mut e1 = ev(92, 38.0, EventKind::Black);
        e1.frames = 3;
        e1.stills = vec!["http://tv/recordings/r1-92.jpg".into()];
        let mut e2 = ev(185, 36.5, EventKind::Black);
        e2.frames = 2;
        let r = RecordReport {
            video: video(),
            analysis: Some(AnalysisFacts {
                region: "screen".into(),
                baseline_p50: 0.4,
                baseline_p95: 1.2,
                events: vec![e1, e2],
            }),
            period: Some(PeriodFacts {
                mean_s: 1.85,
                min_s: 1.8,
                max_s: 1.9,
                count: 5,
            }),
            notes: vec![],
        };
        assert_eq!(
            r.text(10),
            "Recorded 10s: h264 1280x720 50 fps (requested 60), 500 frames, 2 dropped\n\
Video: http://tv/recordings/r1.mp4\n\
Sensor: mode 1280x720@50, exposure 20.0 ms of 20.0 ms frame interval (no gaps)\n\
Analysis region screen: change score baseline p50 0.4 p95 1.2\n\
2 events:\n\
- frame 92 t=1.84s score 38 (31.67x p95) 3 frames black area 50%\n\
\x20 still: http://tv/recordings/r1-92.jpg\n\
- frame 185 t=3.7s score 36.5 (30.42x p95) 2 frames black area 50%\n\
Periodic: 5 events about every 1.9 s (min 1.8, max 1.9)\n"
        );
        let j: serde_json::Value = serde_json::from_str(&r.json(10)).unwrap();
        assert_eq!(j["analysis"]["events"][0]["kind"], "black");
        assert_eq!(j["period"]["count"], 5);
        assert!(j.get("events_omitted").is_none());
    }

    #[test]
    fn lasting_change_banding_and_analysis_section() {
        let mut e1 = ev(40, 30.0, EventKind::Blank);
        e1.frames = 0;
        e1.area_box = Some([0, 0, 640, 360]);
        let e2 = ev(80, 9.0, EventKind::Banding);
        let r = RecordReport {
            video: video(),
            analysis: Some(AnalysisFacts {
                region: "screen".into(),
                baseline_p50: 1.0,
                baseline_p95: 3.0,
                events: vec![e1, e2],
            }),
            ..Default::default()
        };
        let a = r.analysis_section(10);
        assert!(
            a.contains(
                "- frame 40 t=0.8s score 30 (10x p95) lasting change blank box 0,0 640x360\n"
            ),
            "{a}"
        );
        assert!(a.contains("1 frame banding area 50%"), "{a}");
        assert!(a.contains("Band: "), "{a}");
        assert!(!a.contains("Recorded "), "{a}");
        assert!(r.text(10).ends_with(&a));
        let j: serde_json::Value = serde_json::from_str(&r.json(10)).unwrap();
        assert_eq!(j["analysis"]["events"][0]["kind"], "blank");
        assert_eq!(j["analysis"]["events"][1]["kind"], "banding");
    }

    #[test]
    fn many_events_truncated() {
        let mut events: Vec<Event> = (0..15)
            .map(|i| ev(10 + i * 7, 5.0 + i as f64, EventKind::Dip))
            .collect();
        events[1].kind = EventKind::Animation;
        events[2].kind = EventKind::Band;
        let r = RecordReport {
            video: video(),
            analysis: Some(AnalysisFacts {
                region: "10,20,300,200".into(),
                baseline_p50: 0.5,
                baseline_p95: 2.0,
                events,
            }),
            ..Default::default()
        };
        let t = r.text(3);
        assert_eq!(
            t,
            "Recorded 10s: h264 1280x720 50 fps (requested 60), 500 frames, 2 dropped\n\
Video: http://tv/recordings/r1.mp4\n\
Sensor: mode 1280x720@50, exposure 20.0 ms of 20.0 ms frame interval (no gaps)\n\
Analysis region 10,20,300,200: change score baseline p50 0.5 p95 2\n\
15 events:\n\
- frame 10 t=0.2s score 5 (2.5x p95) 1 frame dip area 50%\n\
- frame 17 t=0.34s score 6 (3x p95) 1 frame animation area 50% [looks like normal UI animation]\n\
- frame 24 t=0.48s score 7 (3.5x p95) 1 frame band area 50%\n\
+12 more (see JSON for all)\n\
Band: horizontal bands that drift or beat between frames are usually rolling-shutter/refresh aliasing, not corruption; a real glitch does not repeat at the beat period and appears in the stills as changed content.\n"
        );
        assert!(t.lines().count() <= 40);
        let j: serde_json::Value = serde_json::from_str(&r.json(3)).unwrap();
        assert_eq!(j["analysis"]["events"].as_array().unwrap().len(), 3);
        assert_eq!(j["events_omitted"], 12);
    }

    fn report(video: VideoFacts, p95: f64, events: Vec<Event>) -> RecordReport {
        RecordReport {
            video,
            analysis: Some(AnalysisFacts {
                region: "screen".into(),
                baseline_p50: 0.1,
                baseline_p95: p95,
                events,
            }),
            ..Default::default()
        }
    }

    fn first_line(r: &RecordReport) -> String {
        r.text(10).lines().next().unwrap().to_string()
    }

    #[test]
    fn requested_fps_is_shown_only_when_it_differs_by_more_than_0_05() {
        let mut v = video();
        v.fps_actual = 50.0;
        v.fps_requested = Some(50.0);
        let r = |v: &VideoFacts| first_line(&report(v.clone(), 1.0, vec![]));
        assert!(
            r(&v).ends_with("50 fps, 500 frames, 2 dropped"),
            "{}",
            r(&v)
        );
        v.fps_requested = Some(50.04);
        assert!(!r(&v).contains("requested"), "{}", r(&v));
        v.fps_requested = Some(49.96);
        assert!(
            !r(&v).contains("requested"),
            "below by under 0.05: {}",
            r(&v)
        );
        v.fps_requested = Some(50.1);
        assert!(r(&v).contains("50 fps (requested 50.1)"), "{}", r(&v));
        v.fps_requested = Some(49.9);
        assert!(r(&v).contains("50 fps (requested 49.9)"), "{}", r(&v));
        // Exactly 0.05 apart is not "more than".
        v.fps_actual = 0.0;
        v.fps_requested = Some(0.05);
        assert!(!r(&v).contains("requested"), "{}", r(&v));
        v.fps_requested = None;
        assert!(!r(&v).contains("requested"), "{}", r(&v));
    }

    #[test]
    fn sensor_line_with_only_one_of_mode_and_exposure() {
        let sensor = |v: VideoFacts| {
            report(v, 1.0, vec![])
                .text(10)
                .lines()
                .find(|l| l.starts_with("Sensor:"))
                .map(str::to_string)
        };
        let mut v = video();
        v.sensor_mode = None;
        v.frame_interval_ms = None;
        assert_eq!(
            sensor(v.clone()).as_deref(),
            Some("Sensor: exposure 20.0 ms")
        );
        v.frame_interval_ms = Some(33.3);
        assert_eq!(
            sensor(v.clone()).as_deref(),
            Some("Sensor: exposure 20.0 ms of 33.3 ms frame interval (gaps between exposures)")
        );
        v.exposure_ms = None;
        assert_eq!(sensor(v.clone()), None, "neither mode nor exposure");
        v.sensor_mode = Some("1280x720@50".into());
        assert_eq!(sensor(v).as_deref(), Some("Sensor: mode 1280x720@50"));
    }

    #[test]
    fn noise_warning_thresholds() {
        let w = |p95: f64, scores: &[f64]| {
            let events = scores.iter().map(|s| ev(1, *s, EventKind::Dip)).collect();
            report(video(), p95, events).noise_warning()
        };
        // Quiet scene, every event stands out.
        assert_eq!(w(1.2, &[38.0]), None);
        assert_eq!(w(1.2, &[]), None);
        // A score of exactly twice p95 is not "under 2x".
        assert_eq!(w(1.0, &[2.0]), None);
        // Under 2x: the warning names the cause.
        let low = w(4.0, &[6.0]).expect("ratio 1.5");
        assert!(low.contains("baseline p95 4,"), "{low}");
        assert!(low.contains(", some events score under 2x p95"), "{low}");
        // The ratio is score / p95, not score * p95.
        assert_eq!(w(4.0, &[9.0]), None);
        // High baseline alone: warning without the ratio clause.
        let high = w(9.0, &[100.0]).expect("p95 9");
        assert!(high.contains("baseline p95 9."), "{high}");
        assert!(!high.contains("under 2x"), "{high}");
        assert!(w(NOISY_BASELINE_P95, &[1000.0]).is_some());
        assert!(w(7.9, &[1000.0]).is_none());
        // Both: the high-baseline wording wins.
        let both = w(9.0, &[1.0]).unwrap();
        assert!(!both.contains("under 2x"), "{both}");
        // No baseline (p95 0): the ratio is not computed, so no warning even
        // for a score a division would turn into -inf.
        assert_eq!(w(0.0, &[-1.0]), None);
        // The warning reaches the text and the JSON.
        let r = report(video(), 4.0, vec![ev(1, 6.0, EventKind::Dip)]);
        assert!(r.text(10).contains("Warning: the scene is noisy"));
        let j: serde_json::Value = serde_json::from_str(&r.json(10)).unwrap();
        assert!(j["noise_warning"].as_str().unwrap().starts_with("Warning"));
        assert!(report(video(), 1.0, vec![]).noise_warning().is_none());
        assert!(RecordReport::default().noise_warning().is_none());
    }

    #[test]
    fn exactly_max_events_are_all_listed_with_no_more_line() {
        let events = vec![ev(1, 50.0, EventKind::Dip), ev(2, 50.0, EventKind::Dip)];
        let r = report(video(), 1.0, events);
        let t = r.text(2);
        assert!(t.contains("2 events:"), "{t}");
        assert!(!t.contains("more (see JSON"), "{t}");
        let t = r.text(1);
        assert!(t.contains("+1 more (see JSON for all)"), "{t}");
        let j: serde_json::Value = serde_json::from_str(&r.json(2)).unwrap();
        assert_eq!(j["analysis"]["events"].as_array().unwrap().len(), 2);
        assert!(j.get("events_omitted").is_none());
        let j: serde_json::Value = serde_json::from_str(&r.json(1)).unwrap();
        assert_eq!(j["events_omitted"], 1);
    }
}
