//! Recording: N seconds of H.264 from the camera into an MP4, with the
//! glitch finder run on a small luma picture of the screen region of every
//! frame, so an agent learns where the screen glitched without watching.
//!
//! Every backend (the recorder program of a board) turns its output into
//! [`RecEvent`]s; [`record`] writes the access units into the MP4 as they
//! come (only the sample tables stay in RAM), feeds the analysis frames to
//! [`glitch::Finder`] on its own thread, and afterwards writes
//! `report.json` and one JPEG per event (before | glitch | after |
//! difference).
//!
//! Backends: `cvi-still --codec h264` on the LicheeRV Nano ([`cvi`]),
//! `rpicam-vid` on the Raspberry Pi ([`rpicam`]); a UVC webcam cannot record
//! here.
//!
//! The camera is used like a still capture: the recording holds the camera
//! lock of [`crate::libcamera`] for its whole run, so stills and the camera
//! list wait for it (or answer from their cache) instead of colliding.

pub(crate) mod cvi;
pub(crate) mod keep;
pub(crate) mod rpicam;

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, anyhow, bail};
use image::GrayImage;
use serde_json::{Value, json};

use crate::board::Board;
use crate::capture::{Backend, ShotRequest};
use crate::event_sheet::{self, Frame};
use crate::glitch::{self, GLITCH_THRESHOLD};
use crate::glitch_stills::Rect;
use crate::mp4::{Mp4Info, Mp4Writer};
use crate::pipeline::{self, CornerCache, Located};
use crate::record_caps::{self, Route};
use crate::record_meta::{self, RecordMeta};
use crate::record_report::{self, RecordReport};
use crate::scene_motion::{self, SceneMotion};
use crate::score_csv::{self, ScoreCsvWriter};
use crate::{contact_sheet, event_area, exposure_plan, h264_sps, record_cleanup, record_preflight};
use keep::FrameKeep;

/// What a recorder hands over, in stream order.
#[derive(Debug)]
pub enum RecEvent {
    /// Settings of the recording, once before the first frame.
    Info(Value),
    /// One H.264 access unit, Annex B (start codes).
    AccessUnit {
        #[allow(dead_code)] // part of the stream's record, not read here
        seq: u32,
        pts_us: u64,
        data: Vec<u8>,
    },
    /// 8-bit luma of the screen region of one frame (same `seq` as its
    /// access unit), rows packed.
    Analysis {
        seq: u32,
        pts_us: u64,
        width: u32,
        height: u32,
        luma: Vec<u8>,
    },
    /// Totals, last.
    End(Value),
}

/// Shortest and longest recording, in seconds.
pub const MIN_SECONDS: f32 = 1.0;
pub const MAX_SECONDS: f32 = 60.0;

/// What to record.
#[derive(Debug, Clone)]
pub struct RecordRequest {
    /// Length in seconds, clamped to [`MIN_SECONDS`]..=[`MAX_SECONDS`].
    pub seconds: f32,
    /// Sensor frame rate; the recorder clamps it to what the mode allows.
    pub fps: Option<f32>,
    /// Record only the box around the detected screen.
    pub crop: bool,
    /// Exposure as long as the frame period, so nothing falls between two
    /// exposures. Default true.
    pub full_exposure: bool,
    /// Run the glitch finder on the screen region. Default true.
    pub analyse: bool,
    /// Which sensor mode: see [`ModeChoice`]. Default auto.
    pub mode: ModeChoice,
    /// Which screen, as for take_screenshot (screen, region,
    /// reuse_detection, manual_corners, min_area_ratio).
    pub screen: pipeline::ScreenRequest,
}

impl Default for RecordRequest {
    fn default() -> Self {
        Self {
            seconds: 10.0,
            fps: None,
            crop: false,
            full_exposure: true,
            analyse: true,
            mode: ModeChoice::Auto,
            screen: pipeline::ScreenRequest::default(),
        }
    }
}

/// Which sensor mode a recording uses (fps against field of view).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ModeChoice {
    /// The default (full) mode, the fast one when the requested fps is above
    /// the default mode's maximum and the screen fits its field of view.
    #[default]
    Auto,
    /// The default mode: the whole sensor, 2304x1296 on the LicheeRV.
    Full,
    /// The fastest mode, a crop of the sensor's centre (1536x864 on the
    /// LicheeRV); falls back to full when the screen is not inside it.
    Fast,
}

impl std::str::FromStr for ModeChoice {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "" | "auto" => Ok(Self::Auto),
            "full" | "wide" => Ok(Self::Full),
            "fast" => Ok(Self::Fast),
            o => Err(format!("mode must be auto, full or fast, got {o:?}")),
        }
    }
}

/// A recorder's faster sensor mode, which is a crop of the default one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct FastMode {
    /// Its frame, in pixels.
    pub frame: (u32, u32),
    /// Where its frame starts in the default mode's frame.
    pub origin: (u32, u32),
    /// The default mode's highest fps.
    pub full_max_fps: f32,
    /// This mode's highest fps.
    pub max_fps: f32,
}

/// The mode a recording uses: the fast one, or None for the default, and
/// what to tell the agent about the choice. `screen` is the detected screen
/// box in the default frame, when there is one.
pub(crate) fn choose_mode(
    want: ModeChoice,
    fps: Option<f32>,
    fast: Option<FastMode>,
    screen: Option<[u32; 4]>,
) -> (Option<FastMode>, Option<String>) {
    let Some(f) = fast else {
        let note = if want == ModeChoice::Fast {
            Some("mode fast: this recorder has only one sensor mode; it was used".to_string())
        } else if fps.is_none() {
            Some("default: fastest mode (no fps given; this recorder has one sensor mode, run at the highest fps it delivers)".to_string())
        } else {
            None
        };
        return (None, note);
    };
    match want {
        ModeChoice::Full => return (None, None),
        ModeChoice::Auto if fps.is_some_and(|v| v <= f.full_max_fps) => return (None, None),
        _ => {}
    }
    let why = match want {
        ModeChoice::Auto => match fps {
            Some(v) => format!(
                "auto: {v:.1} fps is above the full mode's maximum {:.2}",
                f.full_max_fps
            ),
            None => "default: fastest mode, no fps given".to_string(),
        },
        _ => "fast as asked".to_string(),
    };
    if let Some([x, y, w, h]) = screen {
        let (x1, y1) = (f.origin.0 + f.frame.0, f.origin.1 + f.frame.1);
        if x < f.origin.0 || y < f.origin.1 || x + w > x1 || y + h > y1 {
            return (
                None,
                Some(format!(
                    "mode fast ({why}) is not used: the screen (box {x},{y} {w}x{h} of the full frame) reaches outside the fast mode's field of view ({},{} to {x1},{y1}); the full mode was used, fps is limited to {:.2}",
                    f.origin.0, f.origin.1, f.full_max_fps
                )),
            );
        }
    }
    (
        Some(f),
        Some(format!(
            "mode fast {}x{} ({why}): a crop of the sensor, up to {:.2} fps",
            f.frame.0, f.frame.1, f.max_fps
        )),
    )
}

impl RecordRequest {
    /// The length actually recorded.
    pub fn seconds(&self) -> f32 {
        if self.seconds.is_finite() {
            self.seconds.clamp(MIN_SECONDS, MAX_SECONDS)
        } else {
            MIN_SECONDS
        }
    }
}

/// A finished recording, in `<dir>/<id>/`.
#[derive(Debug)]
pub struct Recording {
    /// Directory name under the recordings directory (UTC time, safe as a
    /// path component).
    pub id: String,
    pub dir: PathBuf,
    pub mp4: Mp4Info,
    /// The recorder's info record (settings as used).
    pub info: Value,
    /// The recorder's end record (totals), `Null` when it sent none.
    pub end: Value,
    /// The glitch finder's report, when analysis ran.
    pub report: Option<glitch::Report>,
    /// One JPEG per report event, in the report's order.
    pub stills: Vec<PathBuf>,
    /// The report's events for the reply, in the same order (score,
    /// descending), with how many frames each lasts, the affected box and
    /// the names of its stills.
    pub events: Vec<record_report::Event>,
    /// Contact sheets (`sheet-N.jpg`: the frames before, during and after
    /// the event, labelled with frame number and time) of the top
    /// [`SHEET_EVENTS`] events: (index into the events, path).
    pub sheets: Vec<(usize, PathBuf)>,
    /// Why a top event has no contact sheet, or why there are none.
    pub sheet_notes: Vec<String>,
    /// Box of the recorder's frame that was analysed (x, y, w, h pixels).
    pub analysis: Option<[u32; 4]>,
    /// How the screen was found (None: not looked for, or not found).
    pub screen_source: Option<crate::screen::Source>,
    /// Which sensor mode was chosen and why (None: the default, not asked).
    pub mode_note: Option<String>,
    /// Things that went wrong without spoiling the video.
    pub warnings: Vec<String>,
    /// [`exposure_plan::describe`] of the full-frame exposure plan, when
    /// full exposure was asked for and the recorder named its fps.
    pub exposure_plan: Option<String>,
    /// The per-frame score CSV beside the MP4 (`video.scores.csv`).
    pub scores_csv: Option<PathBuf>,
    /// The sidecar JSON beside the MP4 (`video.json`, [`record_meta`]).
    pub sidecar: Option<PathBuf>,
}

/// Recordings kept in the recordings directory; older ones are deleted.
pub const KEEP: usize = 5;
/// Free space a recording needs to start (a minute at the default bit rate
/// is about 30 MB).
pub const MIN_FREE_BYTES: u64 = 100 << 20;
/// Margin around the screen box, as a fraction of its size on each side.
const BOX_MARGIN: f32 = 0.05;
/// Largest analysis picture the recorder is asked for.
const ANALYSIS_MAX: (u32, u32) = (320, 240);
/// Screen width the event JPEGs scale each panel up to (at least).
const STILL_MIN_WIDTH: u32 = 480;
/// Analysis frames queued for the glitch finder before the reader waits.
const ANALYSIS_QUEUE: usize = 8;
/// Bit rate the preflight's size estimate assumes: above cvi-still's 4
/// Mbit/s default and the Pi's encode_params choices, so it errs on the
/// side of room.
const PREFLIGHT_BITRATE_BPS: u64 = 8_000_000;
/// MemAvailable a recording needs to start (the LicheeRV idles at about
/// 55-60 MB and bottoms near 29 MB under capture_debug, docs/lichee-memory.md).
const MIN_MEM_AVAILABLE: u64 = 12 << 20;
/// Every how many analysis frames the scene-motion check looks (a camera
/// that moves stays moved; this keeps its cost off the C906).
const SCENE_STEP: u32 = 4;
/// Fewest grid cells of scene around the screen, on every side, for the
/// scene-motion check to measure a shift.
const SCENE_MIN_RING: usize = 2;
/// Access units searched for the encoder's SPS before giving up.
const SPS_SEARCH_AUS: u32 = 64;
/// Events that get a contact sheet (the worst ones), to keep the reply small.
pub const SHEET_EVENTS: usize = 3;
/// Largest contact sheet, in bytes (well under
/// [`contact_sheet::DEFAULT_MAX_BYTES`]: three of them go into the reply).
pub const SHEET_MAX_BYTES: usize = 40 * 1024;
const _: () = assert!(SHEET_MAX_BYTES <= contact_sheet::DEFAULT_MAX_BYTES);
/// Version of the sidecar JSON this code writes.
const SIDECAR_VERSION: u32 = 1;
/// Columns of the score CSV after frame, t_ms and dropped_before: the
/// analysis picture's mean luma and its mean absolute difference from the
/// previous analysed frame, both in 8-bit levels. The glitch finder keeps
/// no per-frame scores of its own (its event scores are in report.json).
const SCORE_COLUMNS: [&str; 2] = ["mean_luma", "mean_abs_diff"];

/// Root under which [`record_caps::hw_encoder_present`] looks for the
/// encoder's device nodes: `/`, or `TAILVISION_HW_ROOT` (a fake tree, for
/// host tests with `TAILVISION_DT_MODEL`).
fn hw_root() -> PathBuf {
    std::env::var_os("TAILVISION_HW_ROOT")
        .filter(|v| !v.is_empty())
        .map_or_else(|| PathBuf::from("/"), PathBuf::from)
}

/// What a recorder is asked to do.
#[derive(Debug, Clone)]
pub(crate) struct Plan {
    pub seconds: f32,
    pub fps: Option<f32>,
    /// The recorder's fast mode, when used; `roi` and `analysis` then refer
    /// to its frame.
    pub fast: Option<FastMode>,
    /// Part of the recorder's frame to encode, as fractions (x, y, w, h).
    pub roi: Option<[f32; 4]>,
    /// Part of the recorder's frame to analyse, in its pixels (x, y, w, h).
    pub analysis: Option<[u32; 4]>,
    pub analysis_max: (u32, u32),
    pub full_exposure: bool,
    /// The saved camera lock's arguments.
    pub lock_args: Vec<String>,
    /// The user's --csi-args.
    pub extra_args: Vec<String>,
    /// When the recorder counts as hung and is stopped (None: never).
    pub limit: Option<Duration>,
    /// SIGTERM-to-SIGKILL grace.
    pub grace: Duration,
}

/// How a recorder run ended.
#[derive(Debug)]
pub(crate) struct RunEnd {
    /// The stream was read to its end (Ok) or was malformed / could not be
    /// stored (Err).
    pub stream: Result<()>,
    pub status: Option<std::process::ExitStatus>,
    pub stderr: String,
    pub timed_out: bool,
}

/// One board's recorder: [`cvi::Cvi`] or [`rpicam::Rpicam`].
pub(crate) trait Recorder {
    /// The program, for messages.
    fn name(&self) -> &str;
    /// The frame `Plan::roi` and `Plan::analysis` refer to, in pixels.
    fn frame(&self) -> (u32, u32);
    /// The faster mode (a crop of `frame`), when the recorder has one.
    fn fast_mode(&self) -> Option<FastMode> {
        None
    }
    /// Records, handing every event to `sink` in order; holds the camera.
    fn run(&self, plan: &Plan, sink: &mut dyn FnMut(RecEvent) -> Result<()>) -> Result<RunEnd>;
}

/// The recorder for the camera `shot` describes on this board, or why
/// there is none ([`record_caps::Unsupported::message`], verbatim).
fn select(shot: &ShotRequest) -> Result<Box<dyn Recorder>> {
    select_for(shot, crate::board::current(), &hw_root())
}

/// [`select`] for a given board, with the encoder's device nodes looked for
/// under `hw_root`.
pub(crate) fn select_for(
    shot: &ShotRequest,
    board: Board,
    hw_root: &Path,
) -> Result<Box<dyn Recorder>> {
    let still = crate::libcamera::still();
    let rpicam_vid = crate::rpicam_vid::program().ok();
    let tool_present = match board {
        Board::LicheeRvNano => still.ends_with("cvi-still") && runnable(still),
        Board::RaspberryPi => rpicam_vid.is_some(),
        Board::Other => false,
    };
    let route = record_caps::route_for_with(
        board,
        &shot.backend,
        tool_present,
        record_caps::hw_encoder_present(board, hw_root),
    )
    .map_err(|u| anyhow!(u.message()))?;
    Ok(match (route, rpicam_vid) {
        (Route::CviVenc, _) => Box::new(cvi::Cvi {
            program: still.to_string(),
        }),
        (Route::RpicamVid, Some(program)) => Box::new(rpicam::Rpicam::new(program)),
        (Route::RpicamVid, None) => bail!(record_caps::Unsupported::RpicamVidMissing.message()),
    })
}

/// `program` names an executable: a path, or a name on `PATH`.
fn runnable(program: &str) -> bool {
    if program.contains('/') {
        std::fs::metadata(program).is_ok_and(|m| {
            use std::os::unix::fs::PermissionsExt;
            m.is_file() && m.permissions().mode() & 0o111 != 0
        })
    } else {
        crate::libcamera::on_path(program)
    }
}

/// Once at start-up, before the camera is probed: stops recorder processes
/// a crashed tailvision left holding the camera (`cvi-still`, `rpicam-vid`
/// or `libcamera-vid` with `--codec`, the video mode's marker) and removes
/// partial files (`*.part`) of recordings that never finished, with the
/// recording directories they leave empty. Returns what it did, for the log.
pub fn startup_cleanup(dir: &Path) -> Vec<String> {
    let still = crate::libcamera::still();
    let still = still.rsplit('/').next().unwrap_or(still);
    let mut names = vec!["rpicam-vid", "libcamera-vid"];
    if still.ends_with("cvi-still") {
        names.push(still);
    }
    let orphans =
        record_cleanup::find_orphans(Path::new("/proc"), &names, "--codec", std::process::id());
    let mut done: Vec<String> = orphans
        .iter()
        .map(|o| {
            format!(
                "found orphaned recorder {} (pid {}, parent {}): {}",
                o.name,
                o.pid,
                o.ppid,
                o.cmdline.join(" ")
            )
        })
        .collect();
    done.extend(
        record_cleanup::kill(&orphans, crate::libcamera::term_grace())
            .iter()
            .map(record_cleanup::KillReport::message),
    );
    let mut removed = record_cleanup::remove_partials(dir, Duration::ZERO);
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = e.file_name();
        if !e.file_type().is_ok_and(|t| t.is_dir()) || !name.to_str().is_some_and(is_recording_id) {
            continue;
        }
        let parts = record_cleanup::remove_partials(&e.path(), Duration::ZERO);
        if !parts.is_empty() {
            // Only succeeds when nothing else is in it.
            let _ = std::fs::remove_dir(e.path());
        }
        removed.extend(parts);
    }
    done.extend(
        removed
            .iter()
            .map(|p| format!("removed partial recording file {}", p.display())),
    );
    done
}

/// Settings of [`record_with`] that tests change.
struct Opts {
    keep: usize,
    min_free: u64,
    /// Overrides [`crate::libcamera::stream_limit`] (Some(None): never).
    limit: Option<Option<Duration>>,
    grace: Duration,
}

impl Default for Opts {
    fn default() -> Self {
        Self {
            keep: KEEP,
            min_free: MIN_FREE_BYTES,
            limit: None,
            grace: crate::libcamera::term_grace(),
        }
    }
}

/// Blocking (run it on `spawn_blocking`): records `req.seconds()` seconds
/// into `<dir>/<id>/video.mp4` with `report.json` and `glitch-<n>.jpg`
/// beside it, keeping the newest [`KEEP`] recordings in `dir`.
pub fn record(req: &RecordRequest, cache: &CornerCache, dir: &Path) -> Result<Recording> {
    let recorder = select(&req.screen.shot)?;
    let located = (req.crop || req.analyse).then(|| pipeline::locate(&req.screen, cache));
    record_with(req, located, &*recorder, dir, &Opts::default())
}

/// [`record`] with the screen located, the recorder and the settings given.
fn record_with(
    req: &RecordRequest,
    located: Option<Result<Located>>,
    recorder: &dyn Recorder,
    dir: &Path,
    opts: &Opts,
) -> Result<Recording> {
    let seconds = req.seconds();
    std::fs::create_dir_all(dir).with_context(|| format!("create {}", dir.display()))?;
    prune(dir, opts.keep.saturating_sub(1));
    // Not RAM (tmpfs), room for the file, memory for the run.
    let expected = record_preflight::expected_bytes(PREFLIGHT_BITRATE_BPS, seconds.ceil() as u64)
        .max(opts.min_free);
    let pre = record_preflight::check(dir, expected, MIN_MEM_AVAILABLE).map_err(|e| anyhow!(e))?;

    let mut warnings: Vec<String> = pre.warning.into_iter().collect();
    let frame = recorder.frame();
    let screen_source = located
        .as_ref()
        .and_then(|l| l.as_ref().ok())
        .map(|l| l.source);
    let screen_quad = located
        .as_ref()
        .and_then(|l| l.as_ref().ok())
        .map(|l| l.corners.0.map(|(x, y)| [x, y]));
    let located_box = match located {
        None => None,
        Some(Ok(l)) => Some(Ok(screen_box(&l, frame))),
        Some(Err(e)) if req.crop => return Err(e.context("crop: locate the screen")),
        Some(Err(e)) => Some(Err(e)),
    };
    let fps = req.fps.filter(|f| f.is_finite() && *f > 0.0);
    let (fast, mode_note) = choose_mode(
        req.mode,
        fps,
        recorder.fast_mode(),
        located_box.as_ref().and_then(|b| b.as_ref().ok()).copied(),
    );
    // The chosen mode's frame; the box moves with its origin.
    let (frame, origin) = fast.map_or((frame, (0, 0)), |f| (f.frame, f.origin));
    // No fps given: the fastest the chosen mode delivers (the recorder with
    // one mode picks its own maximum), so a one-frame glitch is not missed.
    let fps = fps.or_else(|| match (fast, recorder.fast_mode()) {
        (Some(f), _) => Some(f.max_fps),
        (None, Some(f)) => Some(f.full_max_fps),
        _ => None,
    });
    let screen_box = match located_box {
        None => None,
        Some(Ok([x, y, w, h])) => Some([x - origin.0, y - origin.1, w, h]),
        Some(Err(e)) => {
            warnings.push(format!(
                "screen not found ({e:#}); the whole frame was analysed"
            ));
            Some([0, 0, frame.0, frame.1])
        }
    };
    let roi = screen_box.filter(|_| req.crop).map(|[x, y, w, h]| {
        [
            x as f32 / frame.0 as f32,
            y as f32 / frame.1 as f32,
            w as f32 / frame.0 as f32,
            h as f32 / frame.1 as f32,
        ]
    });
    let analysis = screen_box.filter(|_| req.analyse);
    // The screen inside the analysis picture (the box less its margin), as
    // fractions, for the scene-motion check; None when the screen was not
    // located (then the whole frame is analysed and nothing is checked).
    let scene_region = scene_region(screen_source.is_some(), analysis.is_some());
    let mut saved_lock = None;
    let (lock_args, extra_args) = match &req.screen.shot.backend {
        Backend::Csi {
            lock, extra_args, ..
        } => {
            let lock = lock.clone().unwrap_or_default();
            saved_lock = Some(lock.clone());
            // Full-frame exposure sets the shutter itself and lets auto
            // exposure work with the gain; a locked shutter or gain would
            // fight it. Focus and white balance stay locked.
            let lock = if req.full_exposure {
                crate::libcamera::CameraLock {
                    shutter_us: None,
                    gain: None,
                    ..lock
                }
            } else {
                lock
            };
            (lock.args(), extra_args.clone())
        }
        Backend::V4l2 => (Vec::new(), Vec::new()),
    };
    let plan = Plan {
        seconds,
        fps,
        fast,
        roi,
        analysis,
        analysis_max: ANALYSIS_MAX,
        full_exposure: req.full_exposure,
        lock_args,
        extra_args,
        limit: opts
            .limit
            .unwrap_or_else(|| crate::libcamera::stream_limit(Duration::from_secs_f32(seconds))),
        grace: opts.grace,
    };

    let (id, rec_dir) = new_recording_dir(dir)?;
    let mut guard = RemoveOnDrop(Some(rec_dir.clone()));
    let part = rec_dir.join("video.mp4.part");
    let mut mp4 = Some(Mp4Writer::create(&part)?);

    // The glitch finder runs on its own thread, behind a short queue, so
    // reading the pipe (and the encoder's frames) never waits for it long.
    // The same thread streams the per-frame score CSV and runs the
    // scene-motion check on every SCENE_STEP-th frame.
    let (tx, rx) = std::sync::mpsc::sync_channel::<(u32, u64, u32, u32, Vec<u8>)>(ANALYSIS_QUEUE);
    let mut csv_note = None;
    let csv = match plan.analysis {
        None => None,
        Some(_) => match ScoreCsvWriter::create(
            &score_csv::csv_path(&rec_dir.join("video.mp4")),
            &SCORE_COLUMNS,
        ) {
            Ok(w) => Some(w),
            Err(e) => {
                csv_note = Some(format!("no score CSV: {e:#}"));
                None
            }
        },
    };
    let finder = plan.analysis.map(|_| {
        std::thread::spawn(move || {
            let mut a = Analysis::new(csv, scene_region);
            for (seq, pts, w, h, luma) in rx {
                a.push(seq, pts, w, h, luma);
            }
            a.finish()
        })
    });
    let mut tx = finder.as_ref().map(|_| tx);
    let mut sps: Option<h264_sps::Sps> = None;
    let mut sps_tries = 0u32;

    let mut info = Value::Null;
    let mut end = Value::Null;
    let run = recorder.run(&plan, &mut |ev| {
        match ev {
            RecEvent::Info(v) => info = v,
            RecEvent::End(v) => end = v,
            RecEvent::AccessUnit { pts_us, data, .. } => {
                if sps.is_none() && sps_tries < SPS_SEARCH_AUS {
                    sps_tries += 1;
                    sps = h264_sps::find_sps(&data).ok();
                }
                if let Some(w) = mp4.as_mut() {
                    w.write_access_unit(&data, pts_us)
                        .context("write the MP4 (disk full?)")?;
                }
            }
            RecEvent::Analysis {
                seq,
                pts_us,
                width,
                height,
                luma,
            } => {
                if let Some(t) = &tx
                    && t.send((seq, pts_us, width, height, luma)).is_err()
                {
                    tx = None;
                }
            }
        }
        Ok(())
    });
    drop(tx);
    let done = finder.and_then(|f| f.join().ok());
    let run = run?;
    let (mut report, csv, csv_error, scene, frames) = match done {
        Some(d) => (d.report, d.csv, d.csv_error, d.scene, Some(d.frames)),
        None => (None, None, None, None, None),
    };
    // Worst first: every list made from the events (stills, sheets, the
    // reply, report.json, the sidecar) follows this order.
    if let Some(r) = report.as_mut() {
        r.events.sort_by(|a, b| b.score.total_cmp(&a.score));
    }

    let last_err = run
        .stderr
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("")
        .trim()
        .to_string();
    let program = recorder.name();
    if let Err(e) = run.stream {
        return Err(e.context(format!(
            "{program} recording failed{}",
            if last_err.is_empty() {
                String::new()
            } else {
                format!(" (its last message: {last_err})")
            }
        )));
    }
    let r_mp4 = match mp4.take().expect("writer").finish() {
        Ok(i) => i,
        Err(e) => {
            let why = if run.timed_out {
                "hung and was killed".to_string()
            } else {
                match run.status {
                    Some(s) if s.success() => "exited without a frame".to_string(),
                    Some(s) => format!("failed ({s})"),
                    None => "ended".to_string(),
                }
            };
            return Err(anyhow!(
                "no video recorded: {program} {why}{}: {e:#}; the camera is free again",
                if last_err.is_empty() {
                    String::new()
                } else {
                    format!(": {last_err}")
                }
            ));
        }
    };
    std::fs::rename(&part, rec_dir.join("video.mp4")).context("rename the MP4")?;

    // Things the recorder itself reports (the rpicam-vid route's fallbacks
    // and estimates), in its info and end records.
    for v in [&info, &end] {
        if let Some(a) = v.get("warnings").and_then(Value::as_array) {
            warnings.extend(a.iter().filter_map(Value::as_str).map(String::from));
        }
    }
    if run.timed_out {
        warnings.push(format!(
            "{program} did not stop by itself and was stopped after {:.0} s",
            plan.limit.unwrap_or_default().as_secs_f32()
        ));
    }
    if run.status.is_some_and(|s| !s.success()) {
        warnings.push(format!(
            "{program} exited with {}{}",
            run.status.expect("checked"),
            if last_err.is_empty() {
                String::new()
            } else {
                format!(": {last_err}")
            }
        ));
    }
    if end.is_null() {
        warnings.push(format!(
            "{program} sent no end record: the recording may be incomplete"
        ));
    }
    if plan.analysis.is_some() && report.is_none() {
        warnings.push(format!(
            "{program} sent no analysis frames: no glitch report"
        ));
    }

    // The full-frame exposure plan for the mode as it ran: its warnings
    // (darker / overexposed image, impossible rate) go to the reply. The
    // reference brightness is the saved camera lock's shutter and gain
    // when there are both (what stills use), else what the recorder says
    // the sensor had at the first frame.
    let num = |v: &Value, k: &str| v.get(k).and_then(Value::as_f64);
    let exposure = match (plan.full_exposure, num(&info, "fps")) {
        (true, Some(fps)) => {
            let margin = num(&info, "exposure_margin_us").unwrap_or(0.0).max(0.0) as u32;
            let (exp, gain) = match saved_lock.as_ref().map(|l| (l.shutter_us, l.gain)) {
                Some((Some(s), Some(g))) => (s, g),
                _ => (
                    num(&info, "exposure_us").unwrap_or(0.0).max(0.0) as u32,
                    num(&info, "gain").unwrap_or(0.0) as f32,
                ),
            };
            let p = exposure_plan::full_frame(fps as f32, margin, exp, gain);
            warnings.extend(p.warnings.iter().map(|w| format!("exposure: {w}")));
            Some(p)
        }
        _ => None,
    };

    // What the encoder really wrote against what the mode claims.
    match &sps {
        Some(sps) => {
            let level = match info.get("level") {
                Some(Value::String(l)) => l
                    .parse::<f64>()
                    .ok()
                    .map(|l| (l * 10.0).round() as u8),
                Some(v) => v.as_u64().and_then(|l| u8::try_from(l).ok()),
                None => None,
            };
            let claim = h264_sps::ModeClaim {
                w: num(&info, "width").map_or(r_mp4.width, |v| v as u32),
                h: num(&info, "height").map_or(r_mp4.height, |v| v as u32),
                fps: num(&info, "fps").unwrap_or(f64::from(r_mp4.avg_fps)),
                // Not claimed (cvi-still names no level): the stream's own.
                level_idc: level.unwrap_or(sps.level_idc),
                // rpicam-vid and the Pi's V4L2 encoder are asked for High;
                // cvi-still claims no profile.
                profile_idc: (info.get("backend").and_then(Value::as_str) == Some("rpicam-vid"))
                    .then_some(100),
            };
            warnings.extend(
                h264_sps::mismatches(sps, &claim)
                    .into_iter()
                    .map(|m| format!("encoder stream differs from the mode: {m}")),
            );
            warnings.extend(
                h264_sps::notes(sps, &claim)
                    .into_iter()
                    .map(|n| format!("encoder stream: {n}")),
            );
        }
        None => warnings.push(format!(
            "no H.264 sequence parameter set found in the first {SPS_SEARCH_AUS} access units: size, level and fps of the stream unverified"
        )),
    }

    // A camera or scene that moved and stayed moved: the analysis box may
    // no longer cover the screen. A shift that returned is a glitch frame
    // and is left to the glitch events.
    if let Some(w) = scene.as_ref().and_then(scene_warning) {
        warnings.push(w);
    }

    let mut scores_csv = None;
    if let Some(n) = csv_note.or(csv_error) {
        warnings.push(n);
    }
    if let Some(w) = csv {
        if report.is_some() {
            match w.finish() {
                Ok(p) => scores_csv = Some(p),
                Err(e) => warnings.push(format!("no score CSV: {e:#}")),
            }
        } else {
            drop(w);
            let _ = std::fs::remove_file(rec_dir.join("video.scores.csv.part"));
        }
    }

    let mut stills = Vec::new();
    if let Some(r) = &report {
        for (i, e) in r.events.iter().enumerate() {
            let path = rec_dir.join(format!("glitch-{}.jpg", i + 1));
            std::fs::write(&path, event_jpeg(&e.stills)?)
                .with_context(|| format!("write {}", path.display()))?;
            stills.push(path);
        }
    }

    // Contact sheets of the worst events from the kept analysis pictures.
    let fps = report
        .as_ref()
        .map(|g| f64::from(g.measured_fps))
        .filter(|f| *f > 0.0)
        .or_else(|| info.get("fps").and_then(Value::as_f64))
        .unwrap_or(0.0);
    let (sheets, sheet_notes) = match (&report, &frames) {
        (Some(g), Some(k)) => write_sheets(&rec_dir, g, k, fps),
        (Some(_), None) => (Vec::new(), Vec::new()),
        (None, _) if plan.analysis.is_some() => (
            Vec::new(),
            vec![format!(
                "event stills: none: {program} handed over no analysis frames, so there are no frames to make stills from"
            )],
        ),
        (None, _) => (Vec::new(), Vec::new()),
    };
    drop(frames);
    let events = report.as_ref().map_or_else(Vec::new, |g| {
        reply_events(g, plan.analysis, &id, &stills, &sheets)
    });

    // The sidecar JSON beside the MP4.
    let video = rec_dir.join("video.mp4");
    let sidecar_file = record_meta::sidecar_path(&video);
    let meta = sidecar(
        &SidecarInput {
            id: &id,
            mp4: &r_mp4,
            info: &info,
            end: &end,
            report: report.as_ref(),
            events: &events,
            plan: &plan,
            crop: req.crop,
            screen_quad,
        },
        &warnings,
    );
    let sidecar = match meta.write_atomic(&sidecar_file) {
        Ok(()) => Some(sidecar_file),
        Err(e) => {
            warnings.push(format!("no sidecar {}: {e}", sidecar_file.display()));
            None
        }
    };

    let rec = Recording {
        id,
        dir: rec_dir.clone(),
        mp4: r_mp4,
        info,
        end,
        report,
        stills,
        events,
        sheets,
        sheet_notes,
        analysis: plan.analysis,
        screen_source,
        mode_note,
        warnings,
        exposure_plan: exposure.as_ref().map(exposure_plan::describe),
        scores_csv,
        sidecar,
    };
    let mut rj = report_json(&rec, &plan);
    rj["scene_motion"] = match &scene {
        Some(Ok((s, _))) => json!({
            "checked_frames": s.frames,
            "every_nth_frame": SCENE_STEP,
            "moved_frames": s.moved_frames,
            "first_moved_check": s.first_moved,
            "returned": s.returned,
            "max_shift_px": s.max_shift,
            "describe": s.describe(),
        }),
        Some(Err(e)) => json!({ "not_checked": e }),
        None => json!({ "not_checked": "no analysis, or the screen was not located" }),
    };
    let json = serde_json::to_vec_pretty(&rj).context("report JSON")?;
    std::fs::write(rec_dir.join("report.json"), json).context("write report.json")?;
    guard.0 = None;
    prune(dir, opts.keep);
    tracing::info!(
        id = %rec.id,
        frames = rec.mp4.frames,
        bytes = rec.mp4.bytes,
        events = rec.report.as_ref().map_or(0, |r| r.events.len()),
        "recorded"
    );
    Ok(rec)
}

/// Deletes the directory unless disarmed (a failed recording leaves nothing).
struct RemoveOnDrop(Option<PathBuf>);

impl Drop for RemoveOnDrop {
    fn drop(&mut self) {
        if let Some(d) = &self.0 {
            let _ = std::fs::remove_dir_all(d);
        }
    }
}

/// The screen inside the analysis picture (the located box less its
/// [`BOX_MARGIN`]), as `[x, y, w, h]` fractions. `None` unless the screen was
/// located and the recording is analysed.
fn scene_region(screen_located: bool, analysing: bool) -> Option<[f32; 4]> {
    if !(screen_located && analysing) {
        return None;
    }
    let m = BOX_MARGIN / (1.0 + 2.0 * BOX_MARGIN);
    Some([m, m, 1.0 - 2.0 * m, 1.0 - 2.0 * m])
}

/// What the analysis thread found.
struct AnalysisDone {
    report: Option<glitch::Report>,
    csv: Option<ScoreCsvWriter>,
    csv_error: Option<String>,
    /// The scene-motion summary and, per checked frame, its (seq, seconds
    /// since the first frame); Err: why it could not run; None: not run.
    scene: Option<SceneResult>,
    /// The analysis pictures around the candidate events.
    frames: FrameKeep,
}

/// The scene-motion summary with, per checked frame, its (seq, seconds
/// since the first frame); Err: why the check could not run.
type SceneResult = std::result::Result<(scene_motion::Summary, Vec<(u32, f64)>), String>;

/// The warning for a camera or scene that moved and stayed moved (frame
/// numbers mapped back from the checked frames); None for no move or a
/// shift that returned.
fn scene_warning(scene: &SceneResult) -> Option<String> {
    let (sum, seqs) = scene.as_ref().ok()?;
    let i = sum.first_moved.filter(|_| !sum.returned)?;
    let at = seqs.get(i).copied();
    Some(format!(
        "camera or scene moved{} and stayed moved ({} of {} checked frames, max {} px of the analysis picture): the analysis box may no longer cover the screen, so later events can be the move itself; keep the camera still and record again without reuse_detection",
        at.map_or(String::new(), |(seq, t)| format!(
            " at frame {seq} ({t:.2} s)"
        )),
        sum.moved_frames,
        sum.frames,
        sum.max_shift
    ))
}

/// The analysis thread's state: glitch finder, score CSV, scene motion.
struct Analysis {
    finder: glitch::Finder,
    csv: Option<ScoreCsvWriter>,
    csv_error: Option<String>,
    scene: Option<std::result::Result<(SceneMotion, u32, u32), String>>,
    /// The screen inside the analysis picture, as fractions (x, y, w, h).
    scene_region: Option<[f32; 4]>,
    scene_seqs: Vec<(u32, f64)>,
    /// Checked frames after the first whose shift could be measured (enough
    /// textured scene around the screen); 0: the check saw nothing.
    scene_measured: u32,
    prev: Vec<u8>,
    first_pts: Option<u64>,
    last_seq: Option<u32>,
    n: u32,
    frames: FrameKeep,
}

impl Analysis {
    fn new(csv: Option<ScoreCsvWriter>, scene_region: Option<[f32; 4]>) -> Self {
        Analysis {
            finder: glitch::Finder::new(glitch::Config::default()),
            csv,
            csv_error: None,
            scene: None,
            scene_region,
            scene_seqs: Vec::new(),
            scene_measured: 0,
            prev: Vec::new(),
            first_pts: None,
            last_seq: None,
            n: 0,
            frames: FrameKeep::new(),
        }
    }

    fn push(&mut self, seq: u32, pts: u64, w: u32, h: u32, mut data: Vec<u8>) {
        self.finder.push(seq, pts, w, h, &data);
        let len = w as usize * h as usize;
        data.truncate(len);
        let luma = &data[..];
        let first = *self.first_pts.get_or_insert(pts);
        let t_ms = pts.saturating_sub(first) as f64 / 1000.0;
        let dropped = self.last_seq.map_or(0, |l| {
            let d = seq.wrapping_sub(l);
            if d > 1 && d < 1 << 31 { d - 1 } else { 0 }
        });
        self.last_seq = Some(seq);
        if let Some(c) = self.csv.as_mut() {
            let n = luma.len().max(1) as f64;
            let mean = luma.iter().map(|&v| u64::from(v)).sum::<u64>() as f64 / n;
            let diff = if self.prev.len() == luma.len() {
                luma.iter()
                    .zip(&self.prev)
                    .map(|(&a, &b)| u64::from(a.abs_diff(b)))
                    .sum::<u64>() as f64
                    / n
            } else {
                0.0
            };
            if let Err(e) = c.row(seq, t_ms, dropped, &[mean as f32, diff as f32], None) {
                self.csv_error = Some(format!("score CSV stopped: {e:#}"));
                self.csv = None;
            }
            self.prev.clear();
            self.prev.extend_from_slice(luma);
        }
        let frame_ok = data.len() == len && len > 0;
        if self.n.is_multiple_of(SCENE_STEP)
            && let Some(region) = self.scene_region
        {
            let scene = self.scene.get_or_insert_with(|| {
                let r = scene_motion::Region {
                    x: (region[0] * w as f32) as usize,
                    y: (region[1] * h as f32) as usize,
                    w: (region[2] * w as f32) as usize,
                    h: (region[3] * h as f32) as usize,
                };
                let m = SceneMotion::new(w as usize, h as usize, Some(r))?;
                // Grid cells of scene around the screen on its thinnest
                // side, less the one the check grows the screen by.
                let side = [r.x, r.y, (w as usize).saturating_sub(r.x + r.w), (h as usize).saturating_sub(r.y + r.h)];
                let ring = (side.into_iter().min().unwrap_or(0) / m.scale()).saturating_sub(1);
                if ring < SCENE_MIN_RING {
                    return Err(format!(
                        "too little scene around the screen in the analysis picture to tell a camera move: {ring} grid cell(s) of {} px on the thinnest side, at least {SCENE_MIN_RING} needed (the analysis box's margin is {:.0} % of the screen)",
                        m.scale(),
                        BOX_MARGIN * 100.0
                    ));
                }
                Ok((m, w, h))
            });
            if let Ok((m, sw, sh)) = scene {
                if (*sw, *sh) != (w, h) {
                    *scene = Err(format!(
                        "the analysis picture changed size ({sw}x{sh} to {w}x{h})"
                    ));
                } else {
                    match m.push(luma) {
                        Ok(e) => {
                            if e.frame > 0 && e.confidence > 0.0 {
                                self.scene_measured += 1;
                            }
                            self.scene_seqs.push((seq, t_ms / 1000.0));
                        }
                        Err(e) => *scene = Err(e),
                    }
                }
            }
        }
        self.n += 1;
        if frame_ok {
            self.frames.push(seq, Frame::Luma { data, w, h });
        }
    }

    fn finish(self) -> AnalysisDone {
        AnalysisDone {
            report: (self.n > 0).then(|| self.finder.finish()),
            frames: self.frames,
            csv: self.csv,
            csv_error: self.csv_error,
            scene: self.scene.map(|s| {
                s.and_then(|(m, _, _)| {
                    let sum = m.summary();
                    if sum.frames > 1 && self.scene_measured == 0 {
                        Err("the scene around the screen is too flat to measure a shift, so a camera move could not be told".to_string())
                    } else {
                        Ok((sum, self.scene_seqs))
                    }
                })
            }),
        }
    }
}

/// What [`sidecar`] is made of.
struct SidecarInput<'a> {
    id: &'a str,
    mp4: &'a Mp4Info,
    info: &'a Value,
    end: &'a Value,
    report: Option<&'a glitch::Report>,
    /// The reply's events, in the report's order.
    events: &'a [record_report::Event],
    plan: &'a Plan,
    crop: bool,
    screen_quad: Option<[[f32; 2]; 4]>,
}

/// The [`RecordMeta`] of a finished recording; `warnings` become its notes.
fn sidecar(r: &SidecarInput, warnings: &[String]) -> RecordMeta {
    let num = |v: &Value, k: &str| v.get(k).and_then(Value::as_f64);
    let id = r.id;
    // The id is YYYYMMDD-HHMMSS-mmm (UTC).
    let started_utc = if id.len() >= 19 {
        format!(
            "{}-{}-{}T{}:{}:{}.{}Z",
            &id[0..4],
            &id[4..6],
            &id[6..8],
            &id[9..11],
            &id[11..13],
            &id[13..15],
            &id[16..19]
        )
    } else {
        id.to_string()
    };
    let sensor_mode = r
        .info
        .get("mode")
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| {
            format!(
                "{}x{}",
                num(r.info, "width").unwrap_or(f64::from(r.mp4.width)),
                num(r.info, "height").unwrap_or(f64::from(r.mp4.height))
            )
        });
    let mut notes = warnings.to_vec();
    let events = r.report.map_or_else(Vec::new, |g| {
        g.events
            .iter()
            .enumerate()
            .map(|(i, e)| {
                let re = r.events.get(i);
                record_meta::EventMeta {
                    frame: e.seq,
                    t_s: e.t_s,
                    score: e.score,
                    kind: e.kind.as_str().to_string(),
                    frames_long: e.classification.frames,
                    area: re.and_then(|re| re.area_box),
                    // The names only: the reply's stills are `<id>/<name>`.
                    stills: re.map_or_else(Vec::new, |re| {
                        re.stills
                            .iter()
                            .filter_map(|s| s.rsplit('/').next())
                            .map(str::to_string)
                            .collect()
                    }),
                }
            })
            .collect()
    });
    let baseline = r.report.map(|g| {
        notes.push(
            "baseline p99: the glitch finder keeps median, p95 and max only; p99 holds the max"
                .to_string(),
        );
        record_meta::Baseline {
            p50: g.baseline.median,
            p95: g.baseline.p95,
            p99: g.baseline.max,
            max: g.baseline.max,
        }
    });
    RecordMeta {
        version: SIDECAR_VERSION,
        started_utc,
        board: format!("{:?}", crate::board::current()),
        sensor_mode,
        width: r.mp4.width,
        height: r.mp4.height,
        fps_requested: r.plan.fps,
        fps_nominal: num(r.info, "fps").unwrap_or(0.0) as f32,
        fps_measured: r.report.map_or(r.mp4.avg_fps, |g| g.measured_fps),
        frames: r.mp4.frames,
        dropped: num(r.end, "dropped").map_or(0, |d| d.max(0.0) as u32),
        duration_s: r.mp4.duration_us as f32 / 1e6,
        exposure_us: num(r.info, "exposure_us").map(|e| e.max(0.0) as u32),
        region: r.plan.analysis,
        screen_quad: r.screen_quad,
        crop: r.crop,
        mp4: "video.mp4".to_string(),
        events,
        baseline,
        period: None,
        notes,
    }
}

/// The reply's kind for a classification.
fn reply_kind(c: glitch::Class) -> record_report::EventKind {
    use glitch::Class;
    use record_report::EventKind as K;
    match c {
        Class::Dip => K::Dip,
        Class::Rise => K::Rise,
        Class::Black => K::Black,
        Class::Blank => K::Blank,
        Class::Band => K::Band,
        Class::Tear => K::Tear,
        Class::Shift => K::Shift,
        Class::Local => K::Local,
        Class::Other => K::Other,
        Class::Banding => K::Banding,
        Class::Animation => K::Animation,
    }
}

/// The part of the screen `e` affects ([`event_area`] on the glitch frame
/// against the mean of the frames before and after it): the box in pixels
/// of the recorder's frame, counted from the analysed box's top-left
/// corner, and the affected fraction. Falls back to the classification's
/// box when the grid finds no affected cell.
fn event_box(e: &glitch::Event, analysis: Option<[u32; 4]>) -> (Option<[u32; 4]>, f64) {
    let [b, g, a] = &e.stills;
    let (w, h) = g.dimensions();
    let c = &e.classification;
    let (sx, sy) = match analysis {
        Some([_, _, aw, ah]) if w > 0 && h > 0 => (aw as f32 / w as f32, ah as f32 / h as f32),
        _ => (1.0, 1.0),
    };
    let scale = |x: u32, y: u32, bw: u32, bh: u32| {
        [
            (x as f32 * sx).round() as u32,
            (y as f32 * sy).round() as u32,
            ((bw as f32 * sx).round() as u32).max(1),
            ((bh as f32 * sy).round() as u32).max(1),
        ]
    };
    let fallback = || {
        let bb = c.bbox;
        let r = (bb.w > 0 && bb.h > 0).then(|| scale(bb.x, bb.y, bb.w, bb.h));
        (r, f64::from(c.area))
    };
    if w == 0 || h == 0 || b.dimensions() != (w, h) || a.dimensions() != (w, h) {
        return fallback();
    }
    let reference: Vec<u8> = b
        .as_raw()
        .iter()
        .zip(a.as_raw())
        .map(|(&x, &y)| u8::try_from((u16::from(x) + u16::from(y)).div_ceil(2)).unwrap_or(255))
        .collect();
    let area = event_area::analyze(w as usize, h as usize, g.as_raw(), &reference);
    match area.bbox {
        Some(r) if r.x1 > r.x0 && r.y1 > r.y0 => (
            Some(scale(
                r.x0 as u32,
                r.y0 as u32,
                (r.x1 - r.x0) as u32,
                (r.y1 - r.y0) as u32,
            )),
            f64::from(area.affected_fraction),
        ),
        _ => fallback(),
    }
}

/// The report's events as the reply lists them (same order), with the
/// stills as `<id>/<file>` (contact sheet first, then glitch-N.jpg).
fn reply_events(
    g: &glitch::Report,
    analysis: Option<[u32; 4]>,
    id: &str,
    stills: &[PathBuf],
    sheets: &[(usize, PathBuf)],
) -> Vec<record_report::Event> {
    let name = |p: &PathBuf| {
        p.file_name()
            .map(|n| format!("{id}/{}", n.to_string_lossy()))
    };
    g.events
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let (area_box, fraction) = event_box(e, analysis);
            let mut files: Vec<String> = sheets
                .iter()
                .filter(|(j, _)| *j == i)
                .filter_map(|(_, p)| name(p))
                .collect();
            files.extend(stills.get(i).and_then(name));
            record_report::Event {
                frame: e.seq,
                t_s: f64::from(e.t_s),
                score: f64::from(e.score),
                frames: e.classification.frames,
                kind: reply_kind(e.classification.class),
                area_fraction: Some(fraction),
                area_box,
                stills: files,
            }
        })
        .collect()
}

/// The frames a sheet of `e` shows: the frame before, the frames the event
/// lasts (one for a lasting change) and the frame after, at most
/// [`contact_sheet::MAX_TILES`]: (first, count).
fn sheet_frames(e: &glitch::Event) -> (u32, usize) {
    let run = e.classification.frames.max(1) as usize;
    (
        e.seq.saturating_sub(1),
        (run + 2).min(contact_sheet::MAX_TILES),
    )
}

/// Writes `sheet-N.jpg` for the top [`SHEET_EVENTS`] events of `g` (N as in
/// the event list) from the kept analysis pictures; returns the sheets
/// written and, per event without one, why.
fn write_sheets(
    dir: &Path,
    g: &glitch::Report,
    frames: &FrameKeep,
    fps: f64,
) -> (Vec<(usize, PathBuf)>, Vec<String>) {
    let mut sheets = Vec::new();
    let mut notes = Vec::new();
    let Some((first, last)) = frames.span() else {
        return (sheets, notes);
    };
    let total = (last.saturating_sub(first) as usize) + 1;
    let get =
        |i: usize| -> Option<Frame> { u32::try_from(i).ok().and_then(|i| frames.get(i)).cloned() };
    for (i, e) in g.events.iter().enumerate().take(SHEET_EVENTS) {
        let (start, n) = sheet_frames(e);
        let region = match frames.get(e.seq) {
            Some(Frame::Luma { w, h, .. } | Frame::Nv { w, h, .. }) => Rect {
                x: 0,
                y: 0,
                w: *w,
                h: *h,
            },
            None => {
                notes.push(format!(
                    "event {} (frame {}): no contact sheet: its frames were not kept (only the frames around the largest frame-to-frame steps are kept while recording); glitch-{}.jpg shows it",
                    i + 1,
                    e.seq,
                    i + 1
                ));
                continue;
            }
        };
        let sheet = event_sheet::sheet_numbered(
            &get,
            first as usize,
            total,
            start as usize + n / 2,
            region,
            n,
            fps,
            SHEET_MAX_BYTES,
        );
        let path = dir.join(format!("sheet-{}.jpg", i + 1));
        match sheet.and_then(|j| std::fs::write(&path, j).map_err(|e| e.to_string())) {
            Ok(()) => sheets.push((i, path)),
            Err(why) => notes.push(format!(
                "event {} (frame {}): no contact sheet: {why}; glitch-{}.jpg shows it",
                i + 1,
                e.seq,
                i + 1
            )),
        }
    }
    let (n, bytes) = frames.kept();
    tracing::debug!(kept = n, bytes, sheets = sheets.len(), "event sheets");
    (sheets, notes)
}

/// The reply's [`RecordReport`]: the video facts, and the glitch report's
/// events (already worst first) with their frames, boxes and stills.
pub fn reply_report(r: &Recording) -> RecordReport {
    let num = |v: &Value, k: &str| v.get(k).and_then(Value::as_f64);
    let m = &r.mp4;
    let video = record_report::VideoFacts {
        url: format!("{}/video.mp4", r.id),
        codec: "h264".to_string(),
        width: m.width,
        height: m.height,
        fps_requested: num(&r.info, "requested_fps"),
        fps_actual: r
            .report
            .as_ref()
            .map_or(f64::from(m.avg_fps), |g| f64::from(g.measured_fps)),
        duration_s: m.duration_us as f64 / 1e6,
        frames: m.frames,
        dropped: num(&r.end, "dropped").map_or(0, |d| d.max(0.0) as u32),
        sensor_mode: r.info.get("mode").and_then(Value::as_str).map(String::from),
        exposure_ms: num(&r.info, "exposure_us").map(|e| e / 1000.0),
        frame_interval_ms: num(&r.info, "frame_period_us").map(|p| p / 1000.0),
    };
    let analysis = r.report.as_ref().map(|g| record_report::AnalysisFacts {
        region: r.analysis.map_or_else(
            || "whole frame".to_string(),
            |[x, y, w, h]| format!("box {x},{y} {w}x{h}"),
        ),
        baseline_p50: f64::from(g.baseline.median),
        baseline_p95: f64::from(g.baseline.p95),
        events: r.events.clone(),
    });
    RecordReport {
        video,
        analysis,
        period: None,
        notes: r.sheet_notes.clone(),
    }
}

/// The box around the screen in the recorder's `frame`, in its pixels:
/// the corners (and points along the edges, which a lens bends) mapped back
/// to camera pixels, scaled from the still's size to `frame`, with
/// [`BOX_MARGIN`] around them, clamped, and on even pixels.
fn screen_box(l: &Located, frame: (u32, u32)) -> [u32; 4] {
    let (fw, fh) = (frame.0 as f32, frame.1 as f32);
    let sx = fw / l.frame_size.0.max(1) as f32;
    let sy = fh / l.frame_size.1.max(1) as f32;
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    let c = l.corners.0;
    for i in 0..4 {
        let (a, b) = (c[i], c[(i + 1) % 4]);
        for k in 0..8 {
            let t = k as f32 / 8.0;
            let p = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            let p = l.lens.as_ref().map_or(p, |lens| lens.distort(p));
            if p.0.is_finite() && p.1.is_finite() {
                x0 = x0.min(p.0 * sx);
                y0 = y0.min(p.1 * sy);
                x1 = x1.max(p.0 * sx);
                y1 = y1.max(p.1 * sy);
            }
        }
    }
    if x0 > x1 || y0 > y1 {
        return [0, 0, frame.0, frame.1];
    }
    let (mx, my) = ((x1 - x0) * BOX_MARGIN, (y1 - y0) * BOX_MARGIN);
    let even = |v: f32, max: f32| ((v.clamp(0.0, max) / 2.0).floor() * 2.0) as u32;
    let (bx0, by0) = (even(x0 - mx, fw), even(y0 - my, fh));
    let (bx1, by1) = (even(x1 + mx + 1.0, fw), even(y1 + my + 1.0, fh));
    // At least 32x32 (the recorder's smallest analysis picture), inside the frame.
    let w = (bx1.saturating_sub(bx0)).max(32).min(frame.0);
    let h = (by1.saturating_sub(by0)).max(32).min(frame.1);
    [bx0.min(frame.0 - w), by0.min(frame.1 - h), w, h]
}

/// A new, empty `<dir>/<id>`.
fn new_recording_dir(dir: &Path) -> Result<(String, PathBuf)> {
    let base = recording_id(SystemTime::now());
    for n in 0..100 {
        let id = if n == 0 {
            base.clone()
        } else {
            format!("{base}-{n}")
        };
        let p = dir.join(&id);
        match std::fs::create_dir(&p) {
            Ok(()) => return Ok((id, p)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e).with_context(|| format!("create {}", p.display())),
        }
    }
    bail!("no free recording name in {}", dir.display())
}

/// `YYYYMMDD-HHMMSS-mmm` in UTC: sorts by time, digits and dashes only.
fn recording_id(t: SystemTime) -> String {
    let d = t.duration_since(UNIX_EPOCH).unwrap_or_default();
    let secs = d.as_secs();
    let (days, rem) = (secs / 86_400, secs % 86_400);
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}{month:02}{day:02}-{:02}{:02}{:02}-{:03}",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60,
        d.subsec_millis()
    )
}

/// Whether `name` is a recording directory's name ([`recording_id`],
/// possibly with a `-N` suffix).
pub(crate) fn is_recording_id(name: &str) -> bool {
    let b = name.as_bytes();
    b.len() >= 19
        && b[..19].iter().enumerate().all(|(i, c)| match i {
            8 | 15 => *c == b'-',
            _ => c.is_ascii_digit(),
        })
        && (b.len() == 19
            || (b[19] == b'-' && b.len() > 20 && b[20..].iter().all(u8::is_ascii_digit)))
}

/// Deletes all but the newest `keep` recordings in `dir` (nothing else).
fn prune(dir: &Path, keep: usize) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut ids: Vec<String> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| is_recording_id(n))
        .collect();
    // Same timestamp: "-N" suffixes are newer; compare (time, suffix number).
    ids.sort_by_key(|n| {
        let suffix = n.get(20..).and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
        (n[..19].to_string(), suffix)
    });
    let excess = ids.len().saturating_sub(keep);
    for id in &ids[..excess] {
        match std::fs::remove_dir_all(dir.join(id)) {
            Ok(()) => tracing::info!(%id, "removed old recording"),
            Err(e) => tracing::warn!(%id, error = %e, "could not remove old recording"),
        }
    }
}

/// One JPEG of an event: before | glitch | after | difference, each panel
/// scaled up (nearest neighbour) to at least [`STILL_MIN_WIDTH`] wide. The
/// difference panel is, per pixel, how much the glitch frame differs from
/// the nearer of its neighbours, times four.
fn event_jpeg(stills: &[GrayImage; 3]) -> Result<Vec<u8>> {
    let [b, x, a] = stills;
    let (w, h) = x.dimensions();
    if w == 0 || h == 0 {
        bail!("empty event still");
    }
    let px = |img: &GrayImage, xx: u32, yy: u32| {
        if img.dimensions() == (w, h) {
            img.get_pixel(xx, yy).0[0]
        } else {
            0
        }
    };
    let diff = GrayImage::from_fn(w, h, |xx, yy| {
        let v = px(x, xx, yy) as i32;
        let d = (v - px(b, xx, yy) as i32)
            .abs()
            .min((v - px(a, xx, yy) as i32).abs());
        image::Luma([(d * 4).min(255) as u8])
    });
    let k = STILL_MIN_WIDTH.div_ceil(w).clamp(1, 8);
    let gap = 8u32;
    let (pw, ph) = (w * k, h * k);
    let out_w = 4 * pw + 3 * gap;
    let mut out = vec![128u8; (out_w * ph) as usize];
    for (i, img) in [b, x, a, &diff].into_iter().enumerate() {
        let ox = i as u32 * (pw + gap);
        for yy in 0..ph {
            let row = (yy * out_w + ox) as usize;
            for xx in 0..pw {
                out[row + xx as usize] = px(img, xx / k, yy / k);
            }
        }
    }
    let mut jpeg = Vec::new();
    jpeg_encoder::Encoder::new(&mut jpeg, 85)
        .encode(
            &out,
            u16::try_from(out_w).context("still too wide")?,
            u16::try_from(ph).context("still too tall")?,
            jpeg_encoder::ColorType::Luma,
        )
        .context("encode event still")?;
    Ok(jpeg)
}

/// `report.json`: the report without images, the recorder's info and end
/// records, the MP4's numbers and what was asked.
fn report_json(r: &Recording, plan: &Plan) -> Value {
    let report = r.report.as_ref().map(|g| {
        json!({
            "frames": g.frames,
            "dropped": g.dropped,
            "measured_fps": g.measured_fps,
            "baseline": {"median": g.baseline.median, "p95": g.baseline.p95, "max": g.baseline.max},
            "banding": g.banding.map(|b| json!({
                "period_rows": b.period_rows,
                "drift_rows_per_frame": b.drift_rows_per_frame,
                "strength": b.strength,
            })),
            "glitch_threshold": GLITCH_THRESHOLD,
            "events": g.events.iter().enumerate().map(|(i, e)| {
                let c = &e.classification;
                let s = &c.scores;
                json!({
                    "n": i + 1,
                    "still": r.stills.get(i).and_then(|p| p.file_name()).map(|n| n.to_string_lossy()),
                    "sheet": r.sheets.iter().find(|(j, _)| *j == i).and_then(|(_, p)| p.file_name()).map(|n| n.to_string_lossy()),
                    "lasts_frames": r.events.get(i).map(|re| re.frames),
                    "area_box": r.events.get(i).and_then(|re| re.area_box),
                    "area_fraction": r.events.get(i).and_then(|re| re.area_fraction),
                    "seq": e.seq,
                    "pts_us": e.pts_us,
                    "t_s": e.t_s,
                    "kind": e.kind.as_str(),
                    "score": e.score,
                    "glitch": e.score >= GLITCH_THRESHOLD && c.class.is_glitch(),
                    "d_prev": e.d_prev,
                    "d_next": e.d_next,
                    "d_skip": e.d_skip,
                    "brightness_delta": e.brightness_delta,
                    "rows_affected": e.rows_affected,
                    "class": c.class.as_str(),
                    "looks_like": c.looks_like.as_str(),
                    "description": c.description,
                    "frames": c.frames,
                    "mean_change": c.mean_change,
                    "area": c.area,
                    "bbox": [c.bbox.x, c.bbox.y, c.bbox.w, c.bbox.h],
                    "scores": {
                        "brightness": s.brightness, "blank": s.blank, "band": s.band,
                        "tear": s.tear, "shift": s.shift, "local": s.local,
                        "banding": s.banding, "animation": s.animation,
                    },
                })
            }).collect::<Vec<_>>(),
            "summary": g.summary(),
        })
    });
    json!({
        "id": r.id,
        "video": "video.mp4",
        "sidecar": r.sidecar.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy()),
        "scores_csv": r.scores_csv.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy()),
        "exposure_plan": r.exposure_plan,
        "mp4": {
            "width": r.mp4.width,
            "height": r.mp4.height,
            "frames": r.mp4.frames,
            "duration_us": r.mp4.duration_us,
            "bytes": r.mp4.bytes,
            "avg_fps": r.mp4.avg_fps,
        },
        "request": {
            "seconds": plan.seconds,
            "fps": plan.fps,
            "mode": plan.fast.map_or("full", |_| "fast"),
            "mode_note": r.mode_note,
            "roi": plan.roi,
            "analysis": plan.analysis,
            "full_exposure": plan.full_exposure,
            "screen": r.screen_source.map(|s| format!("{s:?}")),
        },
        "info": r.info,
        "end": r.end,
        "warnings": r.warnings,
        "sheet_notes": r.sheet_notes,
        "glitch": report,
        "reply": serde_json::from_str::<Value>(
            &reply_report(r).json(record_report::DEFAULT_MAX_EVENTS)
        ).unwrap_or(Value::Null),
    })
}

/// The analysis part of [`describe`]: the events worst first in the
/// [`RecordReport`] format (raw score next to the p95 baseline, frames,
/// kind, box, stills), why a top event has no sheet, then the finder's
/// details (all its scores).
fn events_text(s: &mut String, r: &Recording, g: &glitch::Report) {
    s.push_str(&reply_report(r).analysis_section(record_report::DEFAULT_MAX_EVENTS));
    for n in &r.sheet_notes {
        let _ = writeln!(s, "{n}");
    }
    if r.events.iter().any(|e| e.area_box.is_some()) {
        let _ = writeln!(
            s,
            "(a box is in pixels of the camera frame, from the analysed box's top-left corner)"
        );
    }
    let _ = writeln!(s, "finder details:");
    s.push_str(&g.summary());
}

/// Compact text about a recording, for the MCP reply and logs.
pub fn describe(r: &Recording) -> String {
    let mut s = String::new();
    let m = &r.mp4;
    let _ = writeln!(
        s,
        "recorded {:.1} s: {}x{} H.264, {} frames, {:.1} fps average, {:.1} MB",
        m.duration_us as f64 / 1e6,
        m.width,
        m.height,
        m.frames,
        m.avg_fps,
        m.bytes as f64 / 1e6
    );
    let num = |v: &Value, k: &str| v.get(k).and_then(Value::as_f64);
    if let (Some(fps), Some(period)) = (num(&r.info, "fps"), num(&r.info, "frame_period_us")) {
        let mode = r.info.get("mode").and_then(Value::as_str).unwrap_or("?");
        let mut line = format!(
            "camera: mode {mode}, {fps:.2} fps (frame period {:.1} ms)",
            period / 1000.0
        );
        if r.info.get("fps_clamped").and_then(Value::as_bool) == Some(true) {
            let _ = write!(
                line,
                ", the requested {:.1} fps clamped to the mode's maximum {:.2}",
                num(&r.info, "requested_fps").unwrap_or(0.0),
                num(&r.info, "max_fps").unwrap_or(fps)
            );
        }
        if let Some(p) = &r.exposure_plan {
            let _ = write!(line, "; full-frame plan: {p}");
        }
        if let Some(exp) = num(&r.info, "exposure_us") {
            let gap = (period - exp).max(0.0);
            let margin = num(&r.info, "exposure_margin_us").unwrap_or(0.0);
            let _ = write!(
                line,
                "; exposure {:.1} ms = {:.0}% of the frame period: ",
                exp / 1000.0,
                100.0 * exp / period.max(1.0)
            );
            if gap <= margin + 200.0 || gap <= 1000.0 {
                let _ = write!(
                    line,
                    "no gap between exposures that a one-frame event could fall into"
                );
            } else {
                let _ = write!(
                    line,
                    "a {:.1} ms gap between exposures, so an event shorter than that can be missed (use full_exposure)",
                    gap / 1000.0
                );
            }
        }
        let _ = writeln!(s, "{line}");
    }
    if let Some(n) = &r.mode_note {
        let _ = writeln!(s, "{n}");
    }
    if !r.end.is_null() {
        let _ = writeln!(
            s,
            "recorder: {} frames, {} dropped by the camera, {} encoder errors",
            num(&r.end, "frames").unwrap_or(0.0),
            num(&r.end, "dropped").unwrap_or(0.0),
            num(&r.end, "encoder_errors").unwrap_or(0.0)
        );
    }
    match (&r.report, r.analysis) {
        (Some(g), Some([x, y, w, h])) => {
            let how = r
                .screen_source
                .map(|src| format!(" ({src:?} screen corners)"))
                .unwrap_or_default();
            let _ = writeln!(s, "glitch analysis of the box {x},{y} {w}x{h}{how}:");
            events_text(&mut s, r, g);
        }
        (Some(g), None) => events_text(&mut s, r, g),
        (None, _) => {
            let _ = writeln!(s, "glitch analysis: none");
            for n in &r.sheet_notes {
                let _ = writeln!(s, "{n}");
            }
        }
    }
    for w in &r.warnings {
        let _ = writeln!(s, "warning: {w}");
    }
    let mut files = vec![
        format!("{}/video.mp4", r.id),
        format!("{}/report.json", r.id),
    ];
    for p in [&r.sidecar, &r.scores_csv].into_iter().flatten() {
        if let Some(n) = p.file_name() {
            files.push(format!("{}/{}", r.id, n.to_string_lossy()));
        }
    }
    files.extend(
        r.stills
            .iter()
            .chain(r.sheets.iter().map(|(_, p)| p))
            .filter_map(|p| {
                p.file_name()
                    .map(|n| format!("{}/{}", r.id, n.to_string_lossy()))
            }),
    );
    let _ = write!(s, "files: {}", files.join(", "));
    if !r.stills.is_empty() {
        s.push_str(
            " (each glitch-N.jpg: before | glitch | after | difference; each sheet-N.jpg: the frames before, during and after the event, labelled with frame number and time; N as in the event list)",
        );
    }
    s.push('\n');
    s
}

#[cfg(test)]
mod tests;
