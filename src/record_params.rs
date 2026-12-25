//! Options shared by the MCP `record` tool and `GET /record.mp4`.
//!
//! The MCP side deserializes [`RecordParams`] from JSON; the HTTP side calls
//! [`RecordParams::from_query`] (region as `region=x0,y0,x1,y1`). Both then call
//! [`RecordParams::validate`] to get a [`RecordRequest`] with every default filled in.
#![allow(dead_code)]

pub const MIN_SECONDS: u32 = 1;
pub const MAX_SECONDS: u32 = 60;
pub const DEFAULT_SECONDS: u32 = 10;
pub const DEFAULT_STILLS: u32 = 3;
pub const MAX_STILLS: u32 = 12;
pub const MAX_FPS: f32 = 240.0;

#[derive(Debug, Clone, Default, serde::Deserialize, serde::Serialize, schemars::JsonSchema)]
pub struct RecordParams {
    /// How long to record, in seconds (1..60, default 10).
    pub seconds: Option<u32>,
    /// Frames per second to ask for. The board picks the nearest sensor mode it has and says so in the reply; omit for the fastest mode that suits the resolution.
    pub fps: Option<f32>,
    /// Crop the video to the detected screen instead of the whole camera frame (default false).
    pub crop: Option<bool>,
    /// Reuse the corners from the previous detection instead of detecting again (default false; faster when the camera does not move).
    pub reuse_detection: Option<bool>,
    /// Which screen when several are in view: the number capture_debug draws on each (1 = leftmost). Finds every screen, so it takes longer; omit for the single most screen-like one.
    pub screen: Option<u32>,
    /// A rough box [x0, y0, x1, y1] around the wanted screen, in pixels of the capture_debug frame; the screen is detected inside it. A little larger than the screen is best; it need not be exact. In a URL query: region=x0,y0,x1,y1.
    pub region: Option<[f32; 4]>,
    /// Look for glitches (abrupt or one-frame changes of the screen) in the recording and report them with stills (default true).
    pub analyse: Option<bool>,
    /// Most event stills (before / glitch / after crops) to return, worst first (0..12, default 3).
    pub stills: Option<u32>,
}

/// Validated, fully defaulted options.
#[derive(Debug, Clone, PartialEq)]
pub struct RecordRequest {
    pub seconds: u32,
    pub fps: Option<f32>,
    pub crop: bool,
    pub reuse_detection: bool,
    pub screen: Option<usize>,
    pub region: Option<[f32; 4]>,
    pub analyse: bool,
    pub stills: u32,
}

/// The query string as it arrives; `region` is a comma list.
#[derive(Debug, Default, serde::Deserialize)]
struct RawQuery {
    seconds: Option<u32>,
    fps: Option<f32>,
    crop: Option<bool>,
    reuse_detection: Option<bool>,
    reuse: Option<bool>,
    screen: Option<u32>,
    region: Option<String>,
    analyse: Option<bool>,
    stills: Option<u32>,
}

fn parse_region(s: &str) -> Result<[f32; 4], String> {
    let parts: Vec<&str> = s
        .split(|c: char| c == ',' || c.is_whitespace())
        .filter(|p| !p.is_empty())
        .collect();
    if parts.len() != 4 {
        return Err(format!(
            "region needs four numbers x0,y0,x1,y1, got {} in {s:?}",
            parts.len()
        ));
    }
    let mut r = [0f32; 4];
    for (i, p) in parts.iter().enumerate() {
        r[i] = p
            .parse::<f32>()
            .map_err(|_| format!("region value {p:?} is not a number"))?;
    }
    Ok(r)
}

impl RecordParams {
    /// Parse a URL query string (without the leading `?`). `reuse=1` is accepted
    /// as an alias of `reuse_detection`, like `/screen.jpg`. `1`/`0` count as booleans.
    pub fn from_query(query: &str) -> Result<Self, String> {
        // serde_urlencoded wants true/false; map 1/0/on/off first.
        let pairs: Vec<(String, String)> =
            serde_urlencoded::from_str(query).map_err(|e| format!("bad query string: {e}"))?;
        let pairs: Vec<(String, String)> = pairs
            .into_iter()
            .map(|(k, v)| {
                let v = match (k.as_str(), v.as_str()) {
                    ("crop" | "reuse" | "reuse_detection" | "analyse", "1" | "on" | "yes") => {
                        "true".to_string()
                    }
                    ("crop" | "reuse" | "reuse_detection" | "analyse", "0" | "off" | "no") => {
                        "false".to_string()
                    }
                    _ => v,
                };
                (k, v)
            })
            .collect();
        let re = serde_urlencoded::to_string(&pairs).map_err(|e| e.to_string())?;
        let raw: RawQuery =
            serde_urlencoded::from_str(&re).map_err(|e| format!("bad query value: {e}"))?;
        let region = match raw.region.as_deref() {
            None | Some("") => None,
            Some(s) => Some(parse_region(s)?),
        };
        Ok(Self {
            seconds: raw.seconds,
            fps: raw.fps,
            crop: raw.crop,
            reuse_detection: raw.reuse_detection.or(raw.reuse),
            screen: raw.screen,
            region,
            analyse: raw.analyse,
            stills: raw.stills,
        })
    }

    /// Check ranges and conflicts and fill in defaults.
    pub fn validate(&self) -> Result<RecordRequest, String> {
        let seconds = self.seconds.unwrap_or(DEFAULT_SECONDS);
        if !(MIN_SECONDS..=MAX_SECONDS).contains(&seconds) {
            return Err(format!(
                "seconds must be {MIN_SECONDS}..{MAX_SECONDS}, got {seconds}"
            ));
        }
        if let Some(f) = self.fps
            && (!f.is_finite() || f <= 0.0 || f > MAX_FPS)
        {
            return Err(format!(
                "fps must be above 0 and at most {MAX_FPS}, got {f}"
            ));
        }
        if self.screen.is_some() && self.region.is_some() {
            return Err(
                "screen and region conflict: give one (screen = a number from capture_debug, region = a box around the screen)"
                    .into(),
            );
        }
        if self.screen == Some(0) {
            return Err("screen counts from 1 (1 = leftmost)".into());
        }
        if let Some(r) = self.region {
            if r.iter().any(|v| !v.is_finite() || *v < 0.0) {
                return Err(format!(
                    "region must be four non-negative numbers, got {r:?}"
                ));
            }
            if r[2] <= r[0] || r[3] <= r[1] {
                return Err(format!(
                    "region must be [x0, y0, x1, y1] with x1 > x0 and y1 > y0, got {r:?}"
                ));
            }
        }
        let stills = self.stills.unwrap_or(DEFAULT_STILLS);
        if stills > MAX_STILLS {
            return Err(format!("stills must be 0..{MAX_STILLS}, got {stills}"));
        }
        Ok(RecordRequest {
            seconds,
            fps: self.fps,
            crop: self.crop.unwrap_or(false),
            reuse_detection: self.reuse_detection.unwrap_or(false),
            screen: self.screen.map(|n| n as usize),
            region: self.region,
            analyse: self.analyse.unwrap_or(true),
            stills,
        })
    }
}

/// Result of [`clamp_fps`].
#[derive(Debug, Clone, PartialEq)]
pub struct FpsChoice {
    pub fps: f32,
    /// Set when the asked-for rate was changed.
    pub note: Option<String>,
}

/// Pick the rate to use from the board's available `modes` (fps values, any order).
/// `None` asks for the board's fastest. A request between two modes goes to the
/// nearest one at or below it when there is one (never silently faster than asked),
/// else to the slowest mode. Returns None when `modes` is empty.
pub fn clamp_fps(requested: Option<f32>, modes: &[f32]) -> Option<FpsChoice> {
    let mut m: Vec<f32> = modes
        .iter()
        .copied()
        .filter(|f| f.is_finite() && *f > 0.0)
        .collect();
    m.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let (&lo, &hi) = (m.first()?, m.last()?);
    let Some(want) = requested else {
        return Some(FpsChoice {
            fps: hi,
            note: None,
        });
    };
    let fps = if want >= hi {
        hi
    } else if want < lo {
        lo
    } else {
        m.iter()
            .copied()
            .rev()
            .find(|f| *f <= want + 1e-3)
            .unwrap_or(lo)
    };
    let note = ((fps - want).abs() > 1e-3).then(|| {
        let list: Vec<String> = m.iter().map(|f| format!("{f}")).collect();
        format!(
            "fps {want} is not available here; recording at {fps} fps (modes: {})",
            list.join(", ")
        )
    });
    Some(FpsChoice { fps, note })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults() {
        let r = RecordParams::default().validate().unwrap();
        assert_eq!(r.seconds, 10);
        assert_eq!(r.fps, None);
        assert!(!r.crop && !r.reuse_detection);
        assert!(r.analyse);
        assert_eq!(r.stills, 3);
        assert_eq!(r.screen, None);
        assert_eq!(r.region, None);
    }

    #[test]
    fn seconds_range() {
        let p = |s| {
            RecordParams {
                seconds: Some(s),
                ..Default::default()
            }
            .validate()
        };
        assert!(p(0).is_err());
        assert!(p(1).is_ok());
        assert!(p(60).is_ok());
        assert!(p(61).unwrap_err().contains("1..60"));
    }

    #[test]
    fn other_ranges() {
        let bad_fps = RecordParams {
            fps: Some(-1.0),
            ..Default::default()
        };
        assert!(bad_fps.validate().is_err());
        let nan = RecordParams {
            fps: Some(f32::NAN),
            ..Default::default()
        };
        assert!(nan.validate().is_err());
        let st = RecordParams {
            stills: Some(13),
            ..Default::default()
        };
        assert!(st.validate().is_err());
        let st0 = RecordParams {
            stills: Some(0),
            ..Default::default()
        };
        assert_eq!(st0.validate().unwrap().stills, 0);
    }

    #[test]
    fn region_and_screen() {
        let both = RecordParams {
            screen: Some(1),
            region: Some([0.0, 0.0, 10.0, 10.0]),
            ..Default::default()
        };
        assert!(both.validate().unwrap_err().contains("conflict"));
        let flipped = RecordParams {
            region: Some([10.0, 0.0, 5.0, 10.0]),
            ..Default::default()
        };
        assert!(flipped.validate().is_err());
        let zero = RecordParams {
            screen: Some(0),
            ..Default::default()
        };
        assert!(zero.validate().is_err());
        let ok = RecordParams {
            region: Some([1.0, 2.0, 30.0, 40.0]),
            ..Default::default()
        };
        assert_eq!(ok.validate().unwrap().region, Some([1.0, 2.0, 30.0, 40.0]));
    }

    #[test]
    fn query() {
        let p = RecordParams::from_query(
            "seconds=15&fps=60&crop=1&reuse=true&region=10,20.5,300,400&analyse=0&stills=5",
        )
        .unwrap();
        let r = p.validate().unwrap();
        assert_eq!(r.seconds, 15);
        assert_eq!(r.fps, Some(60.0));
        assert!(r.crop && r.reuse_detection && !r.analyse);
        assert_eq!(r.stills, 5);
        assert_eq!(r.region, Some([10.0, 20.5, 300.0, 400.0]));
        assert!(RecordParams::from_query("").unwrap().validate().is_ok());
        assert!(RecordParams::from_query("region=1,2,3").is_err());
        assert!(RecordParams::from_query("region=a,b,c,d").is_err());
        assert!(RecordParams::from_query("seconds=abc").is_err());
        assert!(
            RecordParams::from_query("screen=2")
                .unwrap()
                .validate()
                .is_ok()
        );
    }

    #[test]
    fn json() {
        let p: RecordParams =
            serde_json::from_str(r#"{"seconds":5,"region":[1,2,3,4],"crop":true}"#).unwrap();
        let r = p.validate().unwrap();
        assert_eq!((r.seconds, r.crop), (5, true));
    }

    #[test]
    fn schema_has_fields() {
        let schema = schemars::schema_for!(RecordParams);
        let v = serde_json::to_value(&schema).unwrap();
        let props = v["properties"].as_object().unwrap();
        for k in [
            "seconds",
            "fps",
            "crop",
            "screen",
            "region",
            "reuse_detection",
        ] {
            let d = props.get(k).unwrap_or_else(|| panic!("missing {k}"));
            assert!(
                d["description"].as_str().is_some_and(|s| !s.is_empty()),
                "{k}"
            );
        }
    }

    #[test]
    fn fps_clamp() {
        let modes = [30.0, 60.0, 120.0];
        let c = clamp_fps(Some(60.0), &modes).unwrap();
        assert_eq!((c.fps, c.note), (60.0, None));
        let c = clamp_fps(Some(200.0), &modes).unwrap();
        assert_eq!(c.fps, 120.0);
        assert!(c.note.unwrap().contains("120"));
        let c = clamp_fps(Some(10.0), &modes).unwrap();
        assert_eq!(c.fps, 30.0);
        assert!(c.note.is_some());
        let c = clamp_fps(Some(90.0), &modes).unwrap();
        assert_eq!(c.fps, 60.0);
        let c = clamp_fps(None, &modes).unwrap();
        assert_eq!((c.fps, c.note), (120.0, None));
        assert!(clamp_fps(Some(30.0), &[]).is_none());
    }

    fn with_fps(f: f32) -> Result<RecordRequest, String> {
        RecordParams {
            fps: Some(f),
            ..Default::default()
        }
        .validate()
    }

    #[test]
    fn fps_bounds() {
        assert_eq!(with_fps(60.0).unwrap().fps, Some(60.0));
        assert_eq!(with_fps(MAX_FPS).unwrap().fps, Some(MAX_FPS));
        assert!(with_fps(MAX_FPS + 0.5).unwrap_err().contains("240"));
        assert!(with_fps(f32::INFINITY).is_err());
        assert!(with_fps(0.0).is_err());
        assert!(with_fps(0.001).is_ok());
    }

    #[test]
    fn stills_boundary() {
        let st = |n| {
            RecordParams {
                stills: Some(n),
                ..Default::default()
            }
            .validate()
        };
        assert_eq!(st(MAX_STILLS).unwrap().stills, 12);
        assert!(st(MAX_STILLS + 1).unwrap_err().contains("0..12"));
    }

    #[test]
    fn region_values_must_be_finite_and_non_negative() {
        let reg = |r| {
            RecordParams {
                region: Some(r),
                ..Default::default()
            }
            .validate()
        };
        // zero is fine
        assert!(reg([0.0, 0.0, 10.0, 10.0]).is_ok());
        // a negative corner is rejected for its sign, whatever else is valid
        for r in [
            [-0.5, 0.0, 10.0, 10.0],
            [0.0, -0.5, 10.0, 10.0],
            [-5.0, -5.0, -1.0, -1.0],
        ] {
            assert!(reg(r).unwrap_err().contains("non-negative"), "{r:?}");
        }
        // an infinite corner is rejected even though x1 > x0
        let e = reg([0.0, 0.0, f32::INFINITY, 10.0]).unwrap_err();
        assert!(e.contains("non-negative"), "{e}");
        assert!(reg([f32::NAN, 0.0, 10.0, 10.0]).is_err());
        // an empty box is rejected, with its own message
        assert!(reg([5.0, 0.0, 5.0, 10.0]).unwrap_err().contains("x1 > x0"));
        assert!(reg([0.0, 5.0, 10.0, 5.0]).unwrap_err().contains("y1 > y0"));
    }

    #[test]
    fn clamp_fps_ignores_unusable_modes() {
        // NaN, infinite, negative and zero rates are not modes
        let junk = [f32::NAN, f32::INFINITY, -5.0, 0.0, 30.0];
        assert_eq!(clamp_fps(None, &junk).unwrap().fps, 30.0);
        assert_eq!(clamp_fps(Some(1000.0), &junk).unwrap().fps, 30.0);
        // a zero mode must not become the slowest one
        let c = clamp_fps(Some(10.0), &[0.0, 30.0]).unwrap();
        assert_eq!(c.fps, 30.0);
        assert!(c.note.unwrap().contains("modes: 30)"));
        assert!(clamp_fps(Some(30.0), &[0.0, f32::NAN, -1.0]).is_none());
    }

    #[test]
    fn clamp_fps_tolerance_between_close_modes() {
        // At the slowest mode a faster one 0.0005 above still counts as "at or
        // below the request": the nearest such mode wins.
        let close = [30.0, 30.0005, 60.0];
        assert_eq!(clamp_fps(Some(30.0), &close).unwrap().fps, 30.0005);
        // Just below the slowest mode it is the slowest, not the near-duplicate.
        assert_eq!(clamp_fps(Some(29.9995), &close).unwrap().fps, 30.0);
    }

    #[test]
    fn clamp_fps_note_threshold_is_strict() {
        // |fps - want| exactly 1e-3 is "the same rate": no note.
        let c = clamp_fps(Some(0.0), &[0.001]).unwrap();
        assert_eq!(c.fps, 0.001);
        assert_eq!(c.note, None);
        let c = clamp_fps(Some(0.0), &[0.002]).unwrap();
        assert!(c.note.is_some());
    }
}
