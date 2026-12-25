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
