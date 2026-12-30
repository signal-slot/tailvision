// SPDX-License-Identifier: MIT
//! Peak live heap of take_screenshot with a large region, after the capture
//! (plan #635, item mem-fix; numbers in
//! docs/tailvision-imx8mn-latency/host-region-memory.md).
//!
//! On the 128 MB LicheeRV Nano tailvision-imx8mn, region=[330,260,1410,1250]
//! (a 1080x990 box) got the process OOM-killed: `screen::detect_in` resizes
//! the whole 2304x1296 frame for a box over 960 px and peaks at 55.79 MiB
//! (host counter). src/screen* belongs to plan #472, so src/pipeline.rs now
//! estimates that resize (`region_resize_bytes`) and refuses the region with
//! an error when MemAvailable is below it plus a margin
//! (`check_region_memory`). This harness runs the real
//! `pipeline::screen_from_shot_probed` on docs/tailvision-imx8mn-check/raw.jpg
//! (the unit's 2304x1296 frame) with a fake MemAvailable and a per-thread
//! counting global allocator:
//!
//! - refused: the large region with 32 MiB available returns an error and the
//!   peak stays under REFUSED_BOUND (12 MiB; the decode stage alone is
//!   10.64 MiB in host-region-memory.md, the detect stage was 55.79 MiB);
//! - allowed: with no reading or plenty available the large region gives the
//!   same picture as before, and its peak lies between the estimate and the
//!   frame + estimate + margin, so the estimate neither undershoots the real
//!   allocation nor refuses far more than is needed;
//! - a box of at most 960 px is never refused, even with 32 MiB.
//!
//! Built like tests/debug_peak_alloc.rs: it include!s src/main.rs (screen.rs
//! only compiles at a crate root in src/) and Cargo.toml sets
//! `harness = false`, so no `cfg(test)` code of src/ runs again here.
//! Host numbers only; nothing here says what the unit's RSS is.

#![no_main]
#![allow(dead_code, unused)]

include!("../src/main.rs");

#[path = "support/paths.rs"]
mod paths;

#[unsafe(export_name = "main")]
extern "C" fn c_main(
    _argc: std::ffi::c_int,
    _argv: *const *const std::ffi::c_char,
) -> std::ffi::c_int {
    let run = std::panic::catch_unwind(|| {
        region_peak::large_region_refused_below_bound();
        region_peak::large_region_allowed_peak_matches_estimate();
        region_peak::small_region_never_refused();
    });
    match run {
        Ok(()) => {
            println!("region_peak_memory: ok");
            0
        }
        Err(_) => 101,
    }
}

mod region_peak {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::cell::Cell;

    use crate::lens;
    use crate::pipeline::{self, ScreenShot};
    use crate::screen::Options;

    // ---------------------------------------------------------------- the meter

    thread_local! {
        static ON: Cell<bool> = const { Cell::new(false) };
        static LIVE: Cell<usize> = const { Cell::new(0) };
        static PEAK: Cell<usize> = const { Cell::new(0) };
    }

    fn add(n: usize) {
        let _ = ON.try_with(|on| {
            if on.get() {
                let live = LIVE.with(|l| {
                    l.set(l.get() + n);
                    l.get()
                });
                PEAK.with(|p| p.set(p.get().max(live)));
            }
        });
    }

    fn sub(n: usize) {
        let _ = ON.try_with(|on| {
            if on.get() {
                // Blocks allocated before metering started are not in LIVE.
                LIVE.with(|l| l.set(l.get().saturating_sub(n)));
            }
        });
    }

    struct Counting;

    unsafe impl GlobalAlloc for Counting {
        unsafe fn alloc(&self, l: Layout) -> *mut u8 {
            let p = unsafe { System.alloc(l) };
            if !p.is_null() {
                add(l.size());
            }
            p
        }
        unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
            let p = unsafe { System.alloc_zeroed(l) };
            if !p.is_null() {
                add(l.size());
            }
            p
        }
        unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
            sub(l.size());
            unsafe { System.dealloc(p, l) }
        }
        unsafe fn realloc(&self, p: *mut u8, l: Layout, new: usize) -> *mut u8 {
            let q = unsafe { System.realloc(p, l, new) };
            if !q.is_null() {
                sub(l.size());
                add(new);
            }
            q
        }
    }

    #[global_allocator]
    static A: Counting = Counting;

    /// Runs `f` with metering on; returns its result and the peak live heap.
    fn metered<T>(f: impl FnOnce() -> T) -> (T, usize) {
        LIVE.with(|l| l.set(0));
        PEAK.with(|p| p.set(0));
        ON.with(|o| o.set(true));
        let out = f();
        ON.with(|o| o.set(false));
        (out, PEAK.with(|p| p.get()))
    }

    // ---------------------------------------------------------------- the path

    const MIB: usize = 1024 * 1024;
    const FRAME: (u32, u32) = (2304, 1296);
    const FRAME_BYTES: usize = 2304 * 1296 * 3;
    /// The box that was OOM-killed on tailvision-imx8mn (1080x990).
    const LARGE: [f32; 4] = [330.0, 260.0, 1410.0, 1250.0];
    /// A box that answered there (840x770, no resize).
    const SMALL: [f32; 4] = [470.0, 350.0, 1310.0, 1120.0];
    /// Peak of a refused call: the camera JPEG (1 MiB capacity) and the
    /// decoded frame (8.54 MiB) with the decoder's work, 10.64 MiB in
    /// host-region-memory.md, plus slack. The detect stage the guard skips
    /// adds 47.25 MiB on top of the frame, so a call that reaches it cannot
    /// stay under this.
    const REFUSED_BOUND: usize = 12 * MIB;
    /// What a small box adds over the frame in detection: 4.6-7.1 MiB in
    /// host-region-memory.md, rectify and encode stay under that.
    const SMALL_BOUND: usize = FRAME_BYTES + 8 * MIB;

    fn raw_jpeg() -> Vec<u8> {
        let path = crate::paths::repo("docs/tailvision-imx8mn-check/raw.jpg");
        std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }

    /// The camera's stdout as src/libcamera.rs `run_locked` reads it: a pipe
    /// of at most 64 KiB per read into an empty Vec (capacity by doubling).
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

    /// What src/main.rs `screen_request` builds on the LicheeRV for a call
    /// with only `region`: IMX708 wide lens, quality 85.
    fn request(region: [f32; 4]) -> pipeline::ScreenRequest {
        pipeline::ScreenRequest {
            options: Options {
                min_area_ratio: 0.05,
                ..Options::default()
            },
            region: Some(region),
            jpeg_quality: 85,
            lens: Some(lens::IMX708_WIDE),
            ..Default::default()
        }
    }

    fn fnv(b: &[u8]) -> u64 {
        b.iter().fold(0xcbf2_9ce4_8422_2325, |h, &x| {
            (h ^ x as u64).wrapping_mul(0x100_0000_01b3)
        })
    }

    /// pipeline::take_screen after capture::take_shot, metered from the
    /// camera JPEG on (as debug_peak_alloc's `camera_shot`).
    fn call(
        camera: &[u8],
        region: [f32; 4],
        probe: pipeline::MemProbe,
    ) -> (anyhow::Result<ScreenShot>, usize) {
        let cache = pipeline::CornerCache::default();
        let req = request(region);
        let (out, peak) = metered(|| {
            let shot = crate::capture::Shot {
                jpeg: from_pipe(camera),
                width: FRAME.0,
                height: FRAME.1,
                fourcc: crate::capture::MJPG,
                frames_skipped: 0,
                crop: None,
            };
            pipeline::screen_from_shot_probed(&req, &cache, shot, std::time::Instant::now(), probe)
        });
        (out, peak)
    }

    fn mib(b: usize) -> f64 {
        b as f64 / MIB as f64
    }

    /// The unit with tailscaled resident: less than the large box needs.
    fn tight() -> Option<u64> {
        Some(32 * MIB as u64)
    }
    fn plenty() -> Option<u64> {
        Some(u64::MAX)
    }
    fn unreadable() -> Option<u64> {
        None
    }

    pub fn large_region_refused_below_bound() {
        let cam = raw_jpeg();
        let (out, peak) = call(&cam, LARGE, tight);
        let e = match out {
            Ok(s) => panic!(
                "large region with 32 MiB available was not refused ({}x{} output)",
                s.output_size.0, s.output_size.1
            ),
            Err(e) => format!("{e:#}"),
        };
        println!(
            "large region, 32 MiB available: refused, peak {peak} B ({:.2} MiB), bound {REFUSED_BOUND} B; {e}",
            mib(peak)
        );
        assert!(e.contains("MiB of memory are available"), "{e}");
        assert!(
            peak >= FRAME_BYTES,
            "peak {peak} below one frame: metering broken?"
        );
        assert!(
            peak <= REFUSED_BOUND,
            "refused large region peaked at {peak} B, above {REFUSED_BOUND} B"
        );
    }

    pub fn large_region_allowed_peak_matches_estimate() {
        let cam = raw_jpeg();
        let est = pipeline::region_resize_bytes(FRAME, LARGE) as usize;
        let margin = pipeline::REGION_DETECT_MARGIN as usize;
        let (a, peak_a) = call(&cam, LARGE, unreadable);
        let (b, peak_b) = call(&cam, LARGE, plenty);
        let (a, b) = (a.unwrap(), b.unwrap());
        println!(
            "large region, no limit: peak {peak_a} B ({:.2} MiB), estimate {est} B + frame {FRAME_BYTES} B; output {}x{}, {} B, fnv {:016x}",
            mib(peak_a),
            a.output_size.0,
            a.output_size.1,
            a.jpeg.len(),
            fnv(&a.jpeg)
        );
        // The guard changes nothing when the memory is there.
        assert_eq!(a.jpeg, b.jpeg);
        assert_eq!(a.corners.0, b.corners.0);
        assert_eq!(peak_a, peak_b);
        // The estimate is what detect_in really takes over the frame ...
        assert!(
            peak_a >= FRAME_BYTES + est,
            "peak {peak_a} below frame + estimate {}: the estimate overstates the need",
            FRAME_BYTES + est
        );
        // ... and the margin covers the rest of the path.
        assert!(
            peak_a <= FRAME_BYTES + est + margin,
            "peak {peak_a} above frame + estimate + margin {}: the guard lets too much through",
            FRAME_BYTES + est + margin
        );
    }

    pub fn small_region_never_refused() {
        let cam = raw_jpeg();
        assert_eq!(pipeline::region_resize_bytes(FRAME, SMALL), 0);
        let (out, peak) = call(&cam, SMALL, tight);
        let s = out.unwrap_or_else(|e| panic!("small region refused: {e:#}"));
        println!(
            "small region, 32 MiB available: peak {peak} B ({:.2} MiB), bound {SMALL_BOUND} B; output {}x{}",
            mib(peak),
            s.output_size.0,
            s.output_size.1
        );
        assert!(peak <= SMALL_BOUND, "small region peaked at {peak} B");
    }
}
