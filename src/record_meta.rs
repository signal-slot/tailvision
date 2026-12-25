// SPDX-License-Identifier: MIT
//! Sidecar JSON next to each recording (`x.mp4` -> `x.json`): the exact facts
//! of a recording (mode, fps, drops, glitch events) without parsing the MP4.

use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Events kept in a sidecar; the rest are counted in `notes`.
pub const MAX_EVENTS: usize = 200;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EventMeta {
    pub frame: u32,
    pub t_s: f32,
    pub score: f32,
    pub kind: String,
    pub frames_long: u32,
    pub area: Option<[u32; 4]>,
    pub stills: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Baseline {
    pub p50: f32,
    pub p95: f32,
    pub p99: f32,
    pub max: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PeriodMeta {
    pub period_s: f32,
    pub jitter_s: f32,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecordMeta {
    pub version: u32,
    pub started_utc: String,
    pub board: String,
    pub sensor_mode: String,
    pub width: u32,
    pub height: u32,
    pub fps_requested: Option<f32>,
    pub fps_nominal: f32,
    pub fps_measured: f32,
    pub frames: u32,
    pub dropped: u32,
    pub duration_s: f32,
    pub exposure_us: Option<u32>,
    pub region: Option<[u32; 4]>,
    pub screen_quad: Option<[[f32; 2]; 4]>,
    pub crop: bool,
    pub mp4: String,
    pub events: Vec<EventMeta>,
    pub baseline: Option<Baseline>,
    pub period: Option<PeriodMeta>,
    pub notes: Vec<String>,
}

/// `x.mp4` -> `x.json` (any extension is replaced; none is added).
pub fn sidecar_path(mp4: &Path) -> PathBuf {
    mp4.with_extension("json")
}

impl RecordMeta {
    /// Cap `events` at [`MAX_EVENTS`], noting how many were dropped.
    /// Events are expected in report order (worst first), so the head is kept.
    fn capped(&self) -> RecordMeta {
        let mut m = self.clone();
        if m.events.len() > MAX_EVENTS {
            let dropped = m.events.len() - MAX_EVENTS;
            m.events.truncate(MAX_EVENTS);
            m.notes.push(format!(
                "{dropped} more events not listed (sidecar keeps {MAX_EVENTS})"
            ));
        }
        m
    }

    /// Write to a temp file in the same directory, then rename over `path`.
    pub fn write_atomic(&self, path: &Path) -> std::io::Result<()> {
        let json = serde_json::to_vec_pretty(&self.capped()).map_err(std::io::Error::other)?;
        let dir = path.parent().filter(|d| !d.as_os_str().is_empty());
        let name = path
            .file_name()
            .ok_or_else(|| std::io::Error::other("sidecar path has no file name"))?;
        let mut tmp_name = name.to_os_string();
        tmp_name.push(format!(".tmp{}", std::process::id()));
        let tmp = match dir {
            Some(d) => d.join(&tmp_name),
            None => PathBuf::from(&tmp_name),
        };
        let res = (|| {
            let mut f = std::fs::File::create(&tmp)?;
            f.write_all(&json)?;
            f.sync_all()?;
            std::fs::rename(&tmp, path)
        })();
        if res.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        res
    }

    #[allow(dead_code)] // read back by tests and host tools
    /// Read a sidecar; unknown fields are ignored.
    pub fn read(path: &Path) -> std::io::Result<RecordMeta> {
        let data = std::fs::read(path)?;
        serde_json::from_slice(&data).map_err(std::io::Error::other)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(n: usize) -> RecordMeta {
        RecordMeta {
            version: 1,
            started_utc: "2026-12-19T10:00:00Z".into(),
            board: "licheerv-nano".into(),
            sensor_mode: "1280x720@60".into(),
            width: 1280,
            height: 720,
            fps_requested: Some(60.0),
            fps_nominal: 60.0,
            fps_measured: 59.7,
            frames: 600,
            dropped: 2,
            duration_s: 10.0,
            exposure_us: Some(16000),
            region: Some([1, 2, 3, 4]),
            screen_quad: Some([[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]),
            crop: true,
            mp4: "x.mp4".into(),
            events: (0..n)
                .map(|i| EventMeta {
                    frame: i as u32,
                    t_s: i as f32 / 60.0,
                    score: 1.5,
                    kind: "black".into(),
                    frames_long: 1,
                    area: Some([0, 0, 10, 10]),
                    stills: vec!["a.jpg".into()],
                })
                .collect(),
            baseline: Some(Baseline {
                p50: 1.0,
                p95: 2.0,
                p99: 3.0,
                max: 4.0,
            }),
            period: Some(PeriodMeta {
                period_s: 1.85,
                jitter_s: 0.01,
                count: 5,
            }),
            notes: vec![],
        }
    }

    fn dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rm-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn round_trip() {
        let d = dir("rt");
        let p = d.join("a.json");
        let m = sample(3);
        m.write_atomic(&p).unwrap();
        assert_eq!(RecordMeta::read(&p).unwrap(), m);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn atomic_leaves_no_temp() {
        let d = dir("tmp");
        let p = d.join("a.json");
        sample(1).write_atomic(&p).unwrap();
        sample(2).write_atomic(&p).unwrap();
        let names: Vec<_> = std::fs::read_dir(&d)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(names, vec!["a.json".to_string()]);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn caps_events() {
        let d = dir("cap");
        let p = d.join("a.json");
        sample(MAX_EVENTS + 25).write_atomic(&p).unwrap();
        let m = RecordMeta::read(&p).unwrap();
        assert_eq!(m.events.len(), MAX_EVENTS);
        assert!(m.notes.iter().any(|n| n.starts_with("25 more events")));
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn sidecar_names() {
        assert_eq!(
            sidecar_path(Path::new("/r/x.mp4")),
            PathBuf::from("/r/x.json")
        );
    }

    #[test]
    fn unknown_fields_ignored() {
        let d = dir("fwd");
        let p = d.join("a.json");
        let mut v = serde_json::to_value(sample(1)).unwrap();
        v["future"] = serde_json::json!({"x": 1});
        v["events"][0]["extra"] = serde_json::json!(true);
        std::fs::write(&p, serde_json::to_vec(&v).unwrap()).unwrap();
        assert_eq!(RecordMeta::read(&p).unwrap(), sample(1));
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn exactly_max_events_is_not_capped() {
        let d = dir("exact");
        let p = d.join("a.json");
        sample(MAX_EVENTS).write_atomic(&p).unwrap();
        let m = RecordMeta::read(&p).unwrap();
        assert_eq!(m.events.len(), MAX_EVENTS);
        assert!(m.notes.is_empty(), "{:?}", m.notes);
        sample(MAX_EVENTS + 1).write_atomic(&p).unwrap();
        let m = RecordMeta::read(&p).unwrap();
        assert_eq!(
            m.notes,
            vec![format!(
                "1 more events not listed (sidecar keeps {MAX_EVENTS})"
            )]
        );
        // The head (worst first) is kept.
        assert_eq!(m.events.last().unwrap().frame, MAX_EVENTS as u32 - 1);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn write_without_file_name_or_dir_fails_cleanly() {
        let e = sample(1).write_atomic(Path::new("/")).unwrap_err();
        assert!(e.to_string().contains("no file name"), "{e}");
        // Missing directory: error, and nothing left behind.
        let d = dir("nodir");
        let p = d.join("missing").join("a.json");
        assert!(sample(1).write_atomic(&p).is_err());
        assert!(!d.join("missing").exists());
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn read_rejects_garbage_and_missing() {
        let d = dir("bad");
        let p = d.join("a.json");
        std::fs::write(&p, b"not json").unwrap();
        assert!(RecordMeta::read(&p).is_err());
        assert!(RecordMeta::read(&d.join("none.json")).is_err());
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn sidecar_replaces_any_extension() {
        assert_eq!(
            sidecar_path(Path::new("x.y.mp4")),
            PathBuf::from("x.y.json")
        );
        assert_eq!(sidecar_path(Path::new("x")), PathBuf::from("x.json"));
    }
}
