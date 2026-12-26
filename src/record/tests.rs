use std::os::unix::fs::PermissionsExt;
use std::time::Instant;

use super::cvi::tests::{analysis, record as tvr1};
use super::cvi::{Cvi, FRAME, TYPE_AU, TYPE_END, TYPE_INFO};
use super::*;
use crate::screen::{Quad, Source};

/// A real 64x48 H.264 stream (30 frames, IDR every 15).
pub(crate) const H264: &[u8] = include_bytes!("../../tests/fixtures/mp4/clip_64x48_30f_gop15.h264");

/// The fixture's access units, each with 4-byte start codes.
pub(crate) fn access_units() -> Vec<Vec<u8>> {
    let mut starts = Vec::new();
    let mut i = 0;
    while i + 3 <= H264.len() {
        if H264[i..i + 3] == [0, 0, 1] {
            starts.push(i + 3);
            i += 3;
        } else {
            i += 1;
        }
    }
    let mut aus = Vec::new();
    let mut cur = Vec::new();
    for (k, &s) in starts.iter().enumerate() {
        let mut e = starts.get(k + 1).map_or(H264.len(), |n| n - 3);
        while e > s && H264[e - 1] == 0 && k + 1 < starts.len() {
            e -= 1;
        }
        let nal = &H264[s..e];
        cur.extend_from_slice(&[0, 0, 0, 1]);
        cur.extend_from_slice(nal);
        if matches!(nal[0] & 0x1f, 1 | 5) {
            aus.push(std::mem::take(&mut cur));
        }
    }
    assert_eq!(aus.len(), 30);
    aus
}

pub(crate) const AW: u16 = 160;
pub(crate) const AH: u16 = 120;

/// A static "screen" with text-like blocks and ±2 noise; frame `glitch`
/// is inverted.
pub(crate) fn screen_luma(frame: u32, glitch: Option<u32>) -> Vec<u8> {
    let mut v = Vec::with_capacity(AW as usize * AH as usize);
    for y in 0..AH as u32 {
        for x in 0..AW as u32 {
            let base: i32 = if (x / 8 + y / 6) % 3 == 0 { 170 } else { 40 };
            let n = ((x * 7919 + y * 104_729 + frame * 15_485_863) % 5) as i32 - 2;
            let p = (base + n).clamp(0, 255);
            v.push(if Some(frame) == glitch {
                255 - p as u8
            } else {
                p as u8
            });
        }
    }
    v
}

fn info_json() -> Vec<u8> {
    br#"{"mode":"2304x1296","width":64,"height":48,"fps":30.0,"frame_period_us":33333,
"exposure_us":32693,"full_exposure":true,"exposure_margin_us":640,"max_fps":56.02,
"requested_fps":30.0,"fps_clamped":false}"#
        .to_vec()
}

/// A TVR1 stream of `n` frames at 30 fps (frame `glitch` inverted), with
/// analysis frames when `with_analysis`; `end` adds the end record.
fn stream(n: u32, glitch: Option<u32>, with_analysis: bool, end: bool) -> Vec<u8> {
    let aus = access_units();
    let mut s = tvr1(TYPE_INFO, 0, 0, &info_json());
    for i in 0..n {
        let pts = 5_000_000 + u64::from(i) * 33_333;
        s.extend(tvr1(TYPE_AU, 100 + i, pts, &aus[i as usize % aus.len()]));
        if with_analysis {
            s.extend(analysis(100 + i, pts, AW, AH, &screen_luma(i, glitch)));
        }
    }
    if end {
        s.extend(tvr1(
            TYPE_END,
            0,
            0,
            format!(r#"{{"frames":{n},"dropped":0,"encoder_errors":0,"stopped":false}}"#)
                .as_bytes(),
        ));
    }
    s
}

/// A stand-in cvi-still: a /bin/sh script in its own directory, which logs
/// its arguments to `args` and its pid to `pid`.
struct Fake {
    dir: PathBuf,
    script: PathBuf,
}

impl Fake {
    fn new(name: &str, files: &[(&str, &[u8])], body: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("tv-rec-fake-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for (f, data) in files {
            std::fs::write(dir.join(f), data).unwrap();
        }
        let script = dir.join("cvi-still");
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\ncd '{}'\necho \"$@\" > args\necho $$ > pid\n{body}\n",
                dir.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        Self { dir, script }
    }

    fn cvi(&self) -> Cvi {
        Cvi {
            program: self.script.to_string_lossy().into_owned(),
        }
    }

    fn read(&self, f: &str) -> String {
        std::fs::read_to_string(self.dir.join(f)).unwrap_or_default()
    }

    fn pid(&self) -> i32 {
        self.read("pid").trim().parse().unwrap()
    }

    /// A fresh recordings directory.
    fn out(&self) -> PathBuf {
        let d = self.dir.join("recordings");
        let _ = std::fs::remove_dir_all(&d);
        d
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Waits for the fake recorder to write its pid file, i.e. for the recorder
/// to have really started (the camera lock is taken by then). A recorder that
/// never starts fails with a message at `deadline` instead of hanging the suite.
fn started_within(f: &Fake, th: &std::thread::JoinHandle<impl Send>, deadline: Duration) {
    let limit = Instant::now() + deadline;
    while f.read("pid").trim().is_empty() {
        assert!(
            !th.is_finished(),
            "record_with returned before the recorder started (see its result)"
        );
        assert!(
            Instant::now() < limit,
            "the recorder did not start within {deadline:?}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn gone(pid: i32) -> bool {
    !Path::new(&format!("/proc/{pid}")).exists()
}

/// The camera mutex is global: take turns with libcamera's timed tests.
pub(crate) fn turn() -> std::sync::MutexGuard<'static, ()> {
    crate::libcamera::tests::TURN
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

fn quad(x0: f32, y0: f32, x1: f32, y1: f32) -> Quad {
    Quad([(x0, y0), (x1, y0), (x1, y1), (x0, y1)])
}

/// The screen at (576,324)-(1728,972) of the 2304x1296 frame, no lens.
fn located() -> Located {
    Located {
        corners: quad(576.0, 324.0, 1728.0, 972.0),
        source: Source::Manual,
        frame_size: FRAME,
        lens: None,
    }
}

fn opts() -> Opts {
    Opts {
        keep: KEEP,
        min_free: 0,
        limit: Some(Some(Duration::from_secs(20))),
        grace: Duration::from_millis(500),
    }
}

fn req(seconds: f32) -> RecordRequest {
    RecordRequest {
        seconds,
        ..Default::default()
    }
}

fn ids(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| is_recording_id(n))
        .collect();
    v.sort();
    v
}

#[test]
fn record_writes_mp4_report_and_glitch_stills() {
    let _t = turn();
    let s = stream(60, Some(30), true, true);
    let f = Fake::new("ok", &[("s.bin", &s)], "cat s.bin");
    let out = f.out();
    let rq = RecordRequest {
        fps: Some(30.0),
        ..req(2.0)
    };
    let r = record_with(&rq, Some(Ok(located())), &f.cvi(), &out, &opts()).unwrap();

    // The recorder was asked for the screen box, not cropped.
    let args = f.read("args");
    assert!(
        args.starts_with(
            "--codec h264 --output - --timeout 2000 --framerate 30.00 --full-exposure --analysis "
        ),
        "{args}"
    );
    assert!(
        args.contains("--analysis-max 320,240") && !args.contains("--roi"),
        "{args}"
    );

    // MP4: every frame, 30 fps, 64x48, the final name only.
    assert_eq!((r.mp4.width, r.mp4.height, r.mp4.frames), (64, 48, 60));
    assert!((r.mp4.avg_fps - 30.0).abs() < 0.5, "{:?}", r.mp4);
    let mp4 = std::fs::read(r.dir.join("video.mp4")).unwrap();
    assert_eq!(&mp4[4..8], b"ftyp");
    assert_eq!(mp4.len() as u64, r.mp4.bytes);
    assert!(!r.dir.join("video.mp4.part").exists());
    assert_eq!(r.dir, out.join(&r.id));
    assert!(is_recording_id(&r.id), "{}", r.id);

    // The inverted frame is found as a glitch with frame number and time.
    let g = r.report.as_ref().expect("glitch report");
    assert_eq!(g.frames, 60);
    let top = &g.events[0];
    assert_eq!(top.seq, 130, "{}", g.summary());
    assert!(top.score >= GLITCH_THRESHOLD, "{}", g.summary());
    assert!((top.t_s - 1.0).abs() < 0.01, "{}", top.t_s);
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);

    // One JPEG per event: 4 panels, each at least 480 wide.
    assert_eq!(r.stills.len(), g.events.len());
    let still = image::load_from_memory(&std::fs::read(&r.stills[0]).unwrap()).unwrap();
    assert!(
        still.width() >= 4 * 480 && still.height() >= 120,
        "{}",
        still.width()
    );
    assert_eq!(r.stills[0], r.dir.join("glitch-1.jpg"));

    // The reply's events: worst first, frames and box set, and a contact
    // sheet (a JPEG under the cap) for the top one.
    assert_eq!(r.events.len(), g.events.len());
    assert!(r.events.windows(2).all(|w| w[0].score >= w[1].score));
    assert!(
        r.events
            .iter()
            .all(|e| e.area_box.is_some() && e.frames >= 1)
    );
    assert_eq!(r.events[0].frame, top.seq);
    assert_eq!(r.sheets[0].0, 0);
    let sheet = std::fs::read(&r.sheets[0].1).unwrap();
    assert!(sheet.len() <= crate::record::SHEET_MAX_BYTES);
    image::load_from_memory_with_format(&sheet, image::ImageFormat::Jpeg).unwrap();
    assert!(r.sheet_notes.is_empty(), "{:?}", r.sheet_notes);

    // report.json: no images, the records and the event with its still.
    let j: Value =
        serde_json::from_slice(&std::fs::read(r.dir.join("report.json")).unwrap()).unwrap();
    assert_eq!(j["mp4"]["frames"], 60);
    assert_eq!(j["info"]["fps"], 30.0);
    assert_eq!(j["end"]["frames"], 60);
    assert_eq!(j["glitch"]["events"][0]["seq"], 130);
    assert_eq!(j["glitch"]["events"][0]["still"], "glitch-1.jpg");
    assert_eq!(j["glitch"]["events"][0]["glitch"], true);

    let d = describe(&r);
    for want in [
        "recorded 2.0 s: 64x48 H.264, 60 frames",
        "exposure 32.7 ms = 98% of the frame period: no gap",
        "0 dropped by the camera",
        "frame 130 t=1.000s",
        &format!(
            "files: {0}/video.mp4, {0}/report.json, {0}/video.json, {0}/video.scores.csv, {0}/glitch-1.jpg",
            r.id
        ),
    ] {
        assert!(d.contains(want), "missing {want:?} in:\n{d}");
    }
    assert!(
        !d.contains(&out.display().to_string()),
        "absolute path in:\n{d}"
    );
}

#[test]
fn record_crop_passes_the_box_as_roi_fractions() {
    let _t = turn();
    let s = stream(10, None, false, true);
    let f = Fake::new("crop", &[("s.bin", &s)], "cat s.bin");
    let rq = RecordRequest {
        crop: true,
        analyse: false,
        full_exposure: false,
        fps: Some(56.0),
        ..req(1.0)
    };
    let r = record_with(&rq, Some(Ok(located())), &f.cvi(), &f.out(), &opts()).unwrap();
    let args = f.read("args");
    let roi: Vec<f32> = args
        .split("--roi ")
        .nth(1)
        .expect("--roi")
        .split_whitespace()
        .next()
        .unwrap()
        .split(',')
        .map(|v| v.parse().unwrap())
        .collect();
    // 576..1728 x 324..972 with 5 % margin, as fractions of 2304x1296.
    let want = [0.2250, 0.2250, 0.5500, 0.5500];
    for (g, w) in roi.iter().zip(want) {
        assert!((g - w).abs() < 0.003, "{roi:?}");
    }
    assert!(args.contains("--framerate 56.00"), "{args}");
    assert!(
        !args.contains("--analysis") && !args.contains("--full-exposure"),
        "{args}"
    );
    assert!(r.report.is_none() && r.stills.is_empty());
    assert!(describe(&r).contains("glitch analysis: none"));
}

#[test]
fn record_crop_without_a_screen_fails_and_analysis_falls_back() {
    let _t = turn();
    let s = stream(10, None, true, true);
    let f = Fake::new("noscreen", &[("s.bin", &s)], "cat s.bin");
    let out = f.out();
    let crop = RecordRequest {
        crop: true,
        ..req(1.0)
    };
    let e = record_with(
        &crop,
        Some(Err(anyhow!("no screen found"))),
        &f.cvi(),
        &out,
        &opts(),
    )
    .unwrap_err();
    assert!(format!("{e:#}").contains("no screen found"), "{e:#}");
    assert!(ids(&out).is_empty());
    let r = record_with(
        &RecordRequest {
            fps: Some(30.0),
            ..req(1.0)
        },
        Some(Err(anyhow!("no screen found"))),
        &f.cvi(),
        &out,
        &opts(),
    )
    .unwrap();
    assert!(f.read("args").contains("--analysis 0,0,2304,1296"));
    assert!(r.warnings[0].contains("whole frame"), "{:?}", r.warnings);
}

#[test]
fn record_locates_from_the_cache_without_a_still() {
    let _t = turn();
    let s = stream(10, None, true, true);
    let f = Fake::new("cache", &[("s.bin", &s)], "cat s.bin");
    let cache = CornerCache::default();
    cache.set(quad(100.0, 100.0, 300.0, 200.0), FRAME);
    // A V4L2 shot request on no device: taking a still would fail.
    let mut rq = req(1.0);
    rq.screen.reuse_detection = true;
    let l = pipeline::locate(&rq.screen, &cache).unwrap();
    assert_eq!(l.source, Source::Cached);
    let r = record_with(&rq, Some(Ok(l)), &f.cvi(), &f.out(), &opts()).unwrap();
    assert_eq!(r.analysis, Some([90, 94, 220, 112]));
    assert!(f.read("args").contains("--analysis 90,94,220,112"));
    // Without the cache a still is needed, and there is no camera.
    assert!(pipeline::locate(&rq.screen, &CornerCache::default()).is_err());
}

#[test]
fn record_keeps_only_the_newest_recordings() {
    let _t = turn();
    let s = stream(5, None, false, true);
    let f = Fake::new("prune", &[("s.bin", &s)], "cat s.bin");
    let out = f.out();
    std::fs::create_dir_all(&out).unwrap();
    let old = [
        "20200101-000000-000",
        "20200101-000000-000-2",
        "20200101-000001-000",
        "20210101-000000-000",
        "20220101-000000-000",
        "20230101-000000-000",
    ];
    for o in old {
        std::fs::create_dir(out.join(o)).unwrap();
        std::fs::write(out.join(o).join("video.mp4"), b"x").unwrap();
    }
    std::fs::create_dir(out.join("not-a-recording")).unwrap();
    std::fs::write(out.join("20200101-000000-000.txt"), b"file").unwrap();
    let rq = RecordRequest {
        analyse: false,
        ..req(1.0)
    };
    let r = record_with(&rq, None, &f.cvi(), &out, &opts()).unwrap();
    let left = ids(&out);
    assert_eq!(left.len(), KEEP, "{left:?}");
    assert_eq!(
        left[..4],
        [
            "20200101-000001-000",
            "20210101-000000-000",
            "20220101-000000-000",
            "20230101-000000-000"
        ]
    );
    assert_eq!(left[4], r.id);
    assert!(out.join("not-a-recording").exists());
    assert!(out.join("20200101-000000-000.txt").exists());
    // No locate was needed (no crop, no analysis): no still, no --analysis.
    assert!(!f.read("args").contains("--analysis"));
}

#[test]
fn record_refuses_to_start_without_free_space() {
    let _t = turn();
    let f = Fake::new("full", &[], "echo ran > ran");
    let o = Opts {
        min_free: u64::MAX,
        ..opts()
    };
    let e = record_with(&req(1.0), None, &f.cvi(), &f.out(), &o).unwrap_err();
    assert!(e.to_string().contains("not enough space"), "{e}");
    assert_eq!(f.read("ran"), "", "recorder started");
}

#[test]
fn record_hang_is_stopped_with_sigterm_and_keeps_the_video() {
    let _t = turn();
    // Like cvi-still: frames, then (never stopping by itself) the end
    // record when SIGTERM comes.
    let head = stream(20, None, true, false);
    let tail = tvr1(
        TYPE_END,
        0,
        0,
        br#"{"frames":20,"dropped":0,"stopped":true}"#,
    );
    let f = Fake::new(
        "term",
        &[("head.bin", &head), ("tail.bin", &tail)],
        "trap 'cat tail.bin; exit 0' TERM\ncat head.bin\nwhile :; do sleep 0.05; done",
    );
    let o = Opts {
        limit: Some(Some(Duration::from_millis(800))),
        grace: Duration::from_secs(3),
        ..opts()
    };
    // Time from the moment the recorder really starts, not from before the
    // camera lock is taken: record:: and libcamera:: tests queue on it.
    let th = {
        let (cvi, out) = (f.cvi(), f.out());
        std::thread::spawn(move || {
            let r = record_with(&req(1.0), Some(Ok(located())), &cvi, &out, &o);
            (r, std::time::SystemTime::now())
        })
    };
    started_within(&f, &th, Duration::from_secs(60));
    let (r, end) = th.join().unwrap();
    let r = r.unwrap();
    // The start is the pid file's mtime (written by the recorder itself), not
    // the moment this thread noticed it: under load the poll can be late by
    // far more than the slack, which made `took` too short.
    let started = std::fs::metadata(f.dir.join("pid"))
        .and_then(|m| m.modified())
        .unwrap();
    let took = end.duration_since(started).unwrap_or_default();
    // The file timestamp can be a few ms coarse, so allow a little slack below.
    assert!(took >= Duration::from_millis(700), "{took:?}");
    // The limit is 0.8 s and the grace 3 s: a recorder that SIGTERM did not
    // stop would be killed only at 3.8 s (and lose its end record, which is
    // asserted below). The bound is generous so a loaded host cannot trip it.
    assert!(
        took < Duration::from_millis(3500),
        "SIGTERM must end it: {took:?}"
    );
    assert!(gone(f.pid()));
    assert_eq!(r.mp4.frames, 20);
    assert_eq!(r.end["stopped"], true);
    assert!(
        r.warnings
            .iter()
            .any(|w| w.contains("did not stop by itself")),
        "{:?}",
        r.warnings
    );
}

#[test]
fn record_hang_without_frames_is_killed_and_leaves_nothing() {
    let _t = turn();
    let f = Fake::new(
        "kill",
        &[],
        "trap '' TERM\necho 'cvi-still: waiting for the sensor' >&2\nwhile :; do sleep 0.05; done",
    );
    let out = f.out();
    let o = Opts {
        limit: Some(Some(Duration::from_millis(300))),
        grace: Duration::from_millis(500),
        ..opts()
    };
    let t = Instant::now();
    let e = record_with(&req(1.0), Some(Ok(located())), &f.cvi(), &out, &o).unwrap_err();
    let msg = format!("{e:#}");
    assert!(msg.contains("hung and was killed"), "{msg}");
    assert!(msg.contains("waiting for the sensor"), "{msg}");
    assert!(
        t.elapsed() >= Duration::from_millis(800),
        "{:?}",
        t.elapsed()
    );
    assert!(t.elapsed() < Duration::from_secs(3), "{:?}", t.elapsed());
    assert!(gone(f.pid()));
    assert!(ids(&out).is_empty(), "partial recording left behind");
}

#[test]
fn record_rejects_garbage_and_stops_the_recorder() {
    let _t = turn();
    let f = Fake::new(
        "garbage",
        &[],
        "echo 'Usage: cvi-still [options]'\nwhile :; do sleep 0.05; done",
    );
    let out = f.out();
    let t = Instant::now();
    let e = record_with(&req(5.0), Some(Ok(located())), &f.cvi(), &out, &opts()).unwrap_err();
    let msg = format!("{e:#}");
    assert!(
        msg.contains("recording failed") && msg.contains("TVR1"),
        "{msg}"
    );
    assert!(t.elapsed() < Duration::from_secs(3), "{:?}", t.elapsed());
    assert!(gone(f.pid()));
    assert!(ids(&out).is_empty());
}

#[test]
fn record_failure_reports_the_recorders_message() {
    let _t = turn();
    let f = Fake::new("fail", &[], "echo 'VENC init failed' >&2\nexit 2");
    let e = record_with(&req(1.0), Some(Ok(located())), &f.cvi(), &f.out(), &opts()).unwrap_err();
    let msg = format!("{e:#}");
    assert!(
        msg.contains("failed") && msg.contains("VENC init failed"),
        "{msg}"
    );
}

#[test]
fn record_holds_the_camera_while_recording() {
    let _t = turn();
    let s = stream(5, None, false, true);
    let f = Fake::new("held", &[("s.bin", &s)], "sleep 0.5\ncat s.bin");
    let out = f.out();
    let started = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let th = {
        let started = started.clone();
        let cvi = f.cvi();
        let out = out.clone();
        std::thread::spawn(move || {
            started.store(true, std::sync::atomic::Ordering::SeqCst);
            let rq = RecordRequest {
                analyse: false,
                ..req(1.0)
            };
            record_with(&rq, None, &cvi, &out, &opts()).unwrap()
        })
    };
    // A deadline: if record_with fails early the pid file never appears and
    // the loop must fail the test, not hang the suite.
    let deadline = Instant::now() + Duration::from_secs(60);
    while !started.load(std::sync::atomic::Ordering::SeqCst) || f.read("pid").is_empty() {
        assert!(
            !th.is_finished(),
            "record_with returned before the recorder started"
        );
        assert!(
            Instant::now() < deadline,
            "the recorder did not start within 60 s"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    let t = Instant::now();
    drop(crate::libcamera::hold_camera());
    assert!(
        t.elapsed() >= Duration::from_millis(200),
        "camera not held: {:?}",
        t.elapsed()
    );
    th.join().unwrap();
}

#[test]
fn record_backend_selection_says_what_cannot_record() {
    use crate::board::Board;
    use crate::record_caps::Unsupported;
    let v4l2 = ShotRequest::default();
    let nowhere = Path::new("/nonexistent-tailvision-hw-root");
    for b in [Board::RaspberryPi, Board::LicheeRvNano, Board::Other] {
        assert_eq!(
            select_for(&v4l2, b, nowhere).err().unwrap().to_string(),
            Unsupported::V4l2Usb.message()
        );
    }
    let csi = ShotRequest {
        backend: Backend::Csi {
            settle: Duration::ZERO,
            autofocus: false,
            lock: None,
            extra_args: vec![],
        },
        ..Default::default()
    };
    assert_eq!(
        select_for(&csi, Board::Other, nowhere)
            .err()
            .unwrap()
            .to_string(),
        Unsupported::BoardUnknown.message()
    );
    // The tests never choose a still program: the default is rpicam-still,
    // so on a LicheeRV cvi-still is missing.
    assert_eq!(
        select_for(&csi, Board::LicheeRvNano, nowhere)
            .err()
            .unwrap()
            .to_string(),
        Unsupported::CviStillMissing.message()
    );
    // A Pi: without rpicam-vid on the host it says what is missing; with
    // it, but no encoder under the root, that there is no encoder.
    let e = select_for(&csi, Board::RaspberryPi, nowhere)
        .err()
        .unwrap()
        .to_string();
    if crate::rpicam_vid::program().is_err() {
        assert_eq!(e, Unsupported::RpicamVidMissing.message());
        assert!(e.contains("rpicam-vid program is not installed"));
    } else {
        assert_eq!(e, Unsupported::NoHwEncoder.message());
    }
}

#[test]
fn record_full_exposure_drops_the_locked_shutter_and_gain() {
    let _t = turn();
    let s = stream(5, None, false, true);
    let f = Fake::new("lock", &[("s.bin", &s)], "cat s.bin");
    let lock = crate::libcamera::CameraLock {
        lens_position: Some(2.0),
        shutter_us: Some(10_000),
        gain: Some(2.0),
        awb_gains: Some((1.5, 1.25)),
    };
    let mut rq = RecordRequest {
        analyse: false,
        ..req(1.0)
    };
    rq.screen.shot.backend = Backend::Csi {
        settle: Duration::ZERO,
        autofocus: false,
        lock: Some(lock),
        extra_args: vec!["--vflip".into()],
    };
    record_with(&rq, None, &f.cvi(), &f.out(), &opts()).unwrap();
    let args = f.read("args");
    assert!(
        args.contains("--lens-position 2.00 --awbgains 1.500,1.250 --vflip"),
        "{args}"
    );
    assert!(
        !args.contains("--shutter") && !args.contains("--gain"),
        "{args}"
    );
    rq.full_exposure = false;
    record_with(&rq, None, &f.cvi(), &f.out(), &opts()).unwrap();
    let args = f.read("args");
    assert!(args.contains("--shutter 10000 --gain 2.000"), "{args}");
}

#[test]
fn record_box_mapping_without_a_lens() {
    let b = screen_box(&located(), FRAME);
    assert_eq!(b, [518, 290, 1268, 714]);
    // A still of another size (a Pi's 4608x2592) is scaled to the recorder's frame.
    let l = Located {
        corners: quad(1152.0, 648.0, 3456.0, 1944.0),
        frame_size: (4608, 2592),
        ..located()
    };
    assert_eq!(screen_box(&l, FRAME), b);
    // Clamped at the frame's edges.
    let l = Located {
        corners: quad(0.0, 0.0, 2304.0, 1296.0),
        ..located()
    };
    assert_eq!(screen_box(&l, FRAME), [0, 0, 2304, 1296]);
    // Tiny or degenerate: still a valid box inside the frame.
    let l = Located {
        corners: quad(2300.0, 1290.0, 2301.0, 1291.0),
        ..located()
    };
    let [x, y, w, h] = screen_box(&l, FRAME);
    assert!(w >= 32 && h >= 32 && x + w <= 2304 && y + h <= 1296);
}

#[test]
fn record_box_mapping_with_a_lens() {
    let lens = crate::lens::IMX708_WIDE.at(FRAME.0, FRAME.1, None);
    // The screen as the camera sees it (raw pixels), off-centre where the
    // barrel distortion is strong.
    let raw = [
        (1300.0, 150.0),
        (2200.0, 180.0),
        (2150.0, 900.0),
        (1350.0, 850.0),
    ];
    let corrected = Quad(raw.map(|p| lens.undistort(p)));
    let l = Located {
        corners: corrected,
        lens: Some(lens),
        ..located()
    };
    let [x, y, w, h] = screen_box(&l, FRAME);
    // Contains every raw corner, and is about their box plus 5 %.
    for (px, py) in raw {
        assert!(
            (x as f32) < px && px < (x + w) as f32 && (y as f32) < py && py < (y + h) as f32,
            "{:?} misses ({px},{py})",
            [x, y, w, h]
        );
    }
    let (bw, bh) = (900.0f32, 750.0f32);
    assert!((w as f32 - bw * 1.1).abs() < 0.04 * bw, "w {w}");
    assert!((h as f32 - bh * 1.1).abs() < 0.04 * bh, "h {h}");
    // Without the lens the corrected corners would give a different box.
    let naive = screen_box(
        &Located {
            corners: corrected,
            ..located()
        },
        FRAME,
    );
    assert_ne!(naive, [x, y, w, h]);
}

#[test]
fn record_event_jpeg_has_four_scaled_panels() {
    let b = GrayImage::from_pixel(100, 60, image::Luma([50]));
    let x = GrayImage::from_pixel(100, 60, image::Luma([200]));
    let jpeg = event_jpeg(&[b.clone(), x, b]).unwrap();
    let img = image::load_from_memory(&jpeg).unwrap().to_luma8();
    // 100 px wide -> scaled 5x to 500 per panel, 8 px gaps.
    assert_eq!(img.dimensions(), (4 * 500 + 3 * 8, 300));
    let at = |px: u32| img.get_pixel(px, 150).0[0] as i32;
    assert!((at(250) - 50).abs() < 6 && (at(758) - 200).abs() < 6);
    // difference panel: |200-50| * 4 saturates
    assert!(at(3 * 508 + 250) > 245, "{}", at(3 * 508 + 250));
    assert!(
        event_jpeg(&[
            GrayImage::new(0, 0),
            GrayImage::new(0, 0),
            GrayImage::new(0, 0)
        ])
        .is_err()
    );
}

#[test]
fn record_ids_sort_by_time_and_are_safe_names() {
    let t = UNIX_EPOCH + Duration::from_millis(1_766_143_353_042);
    assert_eq!(recording_id(t), "20251219-112233-042");
    assert_eq!(recording_id(UNIX_EPOCH), "19700101-000000-000");
    let leap = UNIX_EPOCH + Duration::from_secs(951_782_400); // 2000-02-29
    assert_eq!(recording_id(leap), "20000229-000000-000");
    assert!(is_recording_id("20251219-112233-042"));
    assert!(is_recording_id("20251219-112233-042-3"));
    for bad in [
        "",
        "..",
        "20251219-112233-04",
        "20251219_112233-042",
        "20251219-112233-042-",
        "20251219-112233-042x",
        "20251219-112233-042-a",
    ] {
        assert!(!is_recording_id(bad), "{bad}");
    }
}

#[test]
fn record_seconds_are_clamped() {
    for (s, want) in [
        (0.0, 1.0),
        (0.5, 1.0),
        (10.0, 10.0),
        (100.0, 60.0),
        (f32::NAN, 1.0),
        (f32::INFINITY, 1.0),
    ] {
        assert_eq!(req(s).seconds(), want, "{s}");
    }
}

#[test]
fn record_entry_point_refuses_a_webcam_before_touching_anything() {
    let dir = std::env::temp_dir().join(format!("tv-rec-webcam-{}", std::process::id()));
    let e = record(&req(1.0), &CornerCache::default(), &dir).unwrap_err();
    assert_eq!(
        e.to_string(),
        crate::record_caps::Unsupported::V4l2Usb.message()
    );
    assert!(!dir.exists());
}

fn args_of(f: &Fake) -> String {
    f.read("args")
}

fn fast_run(name: &str, rq: RecordRequest, loc: Located) -> (Fake, Recording) {
    let s = stream(10, None, true, true);
    let f = Fake::new(name, &[("s.bin", &s)], "cat s.bin");
    let r = record_with(&rq, Some(Ok(loc)), &f.cvi(), &f.out(), &opts()).unwrap();
    (f, r)
}

#[test]
fn record_mode_names_parse() {
    use std::str::FromStr;
    assert_eq!(ModeChoice::from_str("auto"), Ok(ModeChoice::Auto));
    assert_eq!(ModeChoice::from_str(""), Ok(ModeChoice::Auto));
    assert_eq!(ModeChoice::from_str("FULL"), Ok(ModeChoice::Full));
    assert_eq!(ModeChoice::from_str("fast"), Ok(ModeChoice::Fast));
    assert!(ModeChoice::from_str("turbo").is_err());
}

#[test]
fn record_auto_picks_fast_above_the_full_modes_maximum() {
    let _t = turn();
    let rq = RecordRequest {
        fps: Some(100.0),
        ..req(1.0)
    };
    let (f, r) = fast_run("auto-fast", rq, located());
    let args = args_of(&f);
    assert!(args.contains("--mode fast"), "{args}");
    assert!(args.contains("--framerate 100.00"), "{args}");
    // Screen box 518,290 1268x714 of the wide frame, less the origin 384,216.
    assert!(args.contains("--analysis 134,74,1268,714"), "{args}");
    assert_eq!(r.analysis, Some([134, 74, 1268, 714]));
    let d = describe(&r);
    assert!(d.contains("mode fast 1536x864 (auto: 100.0 fps"), "{d}");
    assert!(d.contains("camera: mode "), "{d}");
    let j: Value =
        serde_json::from_str(&std::fs::read_to_string(r.dir.join("report.json")).unwrap()).unwrap();
    assert_eq!(j["request"]["mode"], "fast");
}

#[test]
fn record_default_fps_is_the_fast_mode() {
    let _t = turn();
    let (f, r) = fast_run("default-fast", req(1.0), located());
    let args = args_of(&f);
    assert!(args.contains("--mode fast"), "{args}");
    assert!(args.contains("--framerate 120.12"), "{args}");
    assert!(args.contains("--full-exposure"), "{args}");
    let d = describe(&r);
    assert!(d.contains("default: fastest mode"), "{d}");
    // An explicit fps still wins: 30 fps stays in the full mode.
    let rq = RecordRequest {
        fps: Some(30.0),
        ..req(1.0)
    };
    let (f, _) = fast_run("explicit-30", rq, located());
    let args = args_of(&f);
    assert!(!args.contains("--mode"), "{args}");
    assert!(args.contains("--framerate 30.00"), "{args}");
}

#[test]
fn record_default_fps_outside_the_fast_view_uses_the_full_maximum() {
    let _t = turn();
    let loc = Located {
        corners: quad(100.0, 400.0, 700.0, 800.0),
        ..located()
    };
    let (f, r) = fast_run("default-full", req(1.0), loc);
    let args = args_of(&f);
    assert!(!args.contains("--mode"), "{args}");
    assert!(args.contains("--framerate 56.02"), "{args}");
    assert!(r.mode_note.unwrap().contains("default: fastest mode"));
}

#[test]
fn record_fast_roi_is_in_the_fast_frame() {
    let _t = turn();
    let rq = RecordRequest {
        fps: Some(100.0),
        crop: true,
        analyse: false,
        ..req(1.0)
    };
    let (f, _) = fast_run("fast-roi", rq, located());
    let args = args_of(&f);
    let roi: Vec<f32> = args
        .split("--roi ")
        .nth(1)
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap()
        .split(',')
        .map(|v| v.parse().unwrap())
        .collect();
    let want = [134.0 / 1536.0, 74.0 / 864.0, 1268.0 / 1536.0, 714.0 / 864.0];
    for (g, w) in roi.iter().zip(want) {
        assert!((g - w).abs() < 0.001, "{roi:?}");
    }
}

#[test]
fn record_auto_stays_full_at_or_below_the_full_maximum() {
    let _t = turn();
    for fps in [Some(30.0), Some(56.02)] {
        let rq = RecordRequest { fps, ..req(1.0) };
        let (f, r) = fast_run("auto-full", rq, located());
        let args = args_of(&f);
        assert!(!args.contains("--mode"), "{fps:?}: {args}");
        assert!(args.contains("--analysis 518,290,"), "{args}");
        assert!(r.mode_note.is_none());
    }
}

#[test]
fn record_full_is_kept_even_for_a_high_fps() {
    let _t = turn();
    let rq = RecordRequest {
        fps: Some(100.0),
        mode: ModeChoice::Full,
        ..req(1.0)
    };
    let (f, r) = fast_run("full", rq, located());
    assert!(!args_of(&f).contains("--mode"));
    assert!(r.mode_note.is_none());
}

#[test]
fn record_fast_without_fps_is_honoured() {
    let _t = turn();
    let rq = RecordRequest {
        mode: ModeChoice::Fast,
        ..req(1.0)
    };
    let (f, r) = fast_run("fast-nofps", rq, located());
    assert!(args_of(&f).contains("--mode fast"));
    assert!(r.mode_note.unwrap().contains("fast as asked"));
}

#[test]
fn record_screen_outside_the_fast_view_falls_back_with_a_message() {
    let _t = turn();
    // The left part of the frame: x 100..700 is cut off by the fast crop (from 384).
    for mode in [ModeChoice::Auto, ModeChoice::Fast] {
        let rq = RecordRequest {
            fps: Some(100.0),
            mode,
            ..req(1.0)
        };
        let loc = Located {
            corners: quad(100.0, 400.0, 700.0, 800.0),
            ..located()
        };
        let (f, r) = fast_run("outside", rq, loc);
        let args = args_of(&f);
        assert!(!args.contains("--mode"), "{args}");
        assert!(args.contains("--framerate 100.00"), "{args}");
        let n = r.mode_note.as_deref().unwrap();
        assert!(
            n.contains("outside the fast mode's field of view") && n.contains("full mode was used"),
            "{n}"
        );
        assert!(describe(&r).contains(n));
        // The analysed box is still in the full frame.
        assert!(r.analysis.unwrap()[0] < 384);
    }
}

#[test]
fn record_fast_with_the_screen_not_found_analyses_the_whole_fast_frame() {
    let _t = turn();
    let s = stream(10, None, true, true);
    let f = Fake::new("fast-nofind", &[("s.bin", &s)], "cat s.bin");
    let rq = RecordRequest {
        fps: Some(100.0),
        ..req(1.0)
    };
    let r = record_with(
        &rq,
        Some(Err(anyhow::anyhow!("no screen"))),
        &f.cvi(),
        &f.out(),
        &opts(),
    )
    .unwrap();
    assert!(args_of(&f).contains("--mode fast"));
    assert_eq!(r.analysis, Some([0, 0, 1536, 864]));
}

#[test]
fn record_choose_mode_without_a_fast_mode_says_so() {
    let (m, n) = choose_mode(ModeChoice::Fast, Some(100.0), None, None);
    assert!(m.is_none());
    assert!(n.unwrap().contains("only one sensor mode"));
    assert_eq!(
        choose_mode(ModeChoice::Auto, Some(100.0), None, None),
        (None, None)
    );
    let (m, n) = choose_mode(ModeChoice::Auto, None, None, None);
    assert!(m.is_none());
    assert!(n.unwrap().contains("default: fastest mode"));
}

/// Blocky random texture over the whole analysis picture, moved right by
/// `shift` pixels (the camera turned).
fn scene_luma(frame: u32, shift: u32) -> Vec<u8> {
    let mut v = Vec::with_capacity(AW as usize * AH as usize);
    for y in 0..AH as u32 {
        for x in 0..AW as u32 {
            let (bx, by) = ((x + 64 - shift) / 4, y / 4);
            let mut h = bx.wrapping_mul(0x9E37_79B1) ^ by.wrapping_mul(0x85EB_CA6B);
            h ^= h >> 15;
            h = h.wrapping_mul(0x2C1B_3C6D);
            h ^= h >> 13;
            let n = (x * 7919 + y * 104_729 + frame * 15_485_863) % 3;
            v.push((30 + h % 190 + n) as u8);
        }
    }
    v
}

/// The analysis thread's scene check on 60 frames that shift by 9 px for
/// the frames in `moved`, the screen in the middle 40 %.
fn scene_check(moved: std::ops::Range<u32>) -> SceneResult {
    let mut a = Analysis::new(None, Some([0.3, 0.3, 0.4, 0.4]));
    for i in 0..60 {
        let shift = if moved.contains(&i) { 9 } else { 0 };
        a.push(
            100 + i,
            5_000_000 + u64::from(i) * 33_333,
            AW.into(),
            AH.into(),
            scene_luma(i, shift),
        );
    }
    a.finish().scene.expect("scene check ran")
}

#[test]
fn record_scene_check_warns_about_a_move_that_stayed_not_one_that_returned() {
    // Moved at frame 20 and stayed: a warning naming the frame (checked
    // every SCENE_STEP-th frame: the first check after frame 20).
    let stayed = scene_check(20..60);
    let w = scene_warning(&stayed).unwrap_or_else(|| panic!("no warning: {stayed:?}"));
    assert!(
        w.contains("camera or scene moved at frame 120 (0.67 s)"),
        "{w}"
    );
    assert!(w.contains("stayed moved"), "{w}");
    // Shifted for a few frames and back: left to the glitch events.
    let back = scene_check(20..30);
    let (sum, _) = back.as_ref().unwrap();
    assert!(sum.returned && sum.first_moved.is_some(), "{sum:?}");
    assert_eq!(scene_warning(&back), None);
    // Nothing moved.
    assert_eq!(scene_warning(&scene_check(0..0)), None);
}

#[test]
fn record_reports_a_scene_check_it_could_not_do_and_writes_the_sidecar() {
    let _t = turn();
    // The real geometry: the analysis box is the screen plus a 5 % margin,
    // too little scene around it for the check, which says so instead of
    // claiming the camera stood still.
    let s = moving_stream(60, 20..60);
    let f = Fake::new("moved", &[("s.bin", &s)], "cat s.bin");
    let r = record_with(&req(2.0), Some(Ok(located())), &f.cvi(), &f.out(), &opts()).unwrap();
    assert!(
        !r.warnings
            .iter()
            .any(|w| w.contains("camera or scene moved")),
        "{:?}",
        r.warnings
    );
    let j: Value =
        serde_json::from_slice(&std::fs::read(r.dir.join("report.json")).unwrap()).unwrap();
    let nc = j["scene_motion"]["not_checked"]
        .as_str()
        .unwrap_or_default();
    assert!(
        nc.contains("too little scene around the screen"),
        "{}",
        j["scene_motion"]
    );
    assert_eq!(j["sidecar"], "video.json");
    assert_eq!(j["scores_csv"], "video.scores.csv");

    // The sidecar beside the MP4.
    let side = r.sidecar.as_ref().expect("sidecar");
    assert_eq!(side, &r.dir.join("video.json"));
    let meta = RecordMeta::read(side).unwrap();
    assert_eq!(meta.frames, r.mp4.frames);
    assert_eq!(meta.events.len(), r.report.as_ref().unwrap().events.len());
    assert_eq!(meta.sensor_mode, "2304x1296");
    assert_eq!(meta.exposure_us, Some(32_693));
    // The score CSV: header and one row per analysed frame.
    let csv = std::fs::read_to_string(r.scores_csv.as_ref().unwrap()).unwrap();
    assert_eq!(csv.lines().count(), 61);
}

/// A stream whose analysis frames shift by 9 px for frames in `moved`.
fn moving_stream(n: u32, moved: std::ops::Range<u32>) -> Vec<u8> {
    let aus = access_units();
    let mut s = tvr1(TYPE_INFO, 0, 0, &info_json());
    for i in 0..n {
        let pts = 5_000_000 + u64::from(i) * 33_333;
        s.extend(tvr1(TYPE_AU, 100 + i, pts, &aus[i as usize % aus.len()]));
        let shift = if moved.contains(&i) { 9 } else { 0 };
        s.extend(analysis(100 + i, pts, AW, AH, &scene_luma(i, shift)));
    }
    s.extend(tvr1(
        TYPE_END,
        0,
        0,
        format!(r#"{{"frames":{n},"dropped":0,"encoder_errors":0}}"#).as_bytes(),
    ));
    s
}

/// The fast mode of the fake recorder: frame 1536x864 at (384,216) of a
/// 2304x1296 frame, so the box it can see is x 384..1920, y 216..1080.
fn fm() -> FastMode {
    FastMode {
        frame: (1536, 864),
        origin: (384, 216),
        full_max_fps: 56.0,
        max_fps: 120.0,
    }
}

#[test]
fn record_choose_mode_uses_the_fast_view_up_to_its_edges_and_not_past_them() {
    let fast = |b: [u32; 4]| choose_mode(ModeChoice::Fast, Some(100.0), Some(fm()), Some(b)).0;
    // Touching every edge exactly is still inside.
    assert_eq!(fast([384, 216, 1536, 864]), Some(fm()));
    assert_eq!(fast([500, 300, 600, 400]), Some(fm()));
    assert_eq!(fast([385, 217, 1534, 862]), Some(fm()));
    // One pixel past each edge falls back to the full mode, and says why.
    for b in [
        [383, 216, 1536, 864],
        [384, 215, 1536, 864],
        [384, 216, 1537, 864],
        [384, 216, 1536, 865],
        [1900, 300, 100, 100],
        [500, 1000, 100, 100],
    ] {
        let (m, n) = choose_mode(ModeChoice::Fast, Some(100.0), Some(fm()), Some(b));
        assert!(m.is_none(), "{b:?}");
        assert!(
            n.unwrap()
                .contains("reaches outside the fast mode's field of view"),
            "{b:?}"
        );
    }
    // The wide frame itself, with no screen at all, picks the fast mode.
    assert_eq!(
        choose_mode(ModeChoice::Fast, Some(100.0), Some(fm()), None).0,
        Some(fm())
    );
}

#[test]
fn record_hw_root_is_the_root_unless_the_variable_names_a_tree() {
    let _t = turn();
    let old = std::env::var_os("TAILVISION_HW_ROOT");
    unsafe { std::env::remove_var("TAILVISION_HW_ROOT") };
    assert_eq!(hw_root(), PathBuf::from("/"));
    unsafe { std::env::set_var("TAILVISION_HW_ROOT", "") };
    assert_eq!(hw_root(), PathBuf::from("/"));
    unsafe { std::env::set_var("TAILVISION_HW_ROOT", "/fake/tree") };
    assert_eq!(hw_root(), PathBuf::from("/fake/tree"));
    match old {
        Some(v) => unsafe { std::env::set_var("TAILVISION_HW_ROOT", v) },
        None => unsafe { std::env::remove_var("TAILVISION_HW_ROOT") },
    }
}

#[test]
fn record_runnable_takes_executable_files_and_path_names_only() {
    let f = Fake::new("runnable", &[("data", b"x")], "true");
    let prog = f.script.to_string_lossy().into_owned();
    assert!(runnable(&prog));
    // A file without the execute bits, a directory, and a missing path.
    let data = f.dir.join("data");
    std::fs::set_permissions(&data, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert!(!runnable(&data.to_string_lossy()));
    assert!(!runnable(&f.dir.to_string_lossy()));
    assert!(!runnable(&f.dir.join("missing").to_string_lossy()));
    // A bare name is looked up on PATH.
    assert!(runnable("sh"));
    assert!(!runnable("tailvision-no-such-program"));
}

#[test]
fn record_startup_cleanup_removes_partials_and_the_directories_they_empty() {
    let f = Fake::new("cleanup", &[], "true");
    let dir = f.dir.join("rec");
    let mk = |sub: &str, files: &[&str]| {
        let d = if sub.is_empty() {
            dir.clone()
        } else {
            dir.join(sub)
        };
        std::fs::create_dir_all(&d).unwrap();
        for n in files {
            std::fs::write(d.join(n), b"x").unwrap();
        }
    };
    mk("", &["stray.part", "keep.txt"]);
    mk("20251219-112233-042", &["video.mp4.part"]);
    mk("20251219-112233-043", &["video.mp4.part", "report.json"]);
    mk("20251219-112233-044", &["video.mp4"]);
    mk("not-a-recording", &["x.part"]);
    std::fs::write(dir.join("20251219-112233-045"), b"a file, not a directory").unwrap();
    let done = startup_cleanup(&dir);
    let removed: Vec<&String> = done
        .iter()
        .filter(|l| l.starts_with("removed partial recording file "))
        .collect();
    assert_eq!(removed.len(), 3, "{done:?}");
    for want in ["stray.part", "042/video.mp4.part", "043/video.mp4.part"] {
        assert!(
            removed.iter().any(|l| l.ends_with(want)),
            "{want}: {done:?}"
        );
    }
    // Only those: nothing else of the temp tree was named.
    assert_eq!(done.len(), 3, "{done:?}");
    assert!(!dir.join("stray.part").exists() && dir.join("keep.txt").exists());
    // Emptied by the cleanup: gone. Still holding something: kept.
    assert!(!dir.join("20251219-112233-042").exists());
    assert!(dir.join("20251219-112233-043/report.json").exists());
    assert!(!dir.join("20251219-112233-043/video.mp4.part").exists());
    assert!(dir.join("20251219-112233-044/video.mp4").exists());
    assert!(dir.join("not-a-recording/x.part").exists());
    assert!(dir.join("20251219-112233-045").is_file());
}

#[test]
fn record_ignores_an_fps_that_is_not_a_positive_finite_number() {
    let _t = turn();
    for (i, bad) in [0.0, -30.0, f32::INFINITY, f32::NAN]
        .into_iter()
        .enumerate()
    {
        let rq = RecordRequest {
            fps: Some(bad),
            ..req(1.0)
        };
        let (f, _) = fast_run(&format!("badfps{i}"), rq, located());
        let args = args_of(&f);
        // As with no fps at all: the fast mode at its own maximum.
        assert!(args.contains("--mode fast"), "{bad}: {args}");
        assert!(args.contains("--framerate 120.12"), "{bad}: {args}");
    }
    // A small positive one is kept.
    let rq = RecordRequest {
        fps: Some(0.5),
        ..req(1.0)
    };
    let (f, _) = fast_run("tinyfps", rq, located());
    assert!(args_of(&f).contains("--framerate 0.50"), "{}", args_of(&f));
}

/// The stream of `stream` with only the 40x30 patch at (60,45) of the
/// analysis picture inverted in frame `glitch`.
fn patch_stream(n: u32, glitch: u32) -> Vec<u8> {
    let aus = access_units();
    let mut s = tvr1(TYPE_INFO, 0, 0, &info_json());
    for i in 0..n {
        let pts = 5_000_000 + u64::from(i) * 33_333;
        s.extend(tvr1(TYPE_AU, 100 + i, pts, &aus[i as usize % aus.len()]));
        let mut l = screen_luma(i, None);
        if i == glitch {
            let inv = screen_luma(i, Some(i));
            for y in 45..75usize {
                for x in 60..100usize {
                    l[y * AW as usize + x] = inv[y * AW as usize + x];
                }
            }
        }
        s.extend(analysis(100 + i, pts, AW, AH, &l));
    }
    s.extend(tvr1(
        TYPE_END,
        0,
        0,
        format!(r#"{{"frames":{n},"dropped":0,"encoder_errors":0}}"#).as_bytes(),
    ));
    s
}

#[test]
fn record_partial_glitch_reports_the_box_it_covers_in_the_cameras_pixels() {
    let _t = turn();
    let s = patch_stream(60, 30);
    let f = Fake::new("patch", &[("s.bin", &s)], "cat s.bin");
    let rq = RecordRequest {
        fps: Some(30.0),
        ..req(2.0)
    };
    let r = record_with(&rq, Some(Ok(located())), &f.cvi(), &f.out(), &opts()).unwrap();
    assert_eq!(r.analysis, Some([518, 290, 1268, 714]));
    assert_eq!(r.events.len(), 1, "{:?}", r.events);
    let e = &r.events[0];
    assert_eq!((e.frame, e.frames), (130, 1));
    // The 40x30 patch at (60,45) of the 160x120 picture, on the 4x4 grid
    // of the area finder, scaled by 1268/160 and 714/120.
    assert_eq!(e.area_box, Some([476, 238, 317, 238]));
    let a = e.area_fraction.unwrap();
    assert!((a - 1.0 / 12.0).abs() < 1e-4, "{a}");
    // The same in the sidecar, with the duration in seconds, and in the
    // reply's video facts (ms and s, not µs).
    let j: Value =
        serde_json::from_slice(&std::fs::read(r.dir.join("video.json")).unwrap()).unwrap();
    assert_eq!(
        j["events"][0]["area"],
        serde_json::json!([476, 238, 317, 238])
    );
    assert!((j["duration_s"].as_f64().unwrap() - 1.999_977).abs() < 1e-5);
    let rep = reply_report(&r);
    assert!((rep.video.duration_s - 1.999_977).abs() < 1e-6);
    assert!((rep.video.exposure_ms.unwrap() - 32.693).abs() < 1e-9);
    assert!((rep.video.frame_interval_ms.unwrap() - 33.333).abs() < 1e-9);
    assert_eq!(rep.video.fps_requested, Some(30.0));
    assert_eq!(rep.analysis.unwrap().region, "box 518,290 1268x714");
}

/// The first recorded glitch of `patch_stream`, as the finder reports it.
fn patch_event() -> glitch::Event {
    let s = patch_stream(60, 30);
    let f = Fake::new("patch-ev", &[("s.bin", &s)], "cat s.bin");
    let rq = RecordRequest {
        fps: Some(30.0),
        ..req(2.0)
    };
    let r = record_with(&rq, Some(Ok(located())), &f.cvi(), &f.out(), &opts()).unwrap();
    r.report.unwrap().events.remove(0)
}

#[test]
fn record_event_box_maps_the_affected_cells_or_falls_back_to_the_classification() {
    let _t = turn();
    let e = patch_event();
    let an = Some([518, 290, 1268, 714]);
    assert_eq!(e.stills[1].dimensions(), (160, 120));
    let (b, a) = event_box(&e, an);
    assert_eq!(b, Some([476, 238, 317, 238]));
    assert!((a - 1.0 / 12.0).abs() < 1e-4, "{a}");
    // Without the analysed box, picture pixels.
    let (b, _) = event_box(&e, None);
    assert_eq!(b, Some([60, 40, 40, 40]));

    let mut fb = e.clone();
    fb.classification.bbox = glitch::Rect {
        x: 10,
        y: 20,
        w: 30,
        h: 40,
    };
    fb.classification.area = 0.25;
    // Stills that disagree in size: the classification's box and area.
    fb.stills[0] = GrayImage::new(10, 10);
    assert_eq!(event_box(&fb, an), (Some([79, 119, 238, 238]), 0.25));
    assert_eq!(event_box(&fb, None), (Some([10, 20, 30, 40]), 0.25));
    fb.stills[2] = GrayImage::new(10, 10);
    fb.stills[0] = e.stills[0].clone();
    assert_eq!(event_box(&fb, an).0, Some([79, 119, 238, 238]));
    // A box without area has no box; a tiny one stays one pixel.
    fb.classification.bbox.w = 0;
    assert_eq!(event_box(&fb, an).0, None);
    fb.classification.bbox = glitch::Rect {
        x: 0,
        y: 0,
        w: 1,
        h: 1,
    };
    assert_eq!(event_box(&fb, Some([0, 0, 10, 6])).0, Some([0, 0, 1, 1]));
    fb.classification.bbox = glitch::Rect {
        x: 0,
        y: 0,
        w: 3,
        h: 0,
    };
    assert_eq!(event_box(&fb, None).0, None);
    // Empty stills, with an analysed box: no division by the empty size.
    let mut empty = e.clone();
    empty.stills = [
        GrayImage::new(0, 0),
        GrayImage::new(0, 0),
        GrayImage::new(0, 0),
    ];
    empty.classification.bbox = glitch::Rect {
        x: 2,
        y: 3,
        w: 4,
        h: 5,
    };
    assert_eq!(event_box(&empty, an).0, Some([2, 3, 4, 5]));
    // Nothing changed between the three stills: no affected cell, so the
    // classification's box.
    let mut same = e.clone();
    same.stills = [
        e.stills[0].clone(),
        e.stills[0].clone(),
        e.stills[0].clone(),
    ];
    same.classification.bbox = glitch::Rect {
        x: 8,
        y: 12,
        w: 16,
        h: 24,
    };
    same.classification.area = 0.5;
    assert_eq!(event_box(&same, None), (Some([8, 12, 16, 24]), 0.5));
}

#[test]
fn record_ids_follow_the_calendar_across_centuries() {
    for (secs, id) in [
        (946_684_798u64, "19991231-235958-007"),
        (951_955_198, "20000301-235958-007"),
        (978_307_198, "20001231-235958-007"),
        (983_491_198, "20010301-235958-007"),
        (2_147_558_398, "20380119-235958-007"),
        (4_102_444_798, "20991231-235958-007"),
        (4_107_542_398, "21000228-235958-007"),
        (4_107_628_798, "21000301-235958-007"),
        (13_569_465_598, "23991231-235958-007"),
        (13_574_649_598, "24000229-235958-007"),
    ] {
        let t = UNIX_EPOCH + Duration::from_millis(secs * 1000 + 7);
        assert_eq!(recording_id(t), id);
    }
}

#[test]
fn record_new_directories_in_the_same_millisecond_get_a_suffix() {
    let f = Fake::new("newdir", &[], "true");
    let dir = f.dir.join("rec");
    std::fs::create_dir_all(&dir).unwrap();
    let mut made = Vec::new();
    for _ in 0..40 {
        let (id, p) = new_recording_dir(&dir).unwrap();
        assert!(is_recording_id(&id), "{id}");
        assert_eq!(p, dir.join(&id));
        assert!(p.is_dir());
        made.push(id);
    }
    let mut uniq = made.clone();
    uniq.sort();
    uniq.dedup();
    assert_eq!(uniq.len(), 40, "{made:?}");
    // The same moment again and again takes the -1, -2 ... names.
    assert!(made.iter().any(|i| i.len() > 19), "{made:?}");
    // A path that cannot be made is an error, not a retry.
    let blocker = f.dir.join("file");
    std::fs::write(&blocker, b"x").unwrap();
    assert!(new_recording_dir(&blocker).is_err());
}

#[test]
fn record_event_jpeg_panels_keep_their_rows() {
    // A vertical ramp: panel row r holds source row r / k.
    let ramp = GrayImage::from_fn(100, 60, |_, y| image::Luma([(y * 4) as u8]));
    let jpeg = event_jpeg(&[ramp.clone(), ramp.clone(), ramp]).unwrap();
    let img = image::load_from_memory(&jpeg).unwrap().to_luma8();
    for (row, want) in [(0u32, 0i32), (100, 80), (225, 180), (299, 236)] {
        let got = i32::from(img.get_pixel(250, row).0[0]);
        assert!((got - want).abs() < 8, "row {row}: {got} vs {want}");
    }
    // A horizontal ramp: panel column c holds source column c / k.
    let ramp = GrayImage::from_fn(100, 60, |x, _| image::Luma([(x * 2) as u8]));
    let jpeg = event_jpeg(&[ramp.clone(), ramp.clone(), ramp]).unwrap();
    let img = image::load_from_memory(&jpeg).unwrap().to_luma8();
    for (col, want) in [(5u32, 2i32), (250, 100), (495, 196)] {
        let got = i32::from(img.get_pixel(col, 150).0[0]);
        assert!((got - want).abs() < 8, "col {col}: {got} vs {want}");
    }
}

#[test]
fn record_analysis_rows_carry_time_drops_mean_and_change() {
    let f = Fake::new("rows", &[], "true");
    let csv = f.dir.join("scores.csv");
    let w = ScoreCsvWriter::create(&csv, &SCORE_COLUMNS).unwrap();
    let mut a = Analysis::new(Some(w), None);
    let px = |v: u8| vec![v; 8 * 4];
    // seq 10, 11 (none dropped), 14 (2 dropped), 14 again, then back to 3
    // and 4: neither a repeat nor a step back is a drop.
    let frames: [(u32, u64, u8); 6] = [
        (10, 1_000_000, 10),
        (11, 1_040_000, 30),
        (14, 1_160_000, 30),
        (14, 1_200_000, 50),
        (3, 1_240_000, 50),
        (4, 1_280_000, 70),
    ];
    for (seq, pts, v) in frames {
        a.push(seq, pts, 8, 4, px(v));
    }
    let done = a.finish();
    assert!(done.csv_error.is_none());
    let path = done.csv.unwrap().finish().unwrap();
    let text = std::fs::read_to_string(path).unwrap();
    let rows: Vec<Vec<f64>> = text
        .lines()
        .skip(1)
        .map(|l| {
            l.split(',')
                .filter(|v| !v.is_empty())
                .map(|v| v.parse().unwrap())
                .collect()
        })
        .collect();
    let want: [[f64; 5]; 6] = [
        [10.0, 0.0, 0.0, 10.0, 0.0],
        [11.0, 40.0, 0.0, 30.0, 20.0],
        [14.0, 160.0, 2.0, 30.0, 0.0],
        [14.0, 200.0, 0.0, 50.0, 20.0],
        [3.0, 240.0, 0.0, 50.0, 0.0],
        [4.0, 280.0, 0.0, 70.0, 20.0],
    ];
    assert_eq!(rows.len(), 6, "{text}");
    for (g, w) in rows.iter().zip(want) {
        for (a, b) in g.iter().zip(w) {
            assert!((a - b).abs() < 1e-3, "{g:?} vs {w:?}\n{text}");
        }
    }
}

#[test]
fn record_analysis_keeps_a_frame_only_when_it_is_whole() {
    let mut a = Analysis::new(None, None);
    a.push(1, 1_000, 8, 4, vec![9; 32]);
    // Short (cut off) and empty pictures are analysed but not kept.
    a.push(2, 2_000, 8, 4, vec![9; 20]);
    a.push(3, 3_000, 0, 0, Vec::new());
    a.push(4, 4_000, 8, 4, vec![200; 40]);
    let done = a.finish();
    assert!(done.report.is_some());
    let kept = |seq| done.frames.get(seq).is_some();
    assert!(kept(1) && kept(4), "whole frames are kept");
    assert!(!kept(2) && !kept(3), "short or empty frames are not");
}

#[test]
fn record_scene_regions_are_the_fractions_of_the_picture() {
    let run = |reg: [f32; 4]| {
        let mut a = Analysis::new(None, Some(reg));
        for i in 0..9 {
            let pts = 5_000_000 + u64::from(i) * 33_333;
            a.push(100 + i, pts, AW.into(), AH.into(), scene_luma(i, 0));
        }
        a.finish().scene.expect("scene check ran")
    };
    // Wide and tall regions with room around them.
    for reg in [
        [0.3, 0.3, 0.6, 0.4],
        [0.3, 0.3, 0.4, 0.6],
        [0.2, 0.2, 0.5, 0.5],
    ] {
        let (sum, seqs) = run(reg).unwrap_or_else(|e| panic!("{reg:?}: {e}"));
        assert_eq!((sum.frames, seqs.len()), (3, 3), "{reg:?}");
    }
    // Almost the whole picture: 8 px of scene on each side is 1 cell.
    let e = run([0.05, 0.05, 0.9, 0.9]).unwrap_err();
    assert!(e.contains("1 grid cell(s) of 3 px"), "{e}");
}
/// An in-process recorder that sends 5 fixture access units after the
/// info record `info`, then ends.
struct Scripted {
    info: Value,
}

impl Recorder for Scripted {
    fn name(&self) -> &str {
        "scripted"
    }
    fn frame(&self) -> (u32, u32) {
        FRAME
    }
    fn run(&self, _: &Plan, sink: &mut dyn FnMut(RecEvent) -> Result<()>) -> Result<RunEnd> {
        sink(RecEvent::Info(self.info.clone()))?;
        for (i, au) in access_units().into_iter().take(5).enumerate() {
            sink(RecEvent::AccessUnit {
                seq: i as u32,
                pts_us: 5_000_000 + i as u64 * 33_333,
                data: au,
            })?;
        }
        sink(RecEvent::End(serde_json::json!({"frames": 5})))?;
        Ok(RunEnd {
            stream: Ok(()),
            status: None,
            stderr: String::new(),
            timed_out: false,
        })
    }
}

#[test]
fn record_checks_the_streams_level_and_profile_against_the_claim() {
    let _t = turn();
    let run = |name: &str, extra: Value| {
        let mut info = serde_json::json!({"width": 64, "height": 48, "fps": 30.0});
        for (k, v) in extra.as_object().unwrap() {
            info[k] = v.clone();
        }
        let f = Fake::new(name, &[], "true");
        let rq = RecordRequest {
            analyse: false,
            fps: Some(30.0),
            ..req(1.0)
        };
        record_with(&rq, None, &Scripted { info }, &f.out(), &opts())
            .unwrap()
            .warnings
    };
    let level = |w: &[String]| w.iter().find(|m| m.contains("level")).cloned();
    // The stream's own level is what an unclaimed one is compared with.
    assert_eq!(level(&run("lv-none", serde_json::json!({}))), None);
    // A text level is a version number, x10; a number is the idc.
    let off = level(&run("lv-str", serde_json::json!({"level": "9.9"}))).expect("string level");
    assert!(off.contains("!= claimed 99"), "{off}");
    let off = level(&run("lv-num", serde_json::json!({"level": 99}))).expect("numeric level");
    assert!(off.contains("!= claimed 99"), "{off}");
    let off = level(&run("lv-one", serde_json::json!({"level": "1.3"}))).expect("level 1.3");
    assert!(off.contains("!= claimed 13"), "{off}");
    // A level that is not a number is no claim at all.
    assert_eq!(
        level(&run("lv-bad", serde_json::json!({"level": "x"}))),
        None
    );
    // rpicam-vid is asked for High, which the fixture is: no mismatch.
    for (name, extra) in [
        ("prof", serde_json::json!({"backend": "rpicam-vid"})),
        ("prof2", serde_json::json!({})),
    ] {
        let w = run(name, extra);
        assert!(!w.iter().any(|m| m.contains("profile")), "{w:?}");
    }
}

#[test]
fn record_describe_judges_the_gap_between_exposures() {
    let _t = turn();
    let line = |name: &str, exp: f64, margin: f64| {
        let info = serde_json::json!({
            "width": 64, "height": 48, "fps": 30.0, "frame_period_us": 33_333.0,
            "exposure_us": exp, "exposure_margin_us": margin, "mode": "m",
        });
        let f = Fake::new(name, &[], "true");
        let rq = RecordRequest {
            analyse: false,
            fps: Some(30.0),
            ..req(1.0)
        };
        let r = record_with(&rq, None, &Scripted { info }, &f.out(), &opts()).unwrap();
        let d = describe(&r);
        d.lines()
            .find(|l| l.starts_with("camera:"))
            .unwrap()
            .to_string()
    };
    const NO_GAP: &str = "no gap between exposures that a one-frame event could fall into";
    // Gaps of 333 us and exactly 1000 us are small enough on their own.
    assert!(line("gap-a", 33_000.0, 0.0).ends_with(NO_GAP));
    assert!(line("gap-b", 32_333.0, 0.0).ends_with(NO_GAP));
    // 1333 us is a gap, unless the recorder's own margin explains it.
    let l = line("gap-c", 32_000.0, 0.0);
    assert!(l.contains("a 1.3 ms gap between exposures"), "{l}");
    assert!(
        l.contains("exposure 32.0 ms = 96% of the frame period"),
        "{l}"
    );
    assert!(line("gap-d", 32_000.0, 1_133.0).ends_with(NO_GAP));
    let l = line("gap-e", 32_000.0, 1_132.0);
    assert!(l.contains("a 1.3 ms gap"), "{l}");
    // A gap that is large with a margin that is not.
    let l = line("gap-f", 20_000.0, 2_000.0);
    assert!(l.contains("a 13.3 ms gap"), "{l}");
}

#[test]
fn record_describe_explains_the_stills_only_when_there_are_some() {
    let _t = turn();
    let f = Fake::new("stills", &[("s.bin", &patch_stream(60, 30))], "cat s.bin");
    let rq = RecordRequest {
        fps: Some(30.0),
        ..req(2.0)
    };
    let mut r = record_with(&rq, Some(Ok(located())), &f.cvi(), &f.out(), &opts()).unwrap();
    let with = describe(&r);
    assert!(with.contains("glitch-1.jpg"), "{with}");
    assert!(with.contains("(each glitch-N.jpg: before | glitch | after | difference;"));
    r.stills.clear();
    r.sheets.clear();
    let without = describe(&r);
    assert!(!without.contains("each glitch-N.jpg"), "{without}");
    assert!(
        without.trim_end().ends_with("video.scores.csv"),
        "{without}"
    );
}

#[test]
fn record_exposure_plan_starts_from_the_locked_shutter_and_gain() {
    let _t = turn();
    let run = |name: &str, shutter: Option<u32>, gain: Option<f32>| {
        let s = stream(5, None, false, true);
        let f = Fake::new(name, &[("s.bin", &s)], "cat s.bin");
        let mut rq = RecordRequest {
            analyse: false,
            fps: Some(30.0),
            ..req(1.0)
        };
        rq.screen.shot.backend = Backend::Csi {
            settle: Duration::ZERO,
            autofocus: false,
            lock: Some(crate::libcamera::CameraLock {
                lens_position: None,
                shutter_us: shutter,
                gain,
                awb_gains: None,
            }),
            extra_args: Vec::new(),
        };
        record_with(&rq, None, &f.cvi(), &f.out(), &opts())
            .unwrap()
            .warnings
    };
    // 10 ms at gain 2 against a 32.7 ms exposure: gain 0.61 would match.
    let w = run("lock-both", Some(10_000), Some(2.0));
    assert_eq!(w.len(), 1, "{w:?}");
    assert!(
        w[0].contains("overexposed") && w[0].contains("gain 0.61"),
        "{w:?}"
    );
    // Half a lock is not used: the recorder's own first frame is.
    assert!(run("lock-shutter", Some(10_000), None).is_empty());
    assert!(run("lock-gain", None, Some(2.0)).is_empty());
}

#[test]
fn record_without_a_frame_says_how_the_recorder_ended() {
    let _t = turn();
    let mut s = tvr1(TYPE_INFO, 0, 0, &info_json());
    s.extend(tvr1(TYPE_END, 0, 0, br#"{"frames":0}"#));
    let msg = |name: &str, code: i32| {
        let f = Fake::new(name, &[("s.bin", &s)], &format!("cat s.bin\nexit {code}"));
        let e = record_with(&req(1.0), None, &f.cvi(), &f.out(), &opts()).unwrap_err();
        format!("{e:#}")
    };
    let m = msg("noframe-0", 0);
    assert!(m.contains("exited without a frame"), "{m}");
    assert!(
        !m.contains("failed (") && m.ends_with("the camera is free again"),
        "{m}"
    );
    let m = msg("noframe-2", 2);
    assert!(m.contains("failed (exit status: 2)"), "{m}");
    assert!(!m.contains("exited without a frame"), "{m}");
}

#[test]
fn record_warns_of_a_failed_exit_after_frames_and_not_of_a_clean_one() {
    let _t = turn();
    let st = stream(5, None, false, true);
    let warns = |name: &str, tail: &str| {
        let f = Fake::new(name, &[("s.bin", &st)], &format!("cat s.bin\n{tail}"));
        let rq = RecordRequest {
            analyse: false,
            ..req(1.0)
        };
        record_with(&rq, None, &f.cvi(), &f.out(), &opts())
            .unwrap()
            .warnings
    };
    let w = warns("exit3", "echo boom >&2\nexit 3");
    assert_eq!(w.len(), 1, "{w:?}");
    assert!(w[0].ends_with("exited with exit status: 3: boom"), "{w:?}");
    let w = warns("exit3q", "exit 3");
    assert!(w[0].ends_with("exited with exit status: 3"), "{w:?}");
    assert!(warns("exit0", "echo chatter >&2\nexit 0").is_empty());
}

#[test]
fn record_screen_box_follows_the_edges_a_lens_bends() {
    let lens = crate::lens::IMX708_WIDE.at(FRAME.0, FRAME.1, None);
    // A wide screen, undistorted, near the left of the frame: its edges
    // bend outwards of the corners' own box once the lens acts on them.
    let corners = quad(150.0, 200.0, 1100.0, 1100.0);
    let l = Located {
        corners,
        lens: Some(lens),
        ..located()
    };
    let [x, y, w, h] = screen_box(&l, FRAME);
    let (mut lo, mut hi) = ((f32::MAX, f32::MAX), (f32::MIN, f32::MIN));
    let mut corner_lo = (f32::MAX, f32::MAX);
    let mut corner_hi = (f32::MIN, f32::MIN);
    let c = l.corners.0;
    for i in 0..4 {
        let (a, b) = (c[i], c[(i + 1) % 4]);
        for k in 0..8 {
            let t = k as f32 / 8.0;
            let p = lens.distort((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
            lo = (lo.0.min(p.0), lo.1.min(p.1));
            hi = (hi.0.max(p.0), hi.1.max(p.1));
            if k == 0 {
                corner_lo = (corner_lo.0.min(p.0), corner_lo.1.min(p.1));
                corner_hi = (corner_hi.0.max(p.0), corner_hi.1.max(p.1));
            }
        }
    }
    // The test is only worth something if an edge point lies beyond every
    // corner.
    assert!(
        lo.0 < corner_lo.0 - 1.0
            || lo.1 < corner_lo.1 - 1.0
            || hi.0 > corner_hi.0 + 1.0
            || hi.1 > corner_hi.1 + 1.0,
        "{lo:?} {hi:?} vs {corner_lo:?} {corner_hi:?}"
    );
    assert!(
        (x as f32) <= lo.0
            && (y as f32) <= lo.1
            && ((x + w) as f32) >= hi.0
            && ((y + h) as f32) >= hi.1,
        "{:?} misses {lo:?}..{hi:?}",
        [x, y, w, h]
    );
    // And not much more than the margin of 5 % of the box around it.
    assert!((w as f32) < (hi.0 - lo.0) * 1.1 + 8.0, "{w}");
    assert!((h as f32) < (hi.1 - lo.1) * 1.1 + 8.0, "{h}");
}

#[test]
fn record_screen_box_without_finite_corners_is_the_whole_frame() {
    let n = f32::NAN;
    let whole = [0, 0, FRAME.0, FRAME.1];
    for corners in [
        quad(n, n, n, n),
        quad(n, 10.0, n, 20.0),
        quad(10.0, n, 20.0, n),
    ] {
        let l = Located {
            corners,
            ..located()
        };
        assert_eq!(screen_box(&l, FRAME), whole);
    }
    // A single point is a box (the smallest, 32x32, on even pixels).
    let l = Located {
        corners: quad(500.0, 400.0, 500.0, 400.0),
        ..located()
    };
    let [x, y, w, h] = screen_box(&l, FRAME);
    assert_eq!((w, h), (32, 32));
    assert!(
        x <= 500 && 500 < x + w && y <= 400 && 400 < y + h,
        "{x},{y}"
    );
    // A box 1000x400 px gets 5 % of margin: 50 px and 20 px.
    let l = Located {
        corners: quad(500.0, 400.0, 1500.0, 800.0),
        ..located()
    };
    assert_eq!(screen_box(&l, FRAME), [450, 380, 1100, 440]);
}

#[test]
fn record_scene_region_is_the_box_less_its_margin() {
    // BOX_MARGIN 0.05: m = 0.05 / 1.1 and the region spans 1 - 2m.
    let m = 0.05_f32 / 1.1;
    let r = scene_region(true, true).expect("located and analysed");
    let want = [m, m, 1.0 - 2.0 * m, 1.0 - 2.0 * m];
    for (got, want) in r.iter().zip(want) {
        assert!((got - want).abs() < 1e-6, "{r:?}");
    }
    // Absolute anchors, so a swapped operator cannot hide behind the formula.
    assert!((r[0] - 0.045_454_5).abs() < 1e-6, "{r:?}");
    assert!((r[2] - 0.909_090_9).abs() < 1e-6, "{r:?}");
    // The margin box [m, 1 - m] maps back onto the screen box at the margin.
    assert!(((r[0] + r[2] + r[0]) - 1.0).abs() < 1e-6, "{r:?}");
}

#[test]
fn record_scene_region_needs_both_a_located_screen_and_analysis() {
    assert_eq!(scene_region(false, true), None);
    assert_eq!(scene_region(true, false), None);
    assert_eq!(scene_region(false, false), None);
}

/// The scene check on `n` flat frames of `levels[i]`, the screen in the
/// middle 40 % (checked frames 0, 4, 8, ...).
fn flat_scene_check(levels: &[u8]) -> SceneResult {
    let mut a = Analysis::new(None, Some([0.3, 0.3, 0.4, 0.4]));
    for (i, v) in levels.iter().enumerate() {
        let pts = 1_000_000 + i as u64 * 33_333;
        a.push(
            i as u32,
            pts,
            AW.into(),
            AH.into(),
            vec![*v; AW as usize * AH as usize],
        );
    }
    a.finish().scene.expect("scene check ran")
}

#[test]
fn record_scene_check_of_a_flat_scene_says_it_is_too_flat_to_tell() {
    // Checked frames 0, 4 and 8: 100, then 140 twice. Nothing to match a
    // shift on (every offset differs by the same 40), so confidence 0 for
    // each of them and the first frame's 1.0 does not count.
    let e = flat_scene_check(&[100, 100, 100, 100, 140, 140, 140, 140, 140]).unwrap_err();
    assert!(e.contains("too flat to measure a shift"), "{e}");
    // One checked frame only: nothing was asked of the check, no error.
    let (sum, seqs) = flat_scene_check(&[100, 140, 140, 140]).unwrap();
    assert_eq!((sum.frames, seqs.len()), (1, 1));
    // Two checked frames, the second the same picture: measurable (1.0).
    let (sum, seqs) = flat_scene_check(&[100, 100, 100, 100, 100]).unwrap();
    assert_eq!((sum.frames, seqs.len()), (2, 2));
}

#[test]
fn record_scene_region_width_and_height_set_the_thinnest_side() {
    let run = |reg: [f32; 4]| {
        let mut a = Analysis::new(None, Some(reg));
        for i in 0..5 {
            let pts = 5_000_000 + u64::from(i) * 33_333;
            a.push(100 + i, pts, AW.into(), AH.into(), scene_luma(i, 0));
        }
        a.finish().scene.expect("scene check ran")
    };
    // Only the right side is thin (160 - 32 - 120 = 8 px, 1 cell).
    let e = run([0.2, 0.2, 0.75, 0.5]).unwrap_err();
    assert!(e.contains("1 grid cell(s) of 3 px"), "{e}");
    // Only the bottom is thin (120 - 24 - 90 = 6 px, 1 cell).
    let e = run([0.2, 0.2, 0.5, 0.75]).unwrap_err();
    assert!(e.contains("1 grid cell(s) of 3 px"), "{e}");
    // Exactly the 2 cells needed (10 px: 3 cells less the grown one).
    let (sum, _) = run([0.0625, 0.1, 0.5, 0.5]).unwrap();
    assert_eq!(sum.frames, 2);
}

#[test]
fn record_analysis_counts_a_forward_jump_as_drops_up_to_half_the_sequence_space() {
    let f = Fake::new("halfseq", &[], "true");
    let csv = f.dir.join("scores.csv");
    let w = ScoreCsvWriter::create(&csv, &SCORE_COLUMNS).unwrap();
    let mut a = Analysis::new(Some(w), None);
    // A jump of 2^31 - 1 is forward (2^31 - 2 dropped); a jump of exactly
    // 2^31 is as likely backwards and counts as none.
    let seqs: [u32; 3] = [0, (1 << 31) - 1, (1 << 31) - 1 + (1 << 31)];
    for (i, seq) in seqs.into_iter().enumerate() {
        a.push(seq, 1_000_000 + i as u64 * 40_000, 8, 4, vec![5; 32]);
    }
    let done = a.finish();
    let text = std::fs::read_to_string(done.csv.unwrap().finish().unwrap()).unwrap();
    let drops: Vec<f64> = text
        .lines()
        .skip(1)
        .map(|l| l.split(',').nth(2).unwrap().parse().unwrap())
        .collect();
    assert_eq!(drops, [0.0, f64::from((1u32 << 31) - 2), 0.0], "{text}");
}
