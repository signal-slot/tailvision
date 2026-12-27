// SPDX-License-Identifier: MIT
//! Peak heap of one 2304x1296 frame through the debug/warp path
//! (docs/debug-peak-memory.md, handoff 1 of docs/lichee-load-rss.md).
//!
//! `pipeline::take_debug` and `pipeline::take_screen` start with
//! `capture::take_shot`, which needs a camera, so this harness runs the
//! stages after the capture itself, in the same order and with the same
//! calls as src/pipeline.rs and the MCP reply in src/main.rs
//! (`image_result`), on a real tailvision-02 frame (tests/fixtures/tv02_01.jpg,
//! the camera's own 2304x1296 JPEG bytes) and on a lit three-screen scene
//! scaled to 2304x1296. The lens is the IMX708 wide profile, as on the
//! LicheeRV Nano.
//!
//! A per-thread counting global allocator records the live bytes, the
//! high-water mark of each stage and every block of 64 KiB or more alive at
//! that mark, so the peak can be put down to named buffers.
//!
//! Like tests/fuzz_regressions.rs this crate include!s src/main.rs: screen.rs
//! keeps items `pub(in crate::screen)` and finds its submodules in
//! src/screen/, so it only compiles as a module at the crate root of a file
//! that sits in src/. That also reaches pipeline::ScreenShot,
//! pipeline::describe and main.rs's own `image_result`.
//!
//! Unlike fuzz_regressions, Cargo.toml builds this target with
//! `harness = false`: without `--test`, `cfg(test)` is off, so none of the
//! unit tests of src/ compile or run again in this binary (they are
//! timing-sensitive under load, and they already run in the bin's own test
//! target). main.rs brings its own `fn main` (the server), so the crate is
//! `#![no_main]` and the C `main` below runs the two paths instead.
//!
//! The per-stage tables replay the stages and keep a loose bound.
//! `real_path_peak_is_bounded` runs the real `pipeline::debug_from_shot` and
//! `pipeline::screen_from_shot` (take_debug / take_screen after the capture)
//! and holds them to one frame plus 5 MiB (b-reduce).

#![no_main]
#![allow(dead_code, unused)]

include!("../src/main.rs");

// Fixture root: $TAILVISION_TEST_ROOT on a board, else the manifest dir.
#[path = "support/paths.rs"]
mod paths;

/// The test's entry point (main.rs's `main` is the server and is not called).
/// A failed check panics; that is caught here and becomes exit status 101,
/// as libtest reports a failed test.
#[unsafe(export_name = "main")]
extern "C" fn c_main(
    _argc: std::ffi::c_int,
    _argv: *const *const std::ffi::c_char,
) -> std::ffi::c_int {
    let run = std::panic::catch_unwind(|| {
        debug_peak::take_debug_peak_per_stage();
        debug_peak::take_screen_peak_per_stage();
        debug_peak::real_path_peak_is_bounded();
        debug_peak::detect_in_peak_is_bounded();
    });
    match run {
        Ok(()) => {
            println!("debug_peak_alloc: both paths within the bound");
            0
        }
        Err(_) => 101,
    }
}

mod debug_peak {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::cell::RefCell;
    use std::fmt::Write as _;

    use image::RgbImage;

    use crate::pipeline::{self, ScreenShot};
    use crate::screen::{self, Options, Quad, Source};
    use crate::{image_result, lens};

    // ---------------------------------------------------------------- the meter

    /// Blocks at least this big are tracked one by one.
    const BIG: usize = 64 * 1024;
    /// How many big blocks can be alive at once and still be tracked.
    const SLOTS: usize = 96;

    #[derive(Clone, Copy, Default)]
    struct Blk {
        ptr: usize,
        size: usize,
        /// Allocation number, so a reused address is not taken for the old block.
        seq: u64,
        /// Stage the block was allocated in.
        stage: u8,
    }

    struct Meter {
        on: bool,
        live: usize,
        peak: usize,
        stage: u8,
        seq: u64,
        blocks: [Blk; SLOTS],
        n: usize,
        /// More big blocks alive than SLOTS (the snapshot is then incomplete).
        overflow: bool,
        at_peak: [Blk; SLOTS],
        at_peak_n: usize,
        /// The big-block set changed since `at_peak` was copied.
        dirty: bool,
    }

    impl Meter {
        const fn new() -> Self {
            const Z: Blk = Blk {
                ptr: 0,
                size: 0,
                seq: 0,
                stage: 0,
            };
            Meter {
                on: false,
                live: 0,
                peak: 0,
                stage: 0,
                seq: 0,
                blocks: [Z; SLOTS],
                n: 0,
                overflow: false,
                at_peak: [Z; SLOTS],
                at_peak_n: 0,
                dirty: false,
            }
        }

        fn snapshot(&mut self) {
            self.at_peak = self.blocks;
            self.at_peak_n = self.n;
            self.dirty = false;
        }

        fn alloc(&mut self, p: *mut u8, size: usize) {
            if !self.on || p.is_null() {
                return;
            }
            self.seq += 1;
            self.live += size;
            if size >= BIG {
                if self.n < SLOTS {
                    self.blocks[self.n] = Blk {
                        ptr: p as usize,
                        size,
                        seq: self.seq,
                        stage: self.stage,
                    };
                    self.n += 1;
                } else {
                    self.overflow = true;
                }
                self.dirty = true;
            }
            if self.live > self.peak {
                self.peak = self.live;
                if self.dirty {
                    self.snapshot();
                }
            }
        }

        fn free(&mut self, p: *mut u8, size: usize) {
            if !self.on {
                return;
            }
            // Blocks allocated before metering started are not in `live`.
            self.live = self.live.saturating_sub(size);
            if size >= BIG
                && let Some(i) = self.blocks[..self.n]
                    .iter()
                    .position(|b| b.ptr == p as usize)
            {
                self.blocks[i] = self.blocks[self.n - 1];
                self.n -= 1;
                self.dirty = true;
            }
        }
    }

    thread_local! {
        static M: RefCell<Meter> = const { RefCell::new(Meter::new()) };
    }

    fn with<R>(f: impl FnOnce(&mut Meter) -> R) -> Option<R> {
        M.try_with(|m| m.try_borrow_mut().ok().map(|mut m| f(&mut m)))
            .ok()
            .flatten()
    }

    struct Counting;

    unsafe impl GlobalAlloc for Counting {
        unsafe fn alloc(&self, l: Layout) -> *mut u8 {
            let p = unsafe { System.alloc(l) };
            with(|m| m.alloc(p, l.size()));
            p
        }
        unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
            let p = unsafe { System.alloc_zeroed(l) };
            with(|m| m.alloc(p, l.size()));
            p
        }
        unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
            with(|m| m.free(p, l.size()));
            unsafe { System.dealloc(p, l) }
        }
        unsafe fn realloc(&self, p: *mut u8, l: Layout, new: usize) -> *mut u8 {
            let q = unsafe { System.realloc(p, l, new) };
            if !q.is_null() {
                with(|m| {
                    m.free(p, l.size());
                    m.alloc(q, new);
                });
            }
            q
        }
    }

    #[global_allocator]
    static A: Counting = Counting;

    // ---------------------------------------------------------------- stages

    /// One stage of a path: live bytes before and after it, its own high-water
    /// mark and the big blocks alive at that mark.
    struct Row {
        name: &'static str,
        before: usize,
        peak: usize,
        after: usize,
        at_peak: Vec<Blk>,
    }

    /// A buffer the path holds after a stage, named for the attribution.
    struct Named {
        name: &'static str,
        seq: u64,
    }

    struct Run {
        stages: Vec<&'static str>,
        rows: Vec<Row>,
        names: Vec<Named>,
        overflow: bool,
    }

    impl Run {
        fn new() -> Self {
            // Metering is on only while a stage runs, so the harness's own
            // bookkeeping between stages is not counted.
            with(|m| *m = Meter::new());
            Run {
                stages: Vec::new(),
                rows: Vec::new(),
                names: Vec::new(),
                overflow: false,
            }
        }

        /// Runs `f` as the next stage and measures it.
        fn stage<T>(&mut self, name: &'static str, f: impl FnOnce() -> T) -> T {
            self.stages.push(name);
            let idx = (self.stages.len() - 1) as u8;
            let before = with(|m| {
                m.stage = idx;
                m.peak = m.live;
                m.snapshot();
                m.on = true;
                m.live
            })
            .unwrap();
            let out = f();
            with(|m| m.on = false);
            let (peak, after, at_peak, overflow) = with(|m| {
                (
                    m.peak,
                    m.live,
                    m.at_peak[..m.at_peak_n].to_vec(),
                    m.overflow,
                )
            })
            .unwrap();
            self.overflow |= overflow;
            self.rows.push(Row {
                name,
                before,
                peak,
                after,
                at_peak,
            });
            out
        }

        /// Names the live big block that holds `ptr` (a buffer the path keeps).
        fn name(&mut self, name: &'static str, ptr: *const u8) {
            let seq = with(|m| {
                m.blocks[..m.n]
                    .iter()
                    .find(|b| b.ptr == ptr as usize)
                    .map(|b| b.seq)
            })
            .flatten();
            if let Some(seq) = seq {
                self.names.push(Named { name, seq });
            }
        }

        fn label(&self, b: &Blk) -> String {
            match self.names.iter().find(|n| n.seq == b.seq) {
                Some(n) => n.name.to_string(),
                None => format!("allocated in '{}'", self.stages[b.stage as usize]),
            }
        }

        fn finish(self) -> Report {
            Report { run: self }
        }
    }

    struct Report {
        run: Run,
    }

    impl Report {
        fn peak(&self) -> &Row {
            // The first stage that reached the highest mark (later ones only hold it).
            self.run.rows.iter().rev().max_by_key(|r| r.peak).unwrap()
        }

        fn table(&self, title: &str) -> String {
            let mib = |b: usize| b as f64 / (1024.0 * 1024.0);
            let mut s = String::new();
            let _ = writeln!(s, "\n== {title} ==");
            let _ = writeln!(
                s,
                "{:<34} {:>10} {:>10} {:>10}",
                "stage", "before MiB", "peak MiB", "after MiB"
            );
            for r in &self.run.rows {
                let _ = writeln!(
                    s,
                    "{:<34} {:>10.2} {:>10.2} {:>10.2}",
                    r.name,
                    mib(r.before),
                    mib(r.peak),
                    mib(r.after)
                );
            }
            for r in &self.run.rows {
                let _ = writeln!(
                    s,
                    "  big blocks at the peak of '{}' ({} bytes):",
                    r.name, r.peak
                );
                let mut blocks = r.at_peak.clone();
                blocks.sort_by_key(|b| b.seq);
                let mut big = 0;
                for b in &blocks {
                    big += b.size;
                    let _ = writeln!(s, "    {:>10} B  {}", b.size, self.run.label(b));
                }
                let _ = writeln!(
                    s,
                    "    {:>10} B  (blocks under {} KiB)",
                    r.peak.saturating_sub(big),
                    BIG / 1024
                );
            }
            let p = self.peak();
            let _ = writeln!(
                s,
                "overall peak {} bytes ({:.2} MiB) in '{}'{}",
                p.peak,
                mib(p.peak),
                p.name,
                if self.run.overflow {
                    " (more big blocks than slots: list incomplete)"
                } else {
                    ""
                }
            );
            s
        }
    }

    // ---------------------------------------------------------------- the paths

    /// The camera's stdout as src/libcamera.rs `run_locked` reads it:
    /// `read_to_end` into an empty Vec from a pipe that gives at most 64 KiB
    /// per read, so the Vec keeps the capacity its doubling reached.
    fn from_pipe(bytes: &[u8]) -> Vec<u8> {
        struct Pipe<'a>(&'a [u8]);
        impl std::io::Read for Pipe<'_> {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                let n = buf.len().min(self.0.len()).min(64 * 1024);
                buf[..n].copy_from_slice(&self.0[..n]);
                self.0 = &self.0[n..];
                Ok(n)
            }
        }
        let mut buf = Vec::new();
        std::io::Read::read_to_end(&mut Pipe(bytes), &mut buf).unwrap();
        buf
    }

    fn fixture(name: &str) -> Vec<u8> {
        let path = crate::paths::repo(&format!("tests/fixtures/{name}"));
        std::fs::read(&path).unwrap_or_else(|e| panic!("fixture {}: {e}", path.display()))
    }

    /// The camera's JPEG bytes for one 2304x1296 frame, made before metering.
    fn frame_jpeg(name: &str) -> Vec<u8> {
        let bytes = fixture(name);
        let img = screen::decode_jpeg(&bytes).unwrap();
        if img.dimensions() == (2304, 1296) {
            return bytes;
        }
        let small =
            image::imageops::resize(&img, 2304, 1296, image::imageops::FilterType::Triangle);
        screen::encode_jpeg(&small, 90).unwrap()
    }

    /// What src/main.rs `screen_request` builds for a call with no parameters:
    /// min_area_ratio 0.05, quality 85, no region, no screen number.
    fn options() -> Options {
        Options {
            min_area_ratio: 0.05,
            ..Options::default()
        }
    }
    const QUALITY: u8 = 85;

    /// The MCP reply: main.rs's `image_result` (base64 of the JPEG plus the
    /// `describe` note), then the JSON text rmcp sends (approximated by
    /// serde_json of the CallToolResult; rmcp's JSON-RPC envelope and SSE framing
    /// add a few bytes). Returns the JSON length.
    fn reply(run: &mut Run, shot: &ScreenShot) -> usize {
        let result = run.stage("image_result (base64)", || {
            image_result(&shot.jpeg, pipeline::describe(shot))
        });
        let json = run.stage("serialize reply (serde_json)", || {
            serde_json::to_vec(&result).unwrap()
        });
        let n = json.len();
        run.stage("drop reply", || drop((json, result)));
        n
    }

    /// pipeline::take_debug after capture::take_shot, then the MCP reply.
    fn debug_path(camera: &[u8]) -> Report {
        let mut run = Run::new();
        let shot = run.stage("camera JPEG (capture::Shot.jpeg)", || from_pipe(camera));
        run.name("camera JPEG", shot.as_ptr());
        let frame = run.stage("decode_jpeg -> frame", || {
            screen::decode_jpeg(&shot).unwrap()
        });
        run.name("frame (decoded RGB)", frame.as_ptr());
        // pipeline::decode_shot frees the camera JPEG once it is decoded.
        run.stage("drop camera JPEG", || drop(shot));
        let (w, h) = frame.dimensions();
        // frame_lens: the full sensor (no ScalerCrop), as for a full-size still.
        let lens = lens::IMX708_WIDE.at(w, h, None);
        let opts = options();
        let all: Vec<Quad> = run.stage("detect_all", || {
            screen::detect_all(&frame, opts.min_area_ratio, Some(&lens)).unwrap_or_default()
        });
        // resolve_corners -> detect_corners: no region and no screen number, so
        // detect() runs as well; fit_to_frame allocates nothing.
        let corners = run.stage("resolve_corners (detect)", || {
            screen::detect(&frame, opts.min_area_ratio, Some(&lens)).unwrap()
        });
        // pipeline::undistort_in_place: the corrected frame is the camera
        // frame's own buffer.
        let corrected = run.stage("undistort_in_place", || {
            pipeline::undistort_in_place(&lens, frame)
        });
        let frame_size = corrected.dimensions();
        let out = run.stage("annotate_owned", || {
            screen::annotate_owned(corrected, &corners, Source::Auto, &all)
        });
        run.name("annotated frame (the corrected buffer)", out.as_ptr());
        let jpeg = run.stage("encode_jpeg", || {
            screen::encode_jpeg(&out, QUALITY).unwrap()
        });
        run.name("output JPEG", jpeg.as_ptr());
        let output_size = out.dimensions();
        run.stage("drop(out)", || drop(out));
        let shot_out = run.stage("return ScreenShot", || ScreenShot {
            jpeg,
            corners,
            source: Source::Auto,
            frame_size,
            output_size,
            fourcc: "MJPG".into(),
            lens: Some(lens::IMX708_WIDE.name),
            screen: None,
            screens_found: Some(all.len()),
            all_screens: Some(all),
        });
        let n = reply(&mut run, &shot_out);
        assert!(n > shot_out.jpeg.len());
        drop(shot_out);
        run.finish()
    }

    /// pipeline::take_screen after capture::take_shot, then the MCP reply.
    fn screen_path(camera: &[u8]) -> (Report, (u32, u32)) {
        let mut run = Run::new();
        let shot = run.stage("camera JPEG (capture::Shot.jpeg)", || from_pipe(camera));
        run.name("camera JPEG", shot.as_ptr());
        let frame = run.stage("decode_jpeg -> frame", || {
            screen::decode_jpeg(&shot).unwrap()
        });
        run.name("frame (decoded RGB)", frame.as_ptr());
        run.stage("drop camera JPEG", || drop(shot));
        let (w, h) = frame.dimensions();
        let lens = lens::IMX708_WIDE.at(w, h, None);
        let opts = options();
        let corners = run.stage("resolve_corners (detect)", || {
            screen::detect(&frame, opts.min_area_ratio, Some(&lens)).unwrap()
        });
        let out: RgbImage = run.stage("rectify -> warp output", || {
            screen::rectify(&frame, corners, &opts, Some(&lens))
        });
        run.name("warp output", out.as_ptr());
        let size = out.dimensions();
        let frame_size = frame.dimensions();
        run.stage("drop(frame)", || drop(frame));
        // ScreenGeometry::new (cache.set_geometry) is a few floats.
        let jpeg = run.stage("encode_jpeg", || {
            screen::encode_jpeg(&out, QUALITY).unwrap()
        });
        run.name("output JPEG", jpeg.as_ptr());
        run.stage("drop(out)", || drop(out));
        let shot_out = run.stage("return ScreenShot", || ScreenShot {
            jpeg,
            corners,
            source: Source::Auto,
            frame_size,
            output_size: size,
            fourcc: "MJPG".into(),
            lens: Some(lens::IMX708_WIDE.name),
            screen: None,
            screens_found: None,
            all_screens: None,
        });
        let n = reply(&mut run, &shot_out);
        assert!(n > shot_out.jpeg.len());
        drop(shot_out);
        (run.finish(), size)
    }

    const FRAME_BYTES: usize = 2304 * 1296 * 3;

    /// The bound on the real path (b-reduce): one full RGB frame plus 5 MiB
    /// for everything else (camera JPEG, detection buffers, warp rows,
    /// output JPEG). The camera frame and a corrected copy of it, or the
    /// camera JPEG kept alive next to detection, do not fit under it.
    const PATH_BOUND: usize = FRAME_BYTES + 5 * 1024 * 1024;

    /// The capture::Shot that capture::take_shot hands over for `camera`.
    fn camera_shot(run: &mut Run, camera: &[u8]) -> crate::capture::Shot {
        run.stage("camera JPEG (capture::Shot.jpeg)", || {
            crate::capture::Shot {
                jpeg: from_pipe(camera),
                width: 2304,
                height: 1296,
                fourcc: crate::capture::MJPG,
                frames_skipped: 0,
                // A full-size still: no ScalerCrop, so frame_lens takes the whole sensor.
                crop: None,
            }
        })
    }

    /// The request src/main.rs `screen_request` builds on the LicheeRV
    /// (IMX708 wide lens) for a call with no parameters but `screen`.
    fn request(screen: Option<usize>) -> pipeline::ScreenRequest {
        pipeline::ScreenRequest {
            options: options(),
            screen,
            jpeg_quality: QUALITY,
            lens: Some(lens::IMX708_WIDE),
            ..Default::default()
        }
    }

    /// FNV-1a of the output JPEG, so runs before and after a change can be
    /// compared byte for byte.
    fn fnv(b: &[u8]) -> u64 {
        b.iter().fold(0xcbf2_9ce4_8422_2325, |h, &x| {
            (h ^ x as u64).wrapping_mul(0x100_0000_01b3)
        })
    }

    /// The real pipeline::take_debug (or take_screen) after the capture:
    /// returns the peak and a line describing the output.
    fn real_path(camera: &[u8], debug: bool, screen: Option<usize>) -> (usize, String) {
        let mut run = Run::new();
        let shot = camera_shot(&mut run, camera);
        let cache = pipeline::CornerCache::default();
        let req = request(screen);
        let out = run.stage("pipeline (after the capture)", || {
            if debug {
                pipeline::debug_from_shot(&req, &cache, shot)
            } else {
                pipeline::screen_from_shot(&req, &cache, shot, std::time::Instant::now())
            }
        });
        let out = out.unwrap();
        let line = format!(
            "output {}x{}, {} B JPEG, fnv {:016x}, corners {:?}",
            out.output_size.0,
            out.output_size.1,
            out.jpeg.len(),
            fnv(&out.jpeg),
            out.corners.0
        );
        run.stage("drop ScreenShot", || drop(out));
        let peak = run.finish().peak().peak;
        (peak, line)
    }

    pub fn real_path_peak_is_bounded() {
        let mut failed = Vec::new();
        // tv02_01 as a call without parameters. On scene05 the single pick
        // lies partly outside the frame and fit_to_frame refuses it, so that
        // frame is taken with screen=1 (detect_all instead of detect).
        for (f, screen) in [(FRAMES[0], None), (FRAMES[1], Some(1))] {
            let cam = frame_jpeg(f);
            for debug in [true, false] {
                let what = if debug { "take_debug" } else { "take_screen" };
                let (peak, line) = real_path(&cam, debug, screen);
                println!(
                    "{what}, {f}, screen {screen:?}: peak {peak} B ({:.2} MiB), bound {PATH_BOUND} B; {line}",
                    peak as f64 / (1024.0 * 1024.0)
                );
                if peak > PATH_BOUND {
                    failed.push(format!("{what} {f}: {peak} B"));
                }
            }
        }
        assert!(
            failed.is_empty(),
            "peak above the bound of {PATH_BOUND} B (one frame + 5 MiB): {failed:?}"
        );
    }

    /// `screen::detect_in` on a region of at most 2 * DETECT_SIZE (960) pixels
    /// samples the frame itself (g == 1): it must not copy the frame first.
    /// The peak above the frame it is given stays under 6 MiB (the crop,
    /// edge maps and ROI work; a full frame copy is 8.5 MiB on its own).
    pub fn detect_in_peak_is_bounded() {
        let bound = 6 * 1024 * 1024;
        let cam = frame_jpeg(FRAMES[0]);
        let frame = screen::decode_jpeg(&cam).unwrap();
        let (w, h) = frame.dimensions();
        let lens = lens::IMX708_WIDE.at(w, h, None);
        // A box around the screen found on the whole frame, at most 960 wide.
        let q = screen::detect(&frame, 0.05, Some(&lens)).unwrap();
        let xs = q.0.map(|p| p.0);
        let ys = q.0.map(|p| p.1);
        let (lo, hi) = (
            |v: [f32; 4]| v.into_iter().fold(f32::MAX, f32::min),
            |v: [f32; 4]| v.into_iter().fold(f32::MIN, f32::max),
        );
        let m = 40.0;
        let region = [lo(xs) - m, lo(ys) - m, hi(xs) + m, hi(ys) + m];
        assert!(
            (region[2] - region[0]).max(region[3] - region[1]) <= 960.0,
            "region {region:?} too big for g == 1"
        );
        let mut run = Run::new();
        let found = run.stage("detect_in (region, g == 1)", || {
            screen::detect_in(&frame, region, Some(&lens)).unwrap()
        });
        let row = run.finish();
        let r = row.peak();
        let over = r.peak - r.before;
        println!(
            "detect_in {region:?}: peak {} B over the {} B held before ({:.2} MiB), bound {bound} B; quad {:?}",
            over,
            r.before,
            over as f64 / (1024.0 * 1024.0),
            found.0
        );
        assert!(over <= bound, "detect_in peak {over} B above {bound} B");
    }

    /// Loose sanity bound for now: the peak holds at least one full frame and
    /// stays under eight of them (b-reduce tightens this).
    fn check(r: &Report, what: &str) {
        let p = r.peak().peak;
        assert!(
            p >= FRAME_BYTES,
            "{what}: peak {p} below one frame: metering broken?"
        );
        assert!(
            p <= 8 * FRAME_BYTES,
            "{what}: peak {p} above 8 frames ({FRAME_BYTES} B each)"
        );
    }

    /// Frames used: the real tailvision-02 still, and a lit scene scaled to the
    /// LicheeRV's 2304x1296 (re-encoded at quality 90).
    const FRAMES: [&str; 2] = ["tv02_01.jpg", "scene05_three_screens_lit.jpg"];

    pub fn take_debug_peak_per_stage() {
        for f in FRAMES {
            let cam = frame_jpeg(f);
            let r = debug_path(&cam);
            println!(
                "{}",
                r.table(&format!(
                    "take_debug, {f} ({} B camera JPEG), IMX708 wide lens",
                    cam.len()
                ))
            );
            check(&r, f);
        }
    }

    pub fn take_screen_peak_per_stage() {
        for f in FRAMES {
            let cam = frame_jpeg(f);
            let (r, size) = screen_path(&cam);
            println!(
                "{}",
                r.table(&format!(
                    "take_screen, {f} ({} B camera JPEG), IMX708 wide lens, output {}x{}",
                    cam.len(),
                    size.0,
                    size.1
                ))
            );
            check(&r, f);
        }
    }
}
