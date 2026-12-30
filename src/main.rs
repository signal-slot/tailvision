// tailvision: an MCP server that photographs whatever a USB webcam is pointed at.
//
// Runs on the machine the camera is plugged into (a Raspberry Pi Zero W, say)
// and speaks MCP over Streamable HTTP at `/mcp`. A plain `GET /shot.jpg` is
// served for browsers and curl, and `/` is a setup page for Wi-Fi, hostname,
// Tailscale and the access key. A new unit is set up over the USB cable (the
// setup console on the gadget's serial port); only with --hotspot does it
// raise a WPA2 `<hostname>-setup` hotspot when no network is reachable.
//
// Plain comments, not `//!`: fuzz/src/lib.rs and tests/fuzz_regressions.rs
// include!() this file, and inner doc comments are not allowed there.

mod banding;
mod board;
mod camera_lock;
mod capture;
mod config;
mod contact_sheet;
mod encode_params;
mod event_area;
mod event_sheet;
mod exposure_plan;
#[allow(dead_code)]
mod file_serve;
mod gadget;
mod glitch;
mod glitch_period;
mod glitch_stills;
mod h264_sps;
mod http_serve;
mod led;
mod lens;
mod libcamera;
#[allow(dead_code)] // wired up by the recording items (glitch finder)
mod luma_region;
#[allow(dead_code)] // wired up by the record tool
mod mcp_content;
mod mjpeg;
mod mp4;
mod mp4_probe;
mod netmgr;
mod occlusion;
mod pipeline;
mod record;
mod record_caps;
mod record_cleanup;
#[allow(dead_code)]
mod record_headers;
mod record_meta;
mod record_params;
mod record_preflight;
mod record_progress;
mod record_queue;
#[allow(dead_code)]
mod record_report;
#[allow(dead_code)]
mod recordings;
mod refresh_measure;
mod rpicam_vid;
mod scene_motion;
mod score_csv;
mod score_plot;
mod screen;
mod sensor_modes;
mod setup_console;
mod setup_lock;
mod supervisor;
mod tailscale;
mod touch;
#[allow(dead_code)]
mod tvr1;
mod v4l2;
mod web;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context as _;
use axum::extract::{Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use base64::Engine as _;
use clap::Parser;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{
    CallToolResult, ContentBlock, ErrorData, Implementation, ServerCapabilities, ServerConfig,
};
use rmcp::service::{RequestContext, RoleServer};
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::{StreamableHttpServerConfig, StreamableHttpService};
use rmcp::{ServerHandler, tool, tool_handler, tool_router};
use tokio::sync::RwLock;

use capture::{Shot, ShotRequest};

/// Default hostname, and therefore the default `.local` name, Tailscale name
/// and setup hotspot name (`<hostname>-setup`).
pub const PRODUCT_NAME: &str = "tailvision";
/// Used when no --hotspot-password and no password file is present.
pub const DEFAULT_HOTSPOT_PASSWORD: &str = "tailvision-setup";

#[derive(Parser, Debug, Clone)]
#[command(
    version,
    about = "tailvision: a camera-based KVM for AI agents, served over MCP"
)]
pub struct Cli {
    /// Address to listen on.
    #[arg(long, default_value = "[::]:80")]
    bind: String,
    /// V4L2 device node.
    #[arg(long, default_value = "/dev/video0")]
    pub device: String,
    /// Default capture width (omit both to use the camera's largest size).
    #[arg(long)]
    width: Option<u32>,
    /// Default capture height.
    #[arg(long)]
    height: Option<u32>,
    /// Frames to discard before keeping one, so auto-exposure settles.
    #[arg(long, default_value_t = 10)]
    skip_frames: u32,
    /// JPEG quality for cameras that only deliver raw YUYV.
    #[arg(long, default_value_t = 85)]
    quality: u8,
    /// Seconds to wait for a single frame before giving up.
    #[arg(long, default_value_t = 5)]
    frame_timeout: u64,
    /// Seconds an HTTP client may take to send its request headers, or to
    /// send the next piece of a request body, before its connection is
    /// closed. Responses (MCP streams, long `record` calls) are not limited.
    #[arg(long, default_value_t = 30, value_parser = clap::value_parser!(u64).range(1..))]
    http_read_timeout: u64,
    /// Where the access key is stored.
    #[arg(long, default_value = "/var/lib/tailvision")]
    state_dir: PathBuf,
    /// Where `record` keeps its recordings (MP4, glitch report, event stills; the newest few). Default: <state-dir>/recordings. Keep it on flash or SD, never on tmpfs.
    #[arg(long)]
    record_dir: Option<PathBuf>,
    /// Wi-Fi interface managed by NetworkManager.
    #[arg(long, default_value = "wlan0")]
    pub wifi_iface: String,
    /// Seconds without any network before the setup hotspot is raised (with --hotspot).
    #[arg(long, default_value_t = 60)]
    pub hotspot_after: u64,
    /// Seconds between attempts to leave the hotspot for a saved network (with --hotspot).
    #[arg(long, default_value_t = 600)]
    pub hotspot_retry: u64,
    /// WPA2 password of the setup hotspot (8+ characters). Overrides --hotspot-password-file.
    #[arg(long)]
    pub hotspot_password: Option<String>,
    /// File holding the hotspot password, so each unit can ship its own (printed
    /// on a label). The boot partition is /boot/firmware on a Pi, /boot elsewhere.
    #[arg(long, default_value_t = board::boot_file("hotspot-password"))]
    pub hotspot_password_file: String,
    /// Wi-Fi regulatory domain (ISO 3166-1 alpha-2). Overrides --wifi-country-file.
    #[arg(long)]
    pub wifi_country: Option<String>,
    /// File holding the Wi-Fi country code, written by the image builder.
    #[arg(long, default_value_t = board::boot_file("wifi-country"))]
    pub wifi_country_file: String,
    /// Plain-text status written for offline diagnosis (empty disables).
    #[arg(long, default_value_t = board::boot_file("tailvision-status.txt"))]
    pub status_file: String,
    /// Raise the old setup hotspot (`<hostname>-setup`) when the unit has had
    /// no network for --hotspot-after seconds. Off by default: a unit is set
    /// up over USB (the setup console, see --no-usb-setup).
    #[arg(long)]
    pub hotspot: bool,
    /// Never raise the setup hotspot, even with --hotspot.
    #[arg(long)]
    pub no_hotspot: bool,
    /// LED sysfs directory for status blinking (default: /sys/class/leds/ACT,
    /// then led0, then led-user).
    #[arg(long)]
    pub led: Option<PathBuf>,
    /// Leave the activity LED alone.
    #[arg(long)]
    pub no_led: bool,
    /// Camera stack: auto (CSI module if libcamera sees one, else UVC), csi, or uvc.
    #[arg(long, default_value = "auto")]
    pub camera: String,
    /// Milliseconds the CSI camera runs before the capture so exposure and focus settle.
    #[arg(long, default_value_t = 1500)]
    pub csi_settle_ms: u64,
    /// Still-capture program for the CSI module: auto (rpicam-still if
    /// installed, else cvi-still on a LicheeRV Nano), or a program name or path.
    #[arg(long, default_value = "auto")]
    pub csi_still: String,
    /// Extra rpicam-still (or cvi-still) arguments, e.g. "--hflip --vflip" or "--shutter 20000".
    #[arg(long, default_value = "")]
    pub csi_args: String,
    /// Seconds rpicam-still may run past its settle time before it counts as
    /// hung and is killed, freeing the camera; 0 leaves it running so a
    /// debugger can be attached (the pid is logged).
    #[arg(long, default_value_t = 60)]
    pub csi_hang_limit_s: u64,
    /// Barrel distortion λ of a wide-angle CSI module (Camera Module 3 Wide),
    /// overriding the built-in estimate; 0 turns the correction off.
    #[arg(long, allow_hyphen_values = true)]
    pub lens_lambda: Option<f32>,
    /// Do not set up the USB gadget (touch screen, keyboard) even if a UDC exists.
    #[arg(long)]
    pub no_gadget: bool,
    /// Debugging: also expose a USB Ethernet (CDC ECM) link to the device under test,
    /// 10.42.1.0/24 with NAT to Wi-Fi, so the unit can reach the target (SSH, ADB).
    #[arg(long)]
    pub usb_ethernet: bool,
    /// The USB Ethernet link is also enabled while this file exists.
    #[arg(long, default_value_t = board::boot_file("usb-ethernet"))]
    pub usb_ethernet_file: String,
    /// Also be a USB serial port (CDC ACM) with a login on it: the unit's own
    /// console, for a serial adapter or a PC on the USB cable. Logging in needs
    /// an account with a password.
    #[arg(long)]
    pub usb_console: bool,
    /// The USB console is also enabled while this file exists.
    #[arg(long, default_value_t = board::boot_file("usb-console"))]
    pub usb_console_file: String,
    /// No setup console on the USB serial port. By default the unit is also a
    /// USB serial port (CDC ACM) that offers Wi-Fi, name and Tailscale setup
    /// to the PC it is plugged into (the setup page, or any terminal); with
    /// --usb-console the port carries the login instead.
    #[arg(long)]
    pub no_usb_setup: bool,
}

#[derive(Clone)]
pub struct App {
    pub cli: Arc<Cli>,
    pub hotspot_password: Arc<String>,
    pub wifi_country: Option<String>,
    pub camera: Camera,
    pub config: Arc<RwLock<config::Config>>,
    pub store: Arc<config::Store>,
    pub net: Arc<supervisor::NetState>,
    pub login: Arc<tailscale::Login>,
    pub corners: Arc<pipeline::CornerCache>,
    pub gadget: Option<Arc<gadget::Gadget>>,
    pub backend: capture::Backend,
}

/// The camera's queue (capture-queue design A'): one job at a time, since the
/// device cannot be opened twice, with stills coalesced and the queue capped.
///
/// A still request (raw shot, screen, debug) is keyed by everything that
/// decides its result. Requests with the same key that arrive while their
/// batch is still waiting join it and all get that one capture's result, so
/// N identical concurrent requests cost at most two captures (the one already
/// running when they arrive, and the next). The batch's capture is taken only
/// after the batch has the camera, so nobody gets a frame older than their
/// request; there is no freshness window that would reuse an older one.
///
/// At most [`MAX_WAITING`] distinct keys wait at a time: a request for a new
/// key beyond that fails at once with [`Busy`] instead of queueing without
/// limit. Joining a waiting batch is always allowed, since it adds no capture.
///
/// Each batch runs in its own task, so a requester that hangs up neither
/// cancels the capture for the others nor stalls them; a batch whose
/// requesters have all gone is skipped. Recording, calibration and the format
/// list take the camera through [`CaptureQueue::exclusive`] and are not
/// coalesced; stills wait for them as before.
mod capture_queue {
    use std::any::Any;
    use std::collections::HashMap;
    use std::future::Future;
    use std::sync::{Arc, Mutex as StdMutex, PoisonError};

    use tokio::sync::{Mutex, MutexGuard, watch};

    /// Most distinct capture requests that may wait for the camera at once.
    /// A capture takes up to about 30 s on the boards (docs/pi-load.md), so
    /// four waiting batches is already a couple of minutes for the last one;
    /// beyond that a client is better told at once than left hanging.
    pub const MAX_WAITING: usize = 4;

    /// The queue is full: too many different requests are waiting already.
    #[derive(Debug)]
    pub struct Busy;

    impl std::fmt::Display for Busy {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(
                f,
                "camera busy: {MAX_WAITING} different capture requests are already \
                 waiting for it; try again once they are done (identical requests \
                 share one capture and are never refused)"
            )
        }
    }

    impl std::error::Error for Busy {}

    /// What a batch delivers: None until its capture is done.
    type Outcome<T> = Option<Result<Arc<T>, Arc<str>>>;

    /// A batch that has not got the camera yet.
    struct Waiting {
        /// A `watch::Receiver<Outcome<T>>`; the key names `T`.
        rx: Box<dyn Any + Send>,
        /// Requests that joined after the first one (for the tests).
        #[cfg_attr(not(test), allow(dead_code))]
        joined: usize,
    }

    #[derive(Clone, Default)]
    pub struct CaptureQueue {
        lock: Arc<Mutex<()>>,
        waiting: Arc<StdMutex<HashMap<String, Waiting>>>,
    }

    impl CaptureQueue {
        /// The camera for a job that is not coalesced (recording, calibration).
        pub async fn exclusive(&self) -> MutexGuard<'_, ()> {
            self.lock.lock().await
        }

        /// The result of `job` for `key`: either of a waiting batch with the
        /// same key, or of a new batch that runs `job` once it has the camera.
        /// Fails with [`Busy`] when a new batch would exceed [`MAX_WAITING`].
        pub async fn run<T, F, Fut>(&self, key: &str, job: F) -> anyhow::Result<T>
        where
            T: Clone + Send + Sync + 'static,
            F: FnOnce() -> Fut + Send + 'static,
            Fut: Future<Output = anyhow::Result<T>> + Send + 'static,
        {
            // The type is part of the key, so the downcast below cannot fail.
            let key = format!("{}\n{key}", std::any::type_name::<T>());
            let mut rx = {
                let mut waiting = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
                let joined = waiting.get_mut(&key).and_then(|w| {
                    w.joined += 1;
                    w.rx.downcast_ref::<watch::Receiver<Outcome<T>>>().cloned()
                });
                match joined {
                    Some(rx) => rx,
                    None => {
                        if waiting.len() >= MAX_WAITING {
                            return Err(Busy.into());
                        }
                        let (tx, rx) = watch::channel::<Outcome<T>>(None);
                        waiting.insert(
                            key.clone(),
                            Waiting {
                                rx: Box::new(rx.clone()),
                                joined: 0,
                            },
                        );
                        let (lock, all) = (self.lock.clone(), self.waiting.clone());
                        tokio::spawn(async move {
                            let _camera = lock.lock().await;
                            // From here on, requests with this key start a new batch.
                            all.lock()
                                .unwrap_or_else(PoisonError::into_inner)
                                .remove(&key);
                            if tx.receiver_count() == 0 {
                                return; // every requester has gone
                            }
                            let out = job()
                                .await
                                .map(Arc::new)
                                .map_err(|e| Arc::from(format!("{e:#}")));
                            let _ = tx.send(Some(out));
                        });
                        rx
                    }
                }
            };
            let out = match rx.wait_for(Option::is_some).await {
                Ok(o) => o.clone().expect("waited for Some"),
                Err(_) => Err(Arc::from("capture task ended without a result")),
            };
            drop(rx);
            match out {
                // The last one to look takes the frame without a copy.
                Ok(t) => Ok(Arc::try_unwrap(t).unwrap_or_else(|t| (*t).clone())),
                Err(e) => Err(anyhow::anyhow!("{e}")),
            }
        }

        /// Batches waiting for the camera, and how many requests joined them.
        #[cfg(test)]
        fn waiting(&self) -> (usize, usize) {
            let w = self.waiting.lock().unwrap();
            (w.len(), w.values().map(|w| w.joined).sum())
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
        use std::time::Duration;
        use tokio::sync::Semaphore;

        /// A fake capture: counts its runs, waits for a permit, returns its
        /// run number (so sharers of one capture see the same number).
        fn fake(
            runs: &Arc<AtomicUsize>,
            gate: &Arc<Semaphore>,
        ) -> impl FnOnce()
            -> std::pin::Pin<Box<dyn Future<Output = anyhow::Result<usize>> + Send>>
        + Send
        + 'static {
            let (runs, gate) = (runs.clone(), gate.clone());
            move || {
                Box::pin(async move {
                    let n = runs.fetch_add(1, SeqCst) + 1;
                    let _permit = gate.acquire().await?;
                    Ok(n)
                })
            }
        }

        /// Polls `cond` until it holds (with a generous deadline).
        async fn until(what: &str, cond: impl Fn() -> bool) {
            let deadline = std::time::Instant::now() + Duration::from_secs(30);
            while !cond() {
                assert!(std::time::Instant::now() < deadline, "timed out: {what}");
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
        }

        fn spawn_run(
            q: &CaptureQueue,
            key: &str,
            runs: &Arc<AtomicUsize>,
            gate: &Arc<Semaphore>,
        ) -> tokio::task::JoinHandle<anyhow::Result<usize>> {
            let (q, key, job) = (q.clone(), key.to_string(), fake(runs, gate));
            tokio::spawn(async move { q.run(&key, job).await })
        }

        #[tokio::test]
        async fn concurrent_identical_requests_share_at_most_two_captures() {
            let q = CaptureQueue::default();
            let runs = Arc::new(AtomicUsize::new(0));
            let gate = Arc::new(Semaphore::new(0));
            // One capture is running...
            let first = spawn_run(&q, "screen", &runs, &gate);
            until("first capture runs", || runs.load(SeqCst) == 1).await;
            // ...when N identical requests arrive: one batch, N - 1 joined it.
            const N: usize = 8;
            let rest: Vec<_> = (0..N)
                .map(|_| spawn_run(&q, "screen", &runs, &gate))
                .collect();
            until("all requests queued", || q.waiting() == (1, N - 1)).await;
            gate.add_permits(N + 1);
            assert_eq!(first.await.unwrap().unwrap(), 1);
            for r in rest {
                assert_eq!(r.await.unwrap().unwrap(), 2, "shares the second capture");
            }
            assert_eq!(runs.load(SeqCst), 2, "N + 1 requests, two captures");
            assert_eq!(q.waiting(), (0, 0));
        }

        #[tokio::test]
        async fn different_requests_are_not_coalesced() {
            let q = CaptureQueue::default();
            let runs = Arc::new(AtomicUsize::new(0));
            let gate = Arc::new(Semaphore::new(100));
            let a = spawn_run(&q, "screen w=640", &runs, &gate);
            let b = spawn_run(&q, "screen w=1280", &runs, &gate);
            let (a, b) = (a.await.unwrap().unwrap(), b.await.unwrap().unwrap());
            assert_ne!(a, b);
            assert_eq!(runs.load(SeqCst), 2);
        }

        #[tokio::test]
        async fn busy_beyond_max_waiting_distinct_requests() {
            let q = CaptureQueue::default();
            let runs = Arc::new(AtomicUsize::new(0));
            let gate = Arc::new(Semaphore::new(100));
            // A recording holds the camera, so nothing gets to run.
            let recording = q.exclusive().await;
            let waiting: Vec<_> = (0..MAX_WAITING)
                .map(|i| spawn_run(&q, &format!("k{i}"), &runs, &gate))
                .collect();
            until("all batches queued", || q.waiting() == (MAX_WAITING, 0)).await;
            // One more distinct key is refused at once, with a clear error.
            let refused = q.run("one too many", fake(&runs, &gate));
            let err = tokio::time::timeout(Duration::from_secs(5), refused)
                .await
                .expect("refused at once, not queued")
                .unwrap_err();
            assert!(err.downcast_ref::<Busy>().is_some(), "{err:#}");
            assert!(format!("{err:#}").starts_with("camera busy"), "{err:#}");
            // A request identical to a waiting one still joins its batch.
            let joiner = spawn_run(&q, "k0", &runs, &gate);
            until("joined", || q.waiting() == (MAX_WAITING, 1)).await;
            drop(recording);
            let mut got: Vec<_> = Vec::new();
            for r in waiting {
                got.push(r.await.unwrap().unwrap());
            }
            assert_eq!(joiner.await.unwrap().unwrap(), got[0]);
            got.sort();
            assert_eq!(got, (1..=MAX_WAITING).collect::<Vec<_>>());
            assert_eq!(runs.load(SeqCst), MAX_WAITING, "the refused one never ran");
            // Once they are done, new requests are taken again.
            assert!(q.run("later", fake(&runs, &gate)).await.is_ok());
        }

        /// The status and body that `HttpError` turns `err` into.
        async fn http_of(err: anyhow::Error) -> (axum::http::StatusCode, String) {
            use axum::response::IntoResponse;
            let resp = crate::HttpError(err).into_response();
            let status = resp.status();
            let body = axum::body::to_bytes(resp.into_body(), 1 << 16)
                .await
                .unwrap();
            (status, String::from_utf8(body.to_vec()).unwrap())
        }

        #[tokio::test]
        async fn busy_is_http_503() {
            let (status, body) = http_of(anyhow::Error::new(Busy)).await;
            assert_eq!(status, 503);
            assert!(body.starts_with("camera busy"), "{body}");
        }

        #[tokio::test]
        async fn busy_with_context_is_http_503() {
            use anyhow::Context;
            let err = Err::<(), _>(Busy).context("capture").unwrap_err();
            let (status, body) = http_of(err).await;
            assert_eq!(status, 503);
            assert!(body.contains("camera busy"), "{body}");
        }

        #[tokio::test]
        async fn busy_from_a_real_full_queue_is_http_503() {
            let q = CaptureQueue::default();
            let runs = Arc::new(AtomicUsize::new(0));
            let gate = Arc::new(Semaphore::new(100));
            let recording = q.exclusive().await;
            let waiting: Vec<_> = (0..MAX_WAITING)
                .map(|i| spawn_run(&q, &format!("k{i}"), &runs, &gate))
                .collect();
            until("all batches queued", || q.waiting() == (MAX_WAITING, 0)).await;
            let err = q.run("one too many", fake(&runs, &gate)).await.unwrap_err();
            let (status, body) = http_of(err).await;
            assert_eq!(status, 503);
            assert!(body.starts_with("camera busy"), "{body}");
            drop(recording);
            for r in waiting {
                r.await.unwrap().unwrap();
            }
        }

        #[tokio::test]
        async fn non_busy_errors_stay_http_500() {
            let (status, body) = http_of(anyhow::anyhow!("sensor exploded")).await;
            assert_eq!(status, 500);
            assert!(body.starts_with("sensor exploded"), "{body}");
        }

        #[tokio::test]
        async fn errors_are_shared_and_a_gone_requester_does_not_stall_the_rest() {
            let q = CaptureQueue::default();
            let recording = q.exclusive().await;
            let runs = Arc::new(AtomicUsize::new(0));
            let job = {
                let runs = runs.clone();
                move || async move {
                    runs.fetch_add(1, SeqCst);
                    anyhow::Result::<u8>::Err(anyhow::anyhow!("no frame"))
                }
            };
            let first = tokio::spawn({
                let q = q.clone();
                async move { q.run("k", job).await }
            });
            until("queued", || q.waiting() == (1, 0)).await;
            let second = tokio::spawn({
                let q = q.clone();
                async move { q.run("k", || async { Ok(7u8) }).await }
            });
            until("joined", || q.waiting() == (1, 1)).await;
            // The request that started the batch hangs up.
            first.abort();
            assert!(first.await.unwrap_err().is_cancelled());
            drop(recording);
            let err = second.await.unwrap().unwrap_err();
            assert_eq!(format!("{err:#}"), "no frame");
            assert_eq!(runs.load(SeqCst), 1);
        }

        #[tokio::test]
        async fn a_batch_nobody_waits_for_is_skipped() {
            let q = CaptureQueue::default();
            let recording = q.exclusive().await;
            let runs = Arc::new(AtomicUsize::new(0));
            let gate = Arc::new(Semaphore::new(100));
            let gone = spawn_run(&q, "k", &runs, &gate);
            until("queued", || q.waiting() == (1, 0)).await;
            gone.abort();
            let _ = gone.await;
            drop(recording);
            // The camera is free again only after the skipped batch let go.
            drop(q.exclusive().await);
            assert_eq!(runs.load(SeqCst), 0);
            assert_eq!(q.waiting(), (0, 0));
        }
    }
}

use capture_queue::CaptureQueue;

#[derive(Clone)]
pub struct Camera {
    cli: Arc<Cli>,
    backend: capture::Backend,
    config: Arc<RwLock<config::Config>>,
    store: Arc<config::Store>,
    /// One job at a time, stills coalesced, the queue capped.
    queue: CaptureQueue,
    corners: Arc<pipeline::CornerCache>,
    /// Distortion of the CSI module's lens, when it needs undoing.
    lens: Option<lens::Profile>,
    /// λ came from --lens-lambda: calibration measures but does not apply it.
    lens_fixed: bool,
}

/// Decode and measure the lens distortion of one frame (Canny, resize, ~100
/// cost evaluations: CPU-heavy, so only ever called off the async threads).
fn measure_lens_jpeg(
    jpeg: &[u8],
    profile: &lens::Profile,
    crop: Option<libcamera::ScalerCrop>,
) -> anyhow::Result<lens::Measurement> {
    #[cfg(test)]
    {
        *measure_thread_probe::LAST.lock().unwrap() = Some(std::thread::current().id());
    }
    let img = screen::decode_jpeg(jpeg)?;
    lens::measure(&img, &profile.at(img.width(), img.height(), crop))
}

/// Runs [`measure_lens_jpeg`] on the blocking pool. The outer error is a
/// failed task, the inner one a failed measurement.
async fn measure_lens_blocking(
    jpeg: Vec<u8>,
    profile: lens::Profile,
    crop: Option<libcamera::ScalerCrop>,
) -> anyhow::Result<anyhow::Result<lens::Measurement>> {
    tokio::task::spawn_blocking(move || measure_lens_jpeg(&jpeg, &profile, crop))
        .await
        .context("lens measure task")
}

#[cfg(test)]
mod measure_thread_probe {
    pub static LAST: std::sync::Mutex<Option<std::thread::ThreadId>> = std::sync::Mutex::new(None);
}

#[cfg(test)]
mod measure_blocking_tests {
    use super::*;

    #[tokio::test(flavor = "current_thread")]
    async fn lens_measure_runs_off_the_runtime_thread() {
        let img = image::RgbImage::from_fn(64, 48, |x, y| image::Rgb([(x * 4) as u8, y as u8, 9]));
        let jpeg = screen::encode_jpeg(&img, 80).unwrap();
        let profile = lens::for_model("imx708_wide").unwrap();
        let here = std::thread::current().id();
        // Whatever the measurement finds in this image, it must run elsewhere.
        let _ = measure_lens_blocking(jpeg, profile, None).await.unwrap();
        let ran_on = measure_thread_probe::LAST.lock().unwrap().unwrap();
        assert_ne!(ran_on, here, "lens measure ran on the runtime thread");
    }
}

impl Camera {
    fn request(
        &self,
        width: Option<u32>,
        height: Option<u32>,
        skip: Option<u32>,
        quality: Option<u8>,
    ) -> ShotRequest {
        ShotRequest {
            backend: match self.backend.clone() {
                capture::Backend::Csi {
                    settle,
                    autofocus,
                    extra_args,
                    ..
                } => capture::Backend::Csi {
                    settle,
                    autofocus,
                    lock: self
                        .config
                        .try_read()
                        .ok()
                        .and_then(|c| c.camera_lock.clone()),
                    extra_args,
                },
                other => other,
            },
            device: self.cli.device.clone(),
            width: width.or(self.cli.width),
            height: height.or(self.cli.height),
            skip_frames: skip.unwrap_or(self.cli.skip_frames),
            quality: quality.unwrap_or(self.cli.quality),
            frame_timeout: Duration::from_secs(self.cli.frame_timeout),
        }
    }

    async fn shoot(&self, req: ShotRequest) -> anyhow::Result<Shot> {
        let key = format!("shot {req:?}");
        self.queue
            .run(&key, move || async move {
                tokio::task::spawn_blocking(move || capture::take_shot(&req))
                    .await
                    .context("capture task")?
            })
            .await
    }

    fn screen_request(&self, p: &ShotParams) -> anyhow::Result<pipeline::ScreenRequest> {
        let manual_corners = match &p.manual_corners {
            None => None,
            Some(v) if v.len() == 4 => Some([
                (v[0][0], v[0][1]),
                (v[1][0], v[1][1]),
                (v[2][0], v[2][1]),
                (v[3][0], v[3][1]),
            ]),
            Some(_) => anyhow::bail!("manual_corners needs exactly four [x, y] points"),
        };
        Ok(pipeline::ScreenRequest {
            shot: self.request(p.width, p.height, p.skip_frames, p.quality),
            options: screen::Options {
                min_area_ratio: p.min_area_ratio.unwrap_or(0.05).clamp(0.0, 1.0),
                output_width: p.output_width,
                output_height: p.output_height,
                margin_ratio: p.margin_ratio.unwrap_or(0.0).clamp(-0.5, 0.5),
                rotation_degrees: p.rotation_degrees.unwrap_or(0),
                flip_horizontal: p.flip_horizontal.unwrap_or(false),
                flip_vertical: p.flip_vertical.unwrap_or(false),
            },
            manual_corners,
            reuse_detection: p.reuse_detection.unwrap_or(false),
            jpeg_quality: p.quality.unwrap_or(self.cli.quality),
            lens: self.lens_profile(),
            screen: p.screen.map(|n| n as usize),
            region: p.region,
        })
    }

    /// Where recordings are kept.
    fn record_dir(&self) -> PathBuf {
        record_dir_of(&self.cli)
    }

    /// Records with the camera held for the whole run (stills wait for it).
    async fn record(&self, p: &RecordParams) -> anyhow::Result<record::Recording> {
        let req = self.record_request(p)?;
        let dir = self.record_dir();
        let _guard = self.queue.exclusive().await;
        let cache = self.corners.clone();
        tokio::task::spawn_blocking(move || record::record(&req, &cache, &dir))
            .await
            .context("record task")?
    }

    /// Checks the options and fills in the defaults.
    fn record_request(&self, p: &RecordParams) -> anyhow::Result<record::RecordRequest> {
        let seconds = p.seconds.unwrap_or(10);
        if !(1..=60).contains(&seconds) {
            anyhow::bail!("seconds must be 1..60, got {seconds}");
        }
        if let Some(f) = p.fps
            && (!f.is_finite() || f <= 0.0 || f > 240.0)
        {
            anyhow::bail!("fps must be above 0 and at most 240, got {f}");
        }
        if p.screen.is_some() && p.region.is_some() {
            anyhow::bail!("screen and region conflict: give one");
        }
        Ok(record::RecordRequest {
            seconds: seconds as f32,
            fps: p.fps,
            crop: p.crop.unwrap_or(false),
            full_exposure: p.full_exposure.unwrap_or(true),
            analyse: p.analyse.unwrap_or(true),
            mode: p
                .mode
                .as_deref()
                .map(str::parse)
                .transpose()
                .map_err(|e: String| anyhow::anyhow!(e))?
                .unwrap_or_default(),
            screen: self.screen_request(&p.shot_params())?,
        })
    }

    /// The lens with the measured λ when there is one.
    fn lens_profile(&self) -> Option<lens::Profile> {
        let p = self.lens?;
        let measured = (!self.lens_fixed)
            .then(|| self.config.try_read().ok().and_then(|c| c.lens_lambda))
            .flatten();
        Some(measured.map_or(p, |l| p.with_lambda(l)))
    }

    async fn screen(
        &self,
        req: pipeline::ScreenRequest,
        debug: bool,
    ) -> anyhow::Result<pipeline::ScreenShot> {
        let key = format!("{} {req:?}", if debug { "debug" } else { "screen" });
        let cache = self.corners.clone();
        self.queue
            .run(&key, move || async move {
                tokio::task::spawn_blocking(move || {
                    if debug {
                        pipeline::take_debug(&req, &cache)
                    } else {
                        pipeline::take_screen(&req, &cache)
                    }
                })
                .await
                .context("capture task")?
            })
            .await
    }

    /// Measures focus / exposure / white balance on the CSI camera and stores
    /// them as the lock for all later captures; on a wide-angle module also
    /// measures the lens distortion from the screen's edges. Returns the lock,
    /// a preview and what the lens measurement found.
    pub async fn calibrate(
        &self,
    ) -> anyhow::Result<(libcamera::CameraLock, Vec<u8>, Option<String>)> {
        let _guard = self.queue.exclusive().await;
        let capture::Backend::Csi {
            settle,
            autofocus,
            extra_args,
            ..
        } = self.backend.clone()
        else {
            anyhow::bail!(
                "calibration needs the CSI camera (a UVC webcam keeps its own automatic settings)"
            );
        };
        let req = libcamera::CsiRequest {
            width: self.cli.width,
            height: self.cli.height,
            settle,
            quality: self.cli.quality,
            autofocus,
            lock: None,
            extra_args,
        };
        let start = self.lens_profile();
        let (lock, frame) = tokio::task::spawn_blocking(move || libcamera::calibrate(&req))
            .await
            .context("calibration task")??;
        let measured = match start {
            Some(p) => Some(measure_lens_blocking(frame.jpeg.clone(), p, frame.crop).await?),
            None => None,
        };
        let mut cfg = self.config.read().await.clone();
        cfg.camera_lock = Some(lock.clone());
        let note = match measured {
            None => None,
            Some(Err(e)) => Some(format!(
                "lens not measured, keeping λ {:.4}: {e:#}",
                self.lens_profile().map_or(0.0, |p| p.lambda)
            )),
            Some(Ok(m)) if self.lens_fixed => Some(format!(
                "lens measured {m}; not applied because --lens-lambda is set"
            )),
            Some(Ok(m)) => {
                cfg.lens_lambda = Some(m.lambda);
                Some(format!("lens measured and applied: {m}"))
            }
        };
        self.store.save(&cfg)?;
        *self.config.write().await = cfg;
        Ok((lock, frame.jpeg, note))
    }

    pub async fn unlock(&self) -> anyhow::Result<()> {
        let mut cfg = self.config.read().await.clone();
        cfg.camera_lock = None;
        self.store.save(&cfg)?;
        *self.config.write().await = cfg;
        Ok(())
    }

    /// What the camera can capture: V4L2's format list for a UVC webcam,
    /// libcamera's camera list (sensor, modes) for a CSI module, where the
    /// V4L2 node is the ISP's and lists every format at a meaningless size.
    async fn formats(&self) -> anyhow::Result<String> {
        let _guard = self.queue.exclusive().await;
        if matches!(self.backend, capture::Backend::Csi { .. }) {
            return tokio::task::spawn_blocking(libcamera::describe)
                .await
                .context("camera list task");
        }
        let device = self.cli.device.clone();
        let formats = tokio::task::spawn_blocking(move || capture::list_formats(&device))
            .await
            .context("format task")??;
        Ok(formats
            .iter()
            .map(|f| f.to_string())
            .collect::<Vec<_>>()
            .join("\n"))
    }
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema, Default)]
struct ShotParams {
    /// Return the raw camera frame instead of the detected screen (default false).
    raw: Option<bool>,
    /// Reuse the corners from the previous detection instead of detecting again (default false; faster when the camera does not move).
    reuse_detection: Option<bool>,
    /// Which screen when several are in view: the number capture_debug draws on each (1 = leftmost). Finds every screen, so it takes longer; omit for the single most screen-like one.
    screen: Option<u32>,
    /// A rough box [x0, y0, x1, y1] around the wanted screen, in pixels of the capture_debug frame; the screen is detected inside it. A little larger than the screen is best; it need not be exact.
    region: Option<[f32; 4]>,
    /// Four [x, y] points in pixels of the capture_debug frame, any order, overriding detection.
    manual_corners: Option<Vec<[f32; 2]>>,
    /// Width of the rectified screen image; defaults to the detected size.
    output_width: Option<u32>,
    /// Height of the rectified screen image; defaults to the detected size.
    output_height: Option<u32>,
    /// Shrink (positive) or grow (negative) the detected quad toward its centre, as a fraction (-0.5..0.5).
    margin_ratio: Option<f32>,
    /// Rotate the result by 0, 90, 180 or 270 degrees (default 0: the image comes out the way the camera sees it).
    rotation_degrees: Option<i32>,
    /// Mirror the result left-right (default false).
    flip_horizontal: Option<bool>,
    /// Mirror the result top-bottom (default false).
    flip_vertical: Option<bool>,
    /// Smallest candidate area as a fraction of the frame (default 0.05).
    min_area_ratio: Option<f32>,
    /// Camera capture width; must be given together with height. Defaults to the camera's largest size.
    width: Option<u32>,
    /// Camera capture height.
    height: Option<u32>,
    /// Frames to discard before keeping one, so auto-exposure can settle (default 10).
    skip_frames: Option<u32>,
    /// JPEG quality 1-100 of the returned image (default 85).
    quality: Option<u8>,
}

/// Options of the `record` tool; the screen selection is take_screenshot's.
#[derive(Debug, Default, serde::Deserialize, schemars::JsonSchema)]
struct RecordParams {
    /// How long to record, in seconds (1-60, default 10). The camera is held for that long: take_screenshot and the other camera tools wait.
    seconds: Option<u32>,
    /// Frames per second to ask for. Omit for the highest the board's mode allows; a value above the mode's maximum is clamped, and the reply says what the camera got.
    fps: Option<f32>,
    /// Crop the video to the detected screen instead of the whole camera frame (default false).
    crop: Option<bool>,
    /// Expose for the whole frame interval so no gap between exposures can hide a one-frame glitch (default true; false lets auto exposure choose).
    full_exposure: Option<bool>,
    /// Run the glitch finder on the screen region and return the worst events with stills (default true).
    analyse: Option<bool>,
    /// Sensor mode (fps against field of view): auto (default: the fast mode when fps is above the full mode's maximum and the screen is inside its view), full (whole sensor, 2304x1296 on the LicheeRV, up to 56 fps) or fast (the central two thirds, 1536x864, up to 120 fps; the screen must fit inside it or the full mode is used and the reply says so). Boards with one mode ignore it and say so.
    mode: Option<String>,
    /// Reuse the corners from the previous detection instead of detecting again (default false; faster when the camera does not move).
    reuse_detection: Option<bool>,
    /// Which screen when several are in view: the number capture_debug draws on each (1 = leftmost). Finds every screen, so it takes longer; omit for the single most screen-like one.
    screen: Option<u32>,
    /// A rough box [x0, y0, x1, y1] around the wanted screen, in pixels of the capture_debug frame; the screen is detected inside it. A little larger than the screen is best; it need not be exact. In a URL query: region=x0,y0,x1,y1.
    region: Option<[f32; 4]>,
    /// Four [x, y] points in pixels of the capture_debug frame, any order, overriding detection.
    manual_corners: Option<Vec<[f32; 2]>>,
    /// Smallest candidate area as a fraction of the frame (default 0.05).
    min_area_ratio: Option<f32>,
}

impl RecordParams {
    /// The screen-selection part as take_screenshot's parameters.
    fn shot_params(&self) -> ShotParams {
        ShotParams {
            reuse_detection: self.reuse_detection,
            screen: self.screen,
            region: self.region,
            manual_corners: self.manual_corners.clone(),
            min_area_ratio: self.min_area_ratio,
            ..Default::default()
        }
    }

    /// From a URL query (`seconds`, `fps`, `crop`, `full_exposure`, `analyse`, `mode`,
    /// `screen`, `region=x0,y0,x1,y1`, `reuse` / `reuse_detection`, `min_area_ratio`);
    /// booleans are 1/0 or true/false.
    fn from_query(q: &HashMap<String, String>) -> anyhow::Result<Self> {
        fn get<T: std::str::FromStr>(
            q: &HashMap<String, String>,
            k: &str,
        ) -> anyhow::Result<Option<T>> {
            q.get(k)
                .filter(|v| !v.is_empty())
                .map(|v| {
                    v.parse::<T>()
                        .map_err(|_| anyhow::anyhow!("query parameter {k}: bad value {v:?}"))
                })
                .transpose()
        }
        fn flag(q: &HashMap<String, String>, k: &str) -> anyhow::Result<Option<bool>> {
            match q.get(k).map(String::as_str) {
                None | Some("") => Ok(None),
                Some("1" | "true" | "on" | "yes") => Ok(Some(true)),
                Some("0" | "false" | "off" | "no") => Ok(Some(false)),
                Some(v) => anyhow::bail!("query parameter {k}: expected 1 or 0, got {v:?}"),
            }
        }
        let region = match q.get("region").map(String::as_str) {
            None | Some("") => None,
            Some(s) => {
                let v: Vec<f32> = s
                    .split(',')
                    .map(|p| p.trim().parse::<f32>())
                    .collect::<Result<_, _>>()
                    .map_err(|_| anyhow::anyhow!("region needs four numbers x0,y0,x1,y1"))?;
                Some(
                    <[f32; 4]>::try_from(v)
                        .map_err(|_| anyhow::anyhow!("region needs four numbers x0,y0,x1,y1"))?,
                )
            }
        };
        Ok(Self {
            seconds: get(q, "seconds")?,
            fps: get(q, "fps")?,
            crop: flag(q, "crop")?,
            full_exposure: flag(q, "full_exposure")?,
            analyse: flag(q, "analyse")?,
            mode: q.get("mode").filter(|v| !v.is_empty()).cloned(),
            reuse_detection: flag(q, "reuse_detection")?.or(flag(q, "reuse")?),
            screen: get(q, "screen")?,
            region,
            manual_corners: None,
            min_area_ratio: get(q, "min_area_ratio")?,
        })
    }
}

/// The setup hotspot's WPA2 password: the flag, else the trimmed content of
/// the password file, else the default. Empty means an open hotspot;
/// anything else must be a valid WPA2 passphrase (8+ characters).
fn hotspot_password(cli: &Cli) -> anyhow::Result<String> {
    let password = match &cli.hotspot_password {
        Some(p) => p.clone(),
        None => std::fs::read_to_string(&cli.hotspot_password_file)
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|_| DEFAULT_HOTSPOT_PASSWORD.to_string()),
    };
    if !password.is_empty() && password.len() < 8 {
        anyhow::bail!("hotspot password must be at least 8 characters");
    }
    Ok(password)
}

/// The Wi-Fi regulatory domain: the flag, else the country file (two letters,
/// upper-cased), else none.
fn wifi_country(cli: &Cli) -> Option<String> {
    cli.wifi_country.clone().or_else(|| {
        std::fs::read_to_string(&cli.wifi_country_file)
            .ok()
            .map(|s| s.trim().to_uppercase())
            .filter(|s| s.len() == 2)
    })
}

fn csi_backend(cli: &Cli, info: Option<&libcamera::CameraInfo>) -> capture::Backend {
    capture::Backend::Csi {
        settle: Duration::from_millis(cli.csi_settle_ms),
        autofocus: info.is_some_and(|i| i.autofocus),
        lock: None, // filled per request from the saved calibration
        extra_args: cli.csi_args.split_whitespace().map(String::from).collect(),
    }
}

#[derive(Clone)]
struct TailvisionServer {
    camera: Camera,
    gadget: Option<Arc<gadget::Gadget>>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema, Default)]
struct CalibrateParams {
    /// true (default): measure and lock; false: clear the lock and return to automatic.
    lock: Option<bool>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema, Default)]
struct TapParams {
    /// X in pixels of the last take_screenshot image (or of the raw frame when frame_coords is true).
    x: f32,
    /// Y in pixels of the last take_screenshot image.
    y: f32,
    /// Interpret x/y as pixels of the capture_debug frame instead of screenshot pixels.
    frame_coords: Option<bool>,
    /// How long the finger stays down, in ms (default 60; use 800+ for a long press).
    hold_ms: Option<u64>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema, Default)]
struct SwipeParams {
    /// Start X in pixels of the last take_screenshot image.
    x1: f32,
    y1: f32,
    /// End X in pixels of the last take_screenshot image.
    x2: f32,
    y2: f32,
    /// Interpret the points as pixels of the capture_debug frame instead of screenshot pixels.
    frame_coords: Option<bool>,
    /// Duration of the gesture in ms (default 300).
    duration_ms: Option<u64>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema, Default)]
struct TextParams {
    /// Printable ASCII text; "\n" presses Enter, "\t" presses Tab. Other characters are skipped.
    text: String,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema, Default)]
struct KeyParams {
    /// Key name: a single character, or enter, esc, tab, backspace, space, up, down, left, right, home, end, pageup, pagedown, delete, f1..f12.
    key: String,
    /// Modifiers joined with "+", e.g. "ctrl", "ctrl+shift", "alt", "gui".
    modifiers: Option<String>,
}

/// How a tool can fail. Bad arguments are the caller's mistake and go back as
/// a JSON-RPC invalid_params error; everything that fails while the tool runs
/// (no camera, no gadget, a failed calibration) is a tool execution error: a
/// CallToolResult with isError=true, so the model reads the text (MCP spec,
/// "Error handling").
enum ToolFail {
    Args(ErrorData),
    Run(String),
}

impl From<ErrorData> for ToolFail {
    fn from(e: ErrorData) -> Self {
        ToolFail::Args(e)
    }
}

impl From<anyhow::Error> for ToolFail {
    fn from(e: anyhow::Error) -> Self {
        ToolFail::Run(format!("{e:#}"))
    }
}

impl From<tokio::task::JoinError> for ToolFail {
    fn from(e: tokio::task::JoinError) -> Self {
        ToolFail::Run(e.to_string())
    }
}

fn bad_args(e: anyhow::Error) -> ToolFail {
    ToolFail::Args(ErrorData::invalid_params(format!("{e:#}"), None))
}

/// The one place a tool's outcome becomes the wire form.
fn tool_outcome(r: Result<CallToolResult, ToolFail>) -> Result<CallToolResult, ErrorData> {
    match r {
        Ok(r) => Ok(r),
        Err(ToolFail::Args(e)) => Err(e),
        Err(ToolFail::Run(msg)) => Ok(CallToolResult::error(vec![ContentBlock::text(msg)])),
    }
}

fn image_result(jpeg: &[u8], note: String) -> CallToolResult {
    let b64 = base64::engine::general_purpose::STANDARD.encode(jpeg);
    CallToolResult::success(vec![
        ContentBlock::image(b64, "image/jpeg"),
        ContentBlock::text(note),
    ])
}

/// Swipe duration: default 300 ms, clamped to 50..=10000 ms.
fn gesture_duration(ms: Option<u64>) -> Duration {
    Duration::from_millis(ms.unwrap_or(300).clamp(50, 10_000))
}

/// Tap hold time: default 60 ms, at most 10000 ms.
fn tap_hold(ms: Option<u64>) -> Duration {
    Duration::from_millis(ms.unwrap_or(60).min(10_000))
}

#[tool_router]
impl TailvisionServer {
    fn new(camera: Camera, gadget: Option<Arc<gadget::Gadget>>) -> Self {
        Self { camera, gadget }
    }

    fn gadget(&self) -> Result<Arc<gadget::Gadget>, ToolFail> {
        self.gadget.clone().ok_or_else(|| {
            ToolFail::Run(
                "USB gadget is not active: the unit's USB port must be in peripheral mode and plugged into the device under test"
                    .into(),
            )
        })
    }

    fn point(&self, x: f32, y: f32, frame_coords: bool) -> Result<(u16, u16), ErrorData> {
        let g = self.camera.corners.geometry().ok_or_else(|| {
            ErrorData::invalid_params(
                "call take_screenshot first so the screen position is known",
                None,
            )
        })?;
        let (u, v) = if frame_coords {
            g.frame_to_screen(x, y)
        } else {
            g.screenshot_to_screen(x, y)
        }
        .map_err(|e| ErrorData::invalid_params(format!("{e:#}"), None))?;
        Ok(touch::to_digitizer(u, v))
    }

    #[tool(
        name = "tap",
        description = "Touch the device's screen at a point given in pixels of the last take_screenshot image (top-left origin). Returns after the finger lifts; take a new screenshot to see the result.",
        annotations(read_only_hint = false, idempotent_hint = false)
    )]
    async fn tap(&self, Parameters(p): Parameters<TapParams>) -> Result<CallToolResult, ErrorData> {
        tool_outcome(
            async {
                let g = self.gadget()?;
                let (x, y) = self.point(p.x, p.y, p.frame_coords.unwrap_or(false))?;
                let hold = tap_hold(p.hold_ms);
                tokio::task::spawn_blocking(move || g.tap(x, y, hold)).await??;
                Ok(CallToolResult::success(vec![ContentBlock::text(format!(
                    "tapped ({:.0}, {:.0}) → digitizer ({x}, {y}), held {} ms",
                    p.x,
                    p.y,
                    hold.as_millis()
                ))]))
            }
            .await,
        )
    }

    #[tool(
        name = "swipe",
        description = "Drag a finger across the device's screen between two points given in pixels of the last take_screenshot image.",
        annotations(read_only_hint = false, idempotent_hint = false)
    )]
    async fn swipe(
        &self,
        Parameters(p): Parameters<SwipeParams>,
    ) -> Result<CallToolResult, ErrorData> {
        tool_outcome(
            async {
                let g = self.gadget()?;
                let fc = p.frame_coords.unwrap_or(false);
                let from = self.point(p.x1, p.y1, fc)?;
                let to = self.point(p.x2, p.y2, fc)?;
                let duration = gesture_duration(p.duration_ms);
                tokio::task::spawn_blocking(move || g.swipe(from, to, duration)).await??;
                Ok(CallToolResult::success(vec![ContentBlock::text(format!(
                    "swiped {from:?} → {to:?} over {} ms",
                    duration.as_millis()
                ))]))
            }
            .await,
        )
    }

    #[tool(
        name = "type_text",
        description = "Type text on the device through the USB keyboard (US layout, printable ASCII, newline = Enter, tab = Tab; other characters are skipped). Keys go through whatever the device has focused, its input method included.",
        annotations(read_only_hint = false, idempotent_hint = false)
    )]
    async fn type_text(
        &self,
        Parameters(p): Parameters<TextParams>,
    ) -> Result<CallToolResult, ErrorData> {
        tool_outcome(
            async {
                let g = self.gadget()?;
                let text = p.text.clone();
                let n = tokio::task::spawn_blocking(move || g.type_text(&text)).await??;
                Ok(CallToolResult::success(vec![ContentBlock::text(format!(
                    "typed {n} of {} characters",
                    p.text.chars().count()
                ))]))
            }
            .await,
        )
    }

    #[tool(
        name = "press_key",
        description = "Press one key on the device through the USB keyboard, optionally with modifiers (e.g. key=\"c\", modifiers=\"ctrl\").",
        annotations(read_only_hint = false, idempotent_hint = false)
    )]
    async fn press_key(
        &self,
        Parameters(p): Parameters<KeyParams>,
    ) -> Result<CallToolResult, ErrorData> {
        tool_outcome(
            async {
                // Arguments are checked before the gadget, so a typo is an
                // argument error even on a unit without a gadget.
                let (mut modifiers, code) = gadget::key_name_to_usage(&p.key).ok_or_else(|| {
                    ErrorData::invalid_params(format!("unknown key {:?}", p.key), None)
                })?;
                if let Some(m) = &p.modifiers {
                    modifiers |= gadget::parse_modifiers(m).map_err(bad_args)?;
                }
                let g = self.gadget()?;
                tokio::task::spawn_blocking(move || g.key(modifiers, code)).await??;
                Ok(CallToolResult::success(vec![ContentBlock::text(format!(
                    "pressed {} (modifiers 0x{modifiers:02x})",
                    p.key
                ))]))
            }
            .await,
        )
    }

    #[tool(
        name = "take_screenshot",
        description = "Photograph the LCD the webcam is pointed at and return just the screen, perspective-corrected, as a JPEG. The screen is auto-detected each time unless reuse_detection or manual_corners is given; pass raw=true for the whole camera frame. The image comes out the way the camera sees it: the camera may be held at any angle and may move between calls, and the unit never guesses which way is up. If the text reads sideways or upside down, call again with rotation_degrees (90, 180 or 270); tap and swipe coordinates always refer to the image you received, whichever rotation it had.",
        annotations(read_only_hint = true, idempotent_hint = true)
    )]
    async fn take_screenshot(
        &self,
        Parameters(p): Parameters<ShotParams>,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, ErrorData> {
        let progress = record_progress::Progress::from_context(&ctx);
        tool_outcome(
            async {
                if p.raw.unwrap_or(false) {
                    let req = self
                        .camera
                        .request(p.width, p.height, p.skip_frames, p.quality);
                    let shot = record_progress::with_heartbeat(
                        &progress,
                        SHOT_HEARTBEAT,
                        self.camera.shoot(req),
                    )
                    .await?;
                    let note = format!(
                        "raw {}x{} {} frame, {} bytes JPEG, {} frames skipped",
                        shot.width,
                        shot.height,
                        shot.fourcc,
                        shot.jpeg.len(),
                        shot.frames_skipped
                    );
                    return Ok(image_result(&shot.jpeg, note));
                }
                let req = self.camera.screen_request(&p).map_err(bad_args)?;
                let shot = record_progress::with_heartbeat(
                    &progress,
                    SHOT_HEARTBEAT,
                    self.camera.screen(req, false),
                )
                .await?;
                Ok(image_result(&shot.jpeg, pipeline::describe(&shot)))
            }
            .await,
        )
    }

    #[tool(
        name = "capture_debug",
        description = "Return the camera frame (with a wide-angle module's lens distortion removed) with every screen found outlined in yellow and numbered from the left (pass that number as take_screenshot's screen, or a rough box around the one you want as its region), and the outline take_screenshot would use in green (big dot = top-left), to check or tune the detection.",
        annotations(read_only_hint = true, idempotent_hint = true)
    )]
    async fn capture_debug(
        &self,
        Parameters(p): Parameters<ShotParams>,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, ErrorData> {
        let progress = record_progress::Progress::from_context(&ctx);
        tool_outcome(
            async {
                let t0 = std::time::Instant::now();
                let req = self.camera.screen_request(&p).map_err(bad_args)?;
                let shot = record_progress::with_heartbeat(
                    &progress,
                    SHOT_HEARTBEAT,
                    self.camera.screen(req, true),
                )
                .await?;
                let note = pipeline::describe(&shot);
                // The per-phase times (capture, decode, detect, warp) are in the
                // pipeline's "screenshot" line; this one adds the call's total and reply size.
                tracing::info!(
                    total_ms = t0.elapsed().as_millis() as u64,
                    reply_bytes = shot.jpeg.len() + note.len(),
                    "capture_debug"
                );
                Ok(image_result(&shot.jpeg, note))
            }
            .await,
        )
    }

    #[tool(
        name = "calibrate_camera",
        description = "Measure focus, exposure and white balance once on the CSI camera and lock them for all later screenshots (consistent images, no settling). On a wide-angle module it also measures the lens distortion from the screen's edges, so have the screen large in the frame and showing something bright. Pass lock=false to return to automatic.",
        annotations(read_only_hint = false, idempotent_hint = true)
    )]
    async fn calibrate_camera(
        &self,
        Parameters(p): Parameters<CalibrateParams>,
    ) -> Result<CallToolResult, ErrorData> {
        tool_outcome(
            async {
                if !p.lock.unwrap_or(true) {
                    self.camera.unlock().await?;
                    return Ok(CallToolResult::success(vec![ContentBlock::text(
                        "camera back to automatic focus, exposure and white balance",
                    )]));
                }
                let (lock, jpeg, lens) = self.camera.calibrate().await?;
                let mut note = format!("camera locked: {lock}");
                if let Some(l) = lens {
                    note.push_str("; ");
                    note.push_str(&l);
                }
                Ok(image_result(&jpeg, note))
            }
            .await,
        )
    }

    #[tool(
        name = "record",
        description = "Record seconds (1-60, default 10) of video from the camera as an H.264 MP4 (hardware encoder) and look for screen glitches in it: the point is to catch corruption or flicker that happens once every few seconds and may last a single display frame, without you watching the video. The camera is held for the whole recording, so take_screenshot and the other camera tools wait; the call returns when the recording is done (up to about a minute). Options: seconds; fps (omit for the highest the board's sensor mode allows; the reply says what the camera got, and an fps above the mode's maximum is clamped); crop=true records only the detected screen instead of the whole frame; mode (auto, full or fast: on the LicheeRV fast is a 1536x864 crop of the sensor's centre that reaches 120 fps, full is 2304x1296 up to 56 fps; auto picks fast when fps is above 56 and the screen fits its view, otherwise full, and the reply states the mode, fps and exposure); full_exposure (default true) exposes for the whole frame interval so no gap between exposures can hide a one-frame event; analyse (default true) runs the glitch finder; the screen selection is take_screenshot's (screen, region, reuse_detection, manual_corners, min_area_ratio). The reply is small: a text report, links to the MP4 and to report.json (download them with the same Bearer key; they are not embedded), and up to 3 stills of the worst events. Reading the glitch report: events are listed worst first with the frame number and time; kinds are Transient (one or two frames differ from both neighbours: the classic one-frame corruption), Flicker (a brightness step up and back), Tear (content shifted or torn along a line) and Jump (an abrupt lasting change: a screen switch or blanking). Each has a score in percent of the screen's contrast next to the baseline of normal frame-to-frame change: UI animation shows as many events with scores near the baseline that move on, while one-frame corruption is a high score that returns to the neighbouring frames' content. Each glitch-N.jpg shows before | glitch | after | difference. Rolling-shutter and refresh banding (dark horizontal bands drifting through the picture because the camera and the display refresh differently) is reported apart and is not a glitch; it appears in every frame, not as a one-frame event. A hand or object moving in front of the screen is not a glitch either, and a camera that moves is reported as scene movement. Limits: needs a CSI camera module (a UVC webcam cannot record), and a board without a hardware H.264 route or without a recording backend says so in the error; the recordings of the last few runs are kept on the unit.",
        annotations(read_only_hint = false, idempotent_hint = false)
    )]
    async fn record(
        &self,
        Parameters(p): Parameters<RecordParams>,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResult, ErrorData> {
        tool_outcome(
            async {
                // Bad options are the caller's mistake, not a camera failure.
                self.camera.record_request(&p).map_err(bad_args)?;
                let host = ctx
                    .extensions
                    .get::<axum::http::request::Parts>()
                    .and_then(|parts| parts.headers.get(header::HOST))
                    .and_then(|h| h.to_str().ok())
                    .map(str::to_owned);
                let rec = self.camera.record(&p).await?;
                Ok(record_result(&rec, host.as_deref()))
            }
            .await,
        )
    }

    #[tool(
        name = "list_formats",
        description = "What the camera can capture: pixel formats and frame sizes of a UVC webcam, or the sensor and its modes for a CSI camera module.",
        annotations(read_only_hint = true, idempotent_hint = true)
    )]
    async fn list_formats(&self) -> Result<CallToolResult, ErrorData> {
        tool_outcome(
            async {
                let text = self.camera.formats().await?;
                Ok(CallToolResult::success(vec![ContentBlock::text(text)]))
            }
            .await,
        )
    }
}

/// What an agent needs to know to drive a device through this unit.
const INSTRUCTIONS: &str = "\
tailvision is a camera looking at a device's LCD, plus a USB touchscreen and keyboard plugged into that \
same device. The loop is: take_screenshot, read it, act with tap / swipe / type_text / press_key, then \
take_screenshot again to see the result. Nothing here reads the device's state except through the camera.\n\
\n\
Screenshots. take_screenshot finds the LCD in the camera frame and returns just the screen, \
perspective-corrected. Its reply says how it went: the corners it used (Auto, Cached or Manual) and \
how much of the frame the screen fills. tap and swipe coordinates are pixels of the LAST take_screenshot \
image, whatever its size and rotation, so take a screenshot before tapping and after every action. The \
image comes out the way the camera sees it; the unit never guesses which way is up. If text reads \
sideways or upside down, pass rotation_degrees (90, 180 or 270) and keep passing it. output_width \
(800-1280) gives smaller, faster images for reading a layout; omit it to read small text. When the camera \
has not moved, reuse_detection=true skips detection and is faster.\n\
\n\
Several screens. A wide-angle camera may see more than one screen. capture_debug outlines every screen it \
finds in yellow and numbers them from the left; take_screenshot with screen=N returns that one (slower: it \
looks for all of them). When the numbering misses the screen you want or outlines something else, look at \
the capture_debug image yourself and pass region=[x0,y0,x1,y1], a rough box around that screen in its pixels \
(a little larger than the screen): the screen is detected inside the box. Either way reuse_detection=true \
keeps it while the camera stays put. Touch only reaches the device the USB cable is plugged into, so tap \
only on that device's screen.\n\
\n\
When detection is off (fill far from 30-70%, corners not on the LCD, bezel or desk in the picture), call \
capture_debug: the raw frame with the chosen outline drawn on it (big dot = top-left). Usual causes: the \
screen shows mostly dark content (the detector looks for a lit panel: put something bright on the device \
first, or pin the corners), the screen overflows the frame (move the camera back), a sticker or light \
object on the bezel, reflections. Remedies: min_area_ratio (0.2-0.4) ignores small candidates such as \
windows or icons; margin_ratio (0.01-0.03) trims a sliver of bezel; manual_corners=[[x,y],[x,y],[x,y],[x,y]] \
in pixels read off capture_debug, pins the screen until the camera moves.\n\
\n\
Touch. Taps go to whatever the unit's USB cable is plugged into, scaled to that device's whole display, \
so the camera must be looking at that display. tap is finger down for hold_ms (default 60) then up; \
800+ for a long press. swipe drags between two points over duration_ms (scroll, slide to unlock, \
drag). Expect the device to take a moment: screenshot again rather than tapping twice.\n\
\n\
Keyboard. US layout. type_text sends printable ASCII; \\n is Enter, \\t is Tab, anything else is \
skipped (no kana, no accents). press_key sends one named key (enter, esc, tab, backspace, space, \
arrows, home, end, pageup, pagedown, delete, f1-f12, or a character) with modifiers such as ctrl, \
ctrl+shift, alt, gui. Keys land in whatever the device has focused, including its input method: on a \
device with a Japanese IME in kana mode, letters turn into kana and Enter confirms the conversion \
instead of submitting. Check the screenshot after typing; switch the IME off first when it matters.\n\
\n\
calibrate_camera locks focus, exposure and white balance as they are now, for consistent and faster \
shots on a fixed rig; lock=false returns to automatic. On a wide-angle module it also measures the \
lens distortion from the screen's edges (screen large in the frame, showing something bright). Redo it \
when the camera, the device or the lighting moves. list_formats tells what the camera can capture.\n\
\n\
Recording. record films the screen for seconds (1-60, default 10) as an H.264 MP4 and runs a glitch finder on \
it, to catch corruption or flicker that happens once every few seconds and may last a single display frame, \
which no screenshot would show. It holds the camera for the whole time (take_screenshot waits), then returns \
a text report, links to video.mp4 and report.json (fetch them with the same Bearer key) and up to 3 stills of \
the worst events (before | glitch | after | difference). Events come worst first with frame number and time; \
Transient (one or two frames differ from both neighbours) is the one-frame corruption, Flicker a brightness \
step, Tear shifted or torn content, Jump a lasting change. Compare each score with the baseline of normal \
frame-to-frame change in the report: animation gives many events near the baseline, corruption stands out and \
returns. Banding (bands from the camera and display refresh beating) is reported apart and is not a glitch; \
a hand in front of the screen or a moving camera is flagged, not a glitch. Use crop=true to record just the \
screen, fps to ask for a rate (clamped to the mode's maximum, the reply says what you got), reuse_detection=true \
when the camera has not moved. A board that cannot record says so in the error.";

#[tool_handler]
impl ServerHandler for TailvisionServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(
                Implementation::new(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"))
                    .with_description(
                        "Camera KVM: screenshots of a device's LCD, USB touch and keyboard into it",
                    ),
            )
            .with_instructions(INSTRUCTIONS)
    }
}

struct HttpError(anyhow::Error);

impl IntoResponse for HttpError {
    fn into_response(self) -> Response {
        tracing::warn!(error = %format!("{:#}", self.0), "HTTP request failed");
        let status = if self.0.downcast_ref::<capture_queue::Busy>().is_some() {
            StatusCode::SERVICE_UNAVAILABLE
        } else {
            StatusCode::INTERNAL_SERVER_ERROR
        };
        (status, format!("{:#}\n", self.0)).into_response()
    }
}

impl From<anyhow::Error> for HttpError {
    fn from(e: anyhow::Error) -> Self {
        Self(e)
    }
}

/// `GET /shot.jpg?w=1280&h=720&skip=10&q=85` (raw frame),
/// `GET /screen.jpg` (detected screen, plus `ow`/`oh`/`reuse=1`), `GET /debug.jpg` (outline drawn).
async fn shot_jpg(
    State(app): State<App>,
    Query(q): Query<HashMap<String, String>>,
) -> Result<Response, HttpError> {
    let shot = app
        .camera
        .shoot(params_from_query(&app, &q).await?.shot)
        .await?;
    Ok(jpeg_response(shot.jpeg))
}

async fn screen_jpg(
    State(app): State<App>,
    Query(q): Query<HashMap<String, String>>,
) -> Result<Response, HttpError> {
    let shot = app
        .camera
        .screen(params_from_query(&app, &q).await?, false)
        .await?;
    Ok(jpeg_response(shot.jpeg))
}

async fn debug_jpg(
    State(app): State<App>,
    Query(q): Query<HashMap<String, String>>,
) -> Result<Response, HttpError> {
    let shot = app
        .camera
        .screen(params_from_query(&app, &q).await?, true)
        .await?;
    Ok(jpeg_response(shot.jpeg))
}

fn jpeg_response(jpeg: Vec<u8>) -> Response {
    (
        [
            (header::CONTENT_TYPE, "image/jpeg"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        jpeg,
    )
        .into_response()
}

async fn params_from_query(
    app: &App,
    q: &HashMap<String, String>,
) -> anyhow::Result<pipeline::ScreenRequest> {
    let num = |k: &str| {
        q.get(k)
            .map(|v| {
                v.parse::<u32>()
                    .with_context(|| format!("query parameter {k}"))
            })
            .transpose()
    };
    let p = ShotParams {
        width: num("w")?,
        height: num("h")?,
        skip_frames: num("skip")?,
        quality: num("q")?.map(|v| v.min(100) as u8),
        output_width: num("ow")?,
        output_height: num("oh")?,
        reuse_detection: Some(q.get("reuse").is_some_and(|v| v == "1")),
        ..Default::default()
    };
    app.camera.screen_request(&p)
}

/// Most stills in a `record` reply, and the size each may have (the whole
/// reply stays well under 200 KB with the base64 growth).
/// Spacing of the progress heartbeats while a screenshot call waits for the camera.
const SHOT_HEARTBEAT: std::time::Duration = std::time::Duration::from_secs(5);

const REPLY_STILLS: usize = 3;
const STILL_MAX_BYTES: usize = 40 * 1024;

/// A JPEG of at most `max` bytes: the original when it fits, else scaled
/// down and re-encoded with a falling quality.
fn shrink_jpeg(jpeg: &[u8], max: usize) -> Option<Vec<u8>> {
    if jpeg.len() <= max {
        return Some(jpeg.to_vec());
    }
    let img = image::load_from_memory_with_format(jpeg, image::ImageFormat::Jpeg)
        .ok()?
        .to_rgb8();
    let mut width = img.width().min(640);
    for quality in [70u8, 55, 40, 30] {
        let h = (img.height() as u64 * width as u64 / img.width().max(1) as u64).max(1) as u32;
        let small = image::imageops::resize(&img, width, h, image::imageops::FilterType::Triangle);
        let mut out = Vec::new();
        let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality);
        if small.write_with_encoder(enc).is_ok() && out.len() <= max {
            return Some(out);
        }
        width = (width * 3 / 4).max(64);
    }
    None
}

/// The `record` reply: the report text, where to download the files and
/// the worst events' stills.
fn record_result(rec: &record::Recording, host: Option<&str>) -> CallToolResult {
    let mut text = record::describe(rec);
    let video = format!("/recordings/{}/video.mp4", rec.id);
    let report = format!("/recordings/{}/report.json", rec.id);
    let abs = |path: &str| {
        let host = host.map(str::to_owned).or_else(|| {
            std::fs::read_to_string("/etc/hostname")
                .ok()
                .map(|h| h.trim().to_string())
                .filter(|h| !h.is_empty())
        });
        mcp_content::absolute_url(None, host.as_deref(), path).unwrap_or_else(|| path.to_string())
    };
    let (video_url, report_url) = (abs(&video), abs(&report));
    text.push_str(&format!(
        "download (HTTP GET with the same Authorization: Bearer <key> as /mcp, off the tailnet): MP4 {video_url} , report {report_url}\n"
    ));
    // Per top event its contact sheet (frames before, during and after,
    // labelled), else its glitch-N.jpg (before | glitch | after | difference).
    let mut stills = Vec::new();
    if let Some(g) = &rec.report {
        for (i, e) in g.events.iter().enumerate().take(REPLY_STILLS) {
            let sheet = rec.sheets.iter().find(|(j, _)| *j == i).map(|(_, p)| p);
            let (path, what) = match (sheet, rec.stills.get(i)) {
                (Some(p), _) => (
                    p,
                    "the frames before, during and after it, each labelled with frame number and time",
                ),
                (None, Some(p)) => (p, "before | glitch | after | difference"),
                (None, None) => continue,
            };
            let Some(jpeg) = std::fs::read(path)
                .ok()
                .and_then(|b| shrink_jpeg(&b, STILL_MAX_BYTES))
            else {
                continue;
            };
            let file = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            stills.push((
                format!(
                    "event {} ({file}, {}): {:?} at frame {}, {:.2} s, score {:.1} (baseline p95 {:.1}): {what}",
                    i + 1,
                    abs(&format!("/recordings/{}/{file}", rec.id)),
                    e.kind,
                    e.seq,
                    e.t_s,
                    e.score,
                    g.baseline.p95,
                ),
                jpeg,
            ));
        }
    }
    let (blocks, note) = mcp_content::stills_content(&stills, REPLY_STILLS * STILL_MAX_BYTES);
    if let Some(n) = note {
        text.push_str(&n);
        text.push('\n');
    }
    let size = Some(rec.mp4.bytes);
    let mut content = vec![ContentBlock::text(text)];
    content.extend(mcp_content::recording_link(&video_url, "video.mp4", size));
    content.extend(blocks);
    CallToolResult::success(content)
}

/// Where recordings are kept: `--record-dir`, else `<state-dir>/recordings`.
fn record_dir_of(cli: &Cli) -> PathBuf {
    cli.record_dir
        .clone()
        .unwrap_or_else(|| cli.state_dir.join("recordings"))
}

/// A stored file of a recording a URL may name: `video.mp4`, `report.json`,
/// the sidecar `video.json`, the score CSV `video.scores.csv`,
/// `glitch-<n>.jpg` or the contact sheet `sheet-<n>.jpg`. Nothing else (no
/// separators, dots or case tricks).
fn recording_file_type(name: &str) -> Option<&'static str> {
    match name {
        "video.mp4" => Some("video/mp4"),
        "report.json" | "video.json" => Some("application/json"),
        "video.scores.csv" => Some("text/csv"),
        _ => {
            let n = name
                .strip_prefix("glitch-")
                .or_else(|| name.strip_prefix("sheet-"))?
                .strip_suffix(".jpg")?;
            (!n.is_empty() && n.len() <= 3 && n.bytes().all(|b| b.is_ascii_digit()))
                .then_some("image/jpeg")
        }
    }
}

/// `GET /recordings/<id>/<file>`: a stored recording file, streamed.
async fn recording_file(
    State(app): State<App>,
    axum::extract::Path((id, file)): axum::extract::Path<(String, String)>,
    method: axum::http::Method,
    headers: axum::http::HeaderMap,
) -> Response {
    let (Some(ctype), true) = (recording_file_type(&file), record::is_recording_id(&id)) else {
        return (StatusCode::NOT_FOUND, "no such recording file\n").into_response();
    };
    let path = app.camera.record_dir().join(&id).join(&file);
    let name = (ctype == "video/mp4").then(|| format!("record-{id}.mp4"));
    file_serve::serve_file(&path, ctype, name.as_deref(), &method, &headers).await
}

/// `GET /record.mp4?seconds=N&fps=&crop=1&screen=&reuse=1`: records, then
/// streams the MP4 back.
async fn record_mp4(
    State(app): State<App>,
    Query(q): Query<HashMap<String, String>>,
    method: axum::http::Method,
    headers: axum::http::HeaderMap,
) -> Result<Response, HttpError> {
    if method != axum::http::Method::GET {
        // A HEAD must not start a recording.
        return Ok((StatusCode::METHOD_NOT_ALLOWED, "GET only\n").into_response());
    }
    let params = RecordParams::from_query(&q)?;
    let rec = app.camera.record(&params).await?;
    let path = rec.dir.join("video.mp4");
    let mut resp = file_serve::serve_file(
        &path,
        "video/mp4",
        Some(&format!("record-{}.mp4", rec.id)),
        &axum::http::Method::GET,
        &headers,
    )
    .await;
    add_record_headers(resp.headers_mut(), &rec);
    Ok(resp)
}

/// The `x-tailvision-*` facts of `rec` added to a `/record.mp4` response;
/// the file server's Content-Type and Content-Disposition are kept.
fn add_record_headers(h: &mut header::HeaderMap, rec: &record::Recording) {
    let glitches = match &rec.report {
        Some(g) => match g.events.first() {
            Some(e) => format!("{} events, worst score {:.1}", g.events.len(), e.score),
            None => "0 events".to_string(),
        },
        None => "not analysed".to_string(),
    };
    let info = record_headers::RecordInfo {
        width: rec.mp4.width,
        height: rec.mp4.height,
        frames: u64::from(rec.mp4.frames),
        dropped: rec.end.get("dropped").and_then(|v| v.as_u64()).unwrap_or(0),
        fps: f64::from(rec.mp4.avg_fps),
        duration_s: rec.mp4.duration_us as f64 / 1e6,
        glitch_events: rec.report.as_ref().map_or(0, |g| g.events.len() as u32),
        size: rec.mp4.bytes,
        report_url: format!("/recordings/{}/report.json", rec.id),
        id: rec.id.clone(),
    };
    for (k, v) in record_headers::record_headers(&info) {
        if let Some(k) = k
            && k != header::CONTENT_TYPE
            && k != header::CONTENT_DISPOSITION
        {
            h.insert(k, v);
        }
    }
    if let Ok(v) = header::HeaderValue::from_str(&record_headers::safe_id(&rec.id)) {
        h.insert("x-tailvision-recording", v);
    }
    if let Ok(v) = header::HeaderValue::from_str(&glitches) {
        h.insert("x-tailvision-glitches", v);
    }
}

/// Whether the USB serial port carries a login: by the flag or while the
/// file exists. Otherwise it carries the setup console (see `gadget_extra`).
fn usb_login(cli: &Cli) -> bool {
    cli.usb_console || std::path::Path::new(&cli.usb_console_file).exists()
}

/// The gadget's optional functions. Ethernet: by its flag or while its file
/// exists. The serial port: for the login (`usb_login`), and otherwise for
/// the setup console unless --no-usb-setup.
fn gadget_extra(cli: &Cli) -> gadget::Extra {
    gadget::Extra {
        ethernet: cli.usb_ethernet || std::path::Path::new(&cli.usb_ethernet_file).exists(),
        console: usb_login(cli) || !cli.no_usb_setup,
    }
}

/// The lens correction at startup: the CSI camera model's profile, only on
/// the CSI backend, with `--lens-lambda` applied; none when λ is 0.
fn startup_lens(
    csi: Option<&libcamera::CameraInfo>,
    backend: &capture::Backend,
    lens_lambda: Option<f32>,
) -> Option<lens::Profile> {
    csi.filter(|_| matches!(backend, capture::Backend::Csi { .. }))
        .and_then(|i| lens::for_model(&i.model))
        .map(|p| match lens_lambda {
            Some(l) => p.with_lambda(l),
            None => p,
        })
        .filter(|p| p.lambda != 0.0)
}

/// What the USB serial port runs once the gadget is up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UsbSerial {
    Login,
    SetupConsole,
    Off,
}

/// The gadget's optional functions to start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct UsbStart {
    ethernet: bool,
    serial: UsbSerial,
}

/// Which gadget functions to start: none without a gadget; otherwise USB
/// Ethernet by `extra`, and on the serial port the login when it is asked
/// for, else the setup console when `extra` carries one.
fn usb_start(gadget_up: bool, usb_login: bool, extra: gadget::Extra) -> UsbStart {
    UsbStart {
        ethernet: gadget_up && extra.ethernet,
        serial: if gadget_up && usb_login {
            UsbSerial::Login
        } else if gadget_up && extra.console {
            UsbSerial::SetupConsole
        } else {
            UsbSerial::Off
        },
    }
}

/// What serves the gadget's serial port `/dev/ttyGS0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UsbSerialRole {
    /// The root login (`usb_login`): --usb-console or the marker file.
    Login,
    /// The setup console (`setup_console`), unless --no-usb-setup.
    Setup,
    /// Nothing: no gadget (--no-gadget, no UDC, setup failed), or
    /// --no-usb-setup without the login.
    None,
}

/// Picks what serves `/dev/ttyGS0`; `has_gadget` is whether the gadget was
/// set up. The login wins over the setup console, so --usb-console still
/// gives a login with --no-usb-setup.
fn usb_serial_role(cli: &Cli, has_gadget: bool) -> UsbSerialRole {
    if !has_gadget || cli.no_gadget {
        UsbSerialRole::None
    } else if usb_login(cli) {
        UsbSerialRole::Login
    } else if !cli.no_usb_setup {
        UsbSerialRole::Setup
    } else {
        UsbSerialRole::None
    }
}

/// Programs whose hold on `/dev/ttyGS0` belongs to a login that is no longer
/// wanted there: BusyBox `getty` (LicheeRV Nano), util-linux `agetty` (Pi)
/// and `login` while it asks for the password.
const TTY_LOGIN_PROGRAMS: &[&str] = &["getty", "agetty", "login"];

/// The pids under `proc_root` (`/proc`, or a fake tree in the tests) whose
/// `comm` is one of [`TTY_LOGIN_PROGRAMS`] and that have `tty` open (an
/// `fd/N` link pointing at it). Unreadable entries are skipped.
fn login_pids_holding(proc_root: &std::path::Path, tty: &std::path::Path) -> Vec<i32> {
    let mut pids = Vec::new();
    let Ok(entries) = std::fs::read_dir(proc_root) else {
        return pids;
    };
    for e in entries.flatten() {
        let Some(pid) = e.file_name().to_str().and_then(|n| n.parse::<i32>().ok()) else {
            continue;
        };
        let dir = e.path();
        let Ok(comm) = std::fs::read_to_string(dir.join("comm")) else {
            continue;
        };
        if !TTY_LOGIN_PROGRAMS.contains(&comm.trim_end_matches('\n')) {
            continue;
        }
        let Ok(fds) = std::fs::read_dir(dir.join("fd")) else {
            continue;
        };
        if fds
            .flatten()
            .any(|fd| std::fs::read_link(fd.path()).is_ok_and(|t| t == tty))
        {
            pids.push(pid);
        }
    }
    pids.sort_unstable();
    pids
}

/// Before the setup console takes `/dev/ttyGS0`: stops a login still
/// waiting there, so it cannot read the port alongside the console (a
/// typed password reaching the console, which echoes text lines). The marker
/// (`--usb-console-file`) is only read at start, so a unit restarted after
/// the marker was moved aside can still have its getty on the port.
///
/// systemd (Pi): `serial-getty@ttyGS0.service` is stopped if active.
/// BusyBox init (LicheeRV Nano): the getty or login holding the port gets
/// SIGTERM; inittab respawns `ttyGS0_wait.sh`, which waits for the marker.
async fn stop_ttygs0_getty() {
    let systemctl = crate::libcamera::on_path("systemctl").then_some("systemctl");
    stop_getty(systemctl).await;
}

/// SIGTERM to `pid` through kill(2).
fn sigterm(pid: i32) -> std::io::Result<()> {
    // SAFETY: kill(2) with a pid read from /proc and SIGTERM; no memory
    // is shared.
    if unsafe { libc::kill(pid, libc::SIGTERM) } == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

/// `stop_ttygs0_getty` with the `systemctl` to use (None: no systemd), so
/// tests can run a fake one.
async fn stop_getty(systemctl: Option<&str>) {
    stop_getty_with(
        systemctl,
        std::path::Path::new("/proc"),
        std::path::Path::new(setup_console::TTY),
        &sigterm,
    )
    .await;
}

/// `stop_getty` with the proc root, the port and the signal call injected,
/// so the tests scan a fake tree and signal nothing real.
async fn stop_getty_with(
    systemctl: Option<&str>,
    proc_root: &std::path::Path,
    tty: &std::path::Path,
    kill: &(dyn Fn(i32) -> std::io::Result<()> + Sync),
) {
    const UNIT: &str = "serial-getty@ttyGS0.service";
    if let Some(systemctl) = systemctl {
        let active = tokio::process::Command::new(systemctl)
            .args(["is-active", "--quiet", UNIT])
            .status()
            .await
            .is_ok_and(|st| st.success());
        if active {
            match tokio::process::Command::new(systemctl)
                .args(["stop", UNIT])
                .status()
                .await
            {
                Ok(st) if st.success() => tracing::info!("stopped {UNIT} for the setup console"),
                Ok(st) => tracing::warn!(%st, "systemctl stop {UNIT} failed"),
                Err(e) => tracing::warn!(error = %e, "systemctl stop {UNIT}"),
            }
        }
    }
    let (proc_root, tty) = (proc_root.to_path_buf(), tty.to_path_buf());
    let scan = move || login_pids_holding(&proc_root, &tty);
    let pids = tokio::task::spawn_blocking(scan.clone())
        .await
        .unwrap_or_default();
    if pids.is_empty() {
        return;
    }
    for &pid in &pids {
        match kill(pid) {
            Ok(()) => tracing::info!(pid, "stopped a login holding the USB serial port"),
            Err(e) => {
                tracing::warn!(pid, error = %e, "could not stop a login on the USB serial port");
            }
        }
    }
    // Give them a moment to let go before the console opens the port.
    for _ in 0..10 {
        tokio::time::sleep(Duration::from_millis(200)).await;
        let left = tokio::task::spawn_blocking(scan.clone())
            .await
            .unwrap_or_default();
        if !left.iter().any(|p| pids.contains(p)) {
            return;
        }
    }
    tracing::warn!("a login still holds the USB serial port");
}

/// Log level from `RUST_LOG`, plus a warning when the value holds anything
/// the logger cannot honour.
///
/// Only plain levels (error/warn/info/debug/trace, case-insensitive, or `off`)
/// are understood: the env-filter feature of tracing-subscriber was dropped to
/// save binary size, so per-target directives (`module=level`) cannot be
/// applied per module. For a comma list or `target=level` directives the most
/// verbose level named anywhere in the value is used for everything. An unset
/// or empty value gives `info` without a warning; a value that names no level
/// at all gives `info` with a warning.
fn log_level(rust_log: Option<&str>) -> (tracing::level_filters::LevelFilter, Option<String>) {
    use std::str::FromStr;
    use tracing::level_filters::LevelFilter as L;
    let raw = rust_log.map(str::trim).unwrap_or("");
    if raw.is_empty() {
        return (L::INFO, None);
    }
    if let Ok(level) = L::from_str(raw) {
        return (level, None);
    }
    let level = raw
        .split(',')
        .filter_map(|d| {
            let lvl = d.rsplit('=').next().unwrap_or(d).trim();
            // An empty string would parse as a level; it names none.
            if lvl.is_empty() {
                None
            } else {
                L::from_str(lvl).ok()
            }
        })
        .max();
    let warning = match level {
        Some(l) => format!(
            "RUST_LOG={raw:?} has per-target directives, which this build cannot apply; \
             using the most verbose level, {l}, for everything"
        ),
        None => format!("RUST_LOG={raw:?} names no log level this build understands; using info"),
    };
    (level.unwrap_or(L::INFO), Some(warning))
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let (level, log_warning) = log_level(std::env::var("RUST_LOG").ok().as_deref());
    tracing_subscriber::fmt().with_max_level(level).init();
    if let Some(w) = log_warning {
        tracing::warn!("{w}");
    }

    let cli = Arc::new(Cli::parse());
    let store = config::Store::new(&cli.state_dir);
    let mut config = store
        .load()
        .with_context(|| format!("load settings from {}", cli.state_dir.display()))?;
    // The MCP endpoint and the camera are never open: mint a key on first start.
    if config.mcp_key.is_none() {
        config.mcp_key = Some(config::generate_key()?);
        store
            .save(&config)
            .context("store the generated access key")?;
        tracing::info!("generated a new access key; read it on the setup page");
    }
    let hotspot_password = hotspot_password(&cli)?;
    let wifi_country = wifi_country(&cli);
    let corners = Arc::new(pipeline::CornerCache::default());
    let config_shared = Arc::new(RwLock::new(config));
    let store_shared = Arc::new(store);
    libcamera::set_hang_limit(cli.csi_hang_limit_s);
    libcamera::set_still(&cli.csi_still);
    // Before the camera is probed: a recorder a crashed tailvision left
    // behind would still hold it.
    let dir = record_dir_of(&cli);
    for line in tokio::task::spawn_blocking(move || record::startup_cleanup(&dir))
        .await
        .context("startup cleanup")?
    {
        tracing::warn!("{line}");
    }
    let csi = libcamera::probe();
    let backend = match (cli.camera.as_str(), &csi) {
        ("uvc", _) => capture::Backend::V4l2,
        ("csi", _) | ("auto", Some(_)) => csi_backend(&cli, csi.as_ref()),
        _ => capture::Backend::V4l2,
    };
    if let Some(info) = &csi {
        tracing::info!(
            model = %info.model,
            autofocus = info.autofocus,
            program = libcamera::still(),
            "CSI camera"
        );
    }
    let lens = startup_lens(csi.as_ref(), &backend, cli.lens_lambda);
    if let Some(p) = &lens {
        tracing::info!(
            lens = p.name,
            lambda = p.lambda,
            "correcting lens distortion"
        );
    }
    tracing::info!(backend = ?backend, "camera");
    supervisor::ensure_unique_hostname(&cli.wifi_iface).await;
    let hostname = std::fs::read_to_string("/etc/hostname")
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| PRODUCT_NAME.into());
    let usb_login = usb_login(&cli);
    let extra = gadget_extra(&cli);
    let gadget = if cli.no_gadget {
        None
    } else {
        // setup sleeps and polls the filesystem for up to ~5 s: keep it off
        // the async runtime threads.
        let hostname = hostname.clone();
        let setup = tokio::task::spawn_blocking(move || {
            gadget::Gadget::setup(PRODUCT_NAME, &hostname, extra)
        })
        .await
        .unwrap_or_else(|e| Err(anyhow::anyhow!("gadget setup task failed: {e}")));
        match setup {
            Ok(Some(g)) => Some(Arc::new(g)),
            Ok(None) => {
                tracing::info!(
                    "no USB device controller: gadget mode off (touch/keyboard unavailable)"
                );
                None
            }
            Err(e) => {
                tracing::warn!(error = %format!("{e:#}"), "USB gadget setup failed");
                None
            }
        }
    };
    let app = App {
        hotspot_password: Arc::new(hotspot_password),
        wifi_country,
        camera: Camera {
            cli: cli.clone(),
            backend: backend.clone(),
            config: config_shared.clone(),
            store: store_shared.clone(),
            queue: CaptureQueue::default(),
            corners: corners.clone(),
            lens,
            lens_fixed: cli.lens_lambda.is_some(),
        },
        cli: cli.clone(),
        config: config_shared.clone(),
        store: store_shared.clone(),
        net: Arc::new(supervisor::NetState::default()),
        login: Arc::new(tailscale::Login::default()),
        corners,
        gadget: gadget.clone(),
        backend,
    };
    // The setup console's lock (src/setup_lock.rs): opens setup-lock.json
    // and, at the first start of this version, decides whether the unit was
    // set up before (Tailscale Running). Bounded: a hung CLI leaves the
    // decision to the supervisor's ticks.
    match tokio::time::timeout(Duration::from_secs(5), tailscale::status()).await {
        Ok(ts) => setup_lock::of(&app).observe(&ts),
        Err(_) => tracing::warn!("tailscale status timed out; the setup lock decides later"),
    }
    if let Ok(h) = netmgr::hostname().await {
        netmgr::write_local_dns(&h);
    }
    let start = usb_start(gadget.is_some(), usb_login, extra);
    if start.ethernet {
        tracing::info!("debugging USB Ethernet link enabled");
        tokio::spawn(netmgr::ensure_usb_ethernet());
    }
    let role = usb_serial_role(&cli, gadget.is_some());
    debug_assert_eq!(
        start.serial,
        match role {
            UsbSerialRole::Login => UsbSerial::Login,
            UsbSerialRole::Setup => UsbSerial::SetupConsole,
            UsbSerialRole::None => UsbSerial::Off,
        }
    );
    match role {
        UsbSerialRole::Login => {
            tokio::spawn(gadget::start_console_login());
        }
        UsbSerialRole::Setup => {
            let a = app.clone();
            tokio::spawn(async move {
                stop_ttygs0_getty().await;
                setup_console::run(a).await
            });
            tokio::spawn(setup_lock::watch_unplug(app.clone()));
        }
        UsbSerialRole::None => {}
    }

    // The server is reached through Tailscale, mDNS or the hotspot by whatever
    // name the client likes, so Host-header allow-listing would only get in the way.
    let mcp_config = StreamableHttpServerConfig::default().disable_allowed_hosts();
    let mcp = StreamableHttpService::new(
        {
            let camera = app.camera.clone();
            let gadget = app.gadget.clone();
            move || Ok(TailvisionServer::new(camera.clone(), gadget.clone()))
        },
        Arc::new(LocalSessionManager::default()),
        mcp_config,
    );

    let router = axum::Router::new()
        .route("/", get(web::index))
        .route("/shot.jpg", get(shot_jpg))
        .route("/screen.jpg", get(screen_jpg))
        .route("/debug.jpg", get(debug_jpg))
        .route("/record.mp4", get(record_mp4))
        .route("/recordings/{id}/{file}", get(recording_file))
        .route("/api/state", get(web::api_state))
        .route("/api/wifi/join", post(web::wifi))
        .route("/api/wifi/forget", post(web::forget))
        .route("/api/wifi/rescan", post(web::rescan))
        .route("/api/go-online", post(web::go_online))
        .route("/api/cancel", post(web::cancel))
        .route("/api/hostname", post(web::hostname))
        .route("/api/tailscale/key", post(web::tailscale_key))
        .route("/api/tailscale/login", post(web::tailscale_login))
        .route("/api/tailscale/logout", post(web::tailscale_logout))
        .route("/api/key/generate", post(web::key_generate))
        .route("/api/setup-code/generate", post(web::setup_code_generate))
        .nest_service("/mcp", mcp)
        .fallback(web::fallback)
        .layer(axum::middleware::from_fn_with_state(
            app.clone(),
            web::require_key,
        ))
        .layer(axum::middleware::from_fn(web::harden))
        .with_state(app.clone());

    tokio::spawn(supervisor::run(app.clone()));

    let listener = tokio::net::TcpListener::bind(&cli.bind)
        .await
        .with_context(|| format!("bind {}", cli.bind))?;
    tracing::info!(bind = %cli.bind, device = %cli.device, state = %cli.state_dir.display(), "listening");
    // axum::serve with header and body read timeouts (src/http_serve.rs), so
    // silent peers cannot hold connections; responses are never timed.
    let serve = http_serve::serve(listener, router, Duration::from_secs(cli.http_read_timeout));
    // SIGTERM (systemd, the LicheeRV Nano's init script) or Ctrl-C: return,
    // so the runtime drops its tasks and what they hold puts things back
    // (the status LED its trigger). Open connections are not waited for: an
    // MCP stream would hold the stop for as long as its client stays.
    tokio::select! {
        () = serve => {}
        _ = shutdown_signal() => tracing::info!("shutting down"),
    }
    Ok(())
}

async fn shutdown_signal() {
    let mut term = match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
        Ok(s) => s,
        Err(e) => {
            tracing::warn!(error = %e, "no SIGTERM handler");
            let _ = tokio::signal::ctrl_c().await;
            return;
        }
    };
    tokio::select! {
        _ = term.recv() => {}
        _ = tokio::signal::ctrl_c() => {}
    }
}

/// Tests for the survivors of the cargo-mutants shard 4/4 (`--shard 3/4`)
/// re-measure of this file: shrink_jpeg, record_result, record_dir_of and
/// recording_file.
#[cfg(test)]
mod shard4_gap_tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "tailvision-main-shard4-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Deterministic noise (hard to compress, so the JPEG size follows the
    /// pixel count and the quality).
    fn noise(w: u32, h: u32, seed: u32) -> image::RgbImage {
        let mut s = seed.wrapping_mul(2_654_435_761).wrapping_add(1);
        image::RgbImage::from_fn(w, h, |_, _| {
            let mut px = [0u8; 3];
            for c in &mut px {
                s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                *c = (s >> 24) as u8;
            }
            image::Rgb(px)
        })
    }

    fn jpeg(img: &image::RgbImage, quality: u8) -> Vec<u8> {
        let mut out = Vec::new();
        img.write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(
            &mut out, quality,
        ))
        .unwrap();
        out
    }

    /// shrink_jpeg's own step: `img` scaled to `width` and encoded.
    fn scaled(img: &image::RgbImage, width: u32, quality: u8) -> Vec<u8> {
        let h = img.height() * width / img.width();
        let small = image::imageops::resize(img, width, h, image::imageops::FilterType::Triangle);
        jpeg(&small, quality)
    }

    /// The second try is 3/4 of the first width (640 -> 480), not 64 or
    /// the same width again.
    #[test]
    fn shrink_jpeg_steps_the_width_down_by_a_quarter() {
        let img = noise(640, 480, 1);
        let original = jpeg(&img, 95);
        let max = scaled(&img, 480, 55).len();
        assert!(original.len() > max);
        assert!(scaled(&img, 640, 70).len() > max, "first try must not fit");
        let out = shrink_jpeg(&original, max).expect("the 480-wide try fits");
        assert!(out.len() <= max);
        let got = image::load_from_memory(&out).unwrap();
        assert_eq!((got.width(), got.height()), (480, 360));
    }

    fn event(seq: u32) -> glitch::Event {
        let g = image::GrayImage::new(1, 1);
        glitch::Event {
            seq,
            pts_us: 0,
            t_s: seq as f32 / 30.0,
            kind: glitch::Kind::Transient,
            score: 50.0,
            d_prev: 0.0,
            d_next: 0.0,
            d_skip: 0.0,
            brightness_delta: 0.0,
            rows_affected: 0.0,
            stills: [g.clone(), g.clone(), g],
            classification: Default::default(),
        }
    }

    /// A recording of `events` events with one still per event (each
    /// `still` bytes as written) and the given sheets.
    fn recording(
        d: &std::path::Path,
        events: usize,
        still: &[u8],
        sheets: &[usize],
    ) -> record::Recording {
        let id = "20260101-120000-123".to_string();
        let stills = (0..events)
            .map(|i| {
                let p = d.join(format!("glitch-{}.jpg", i + 1));
                std::fs::write(&p, still).unwrap();
                p
            })
            .collect();
        let sheets = sheets
            .iter()
            .map(|&i| {
                let p = d.join(format!("sheet-{}.jpg", i + 1));
                std::fs::write(&p, still).unwrap();
                (i, p)
            })
            .collect();
        record::Recording {
            id,
            dir: d.to_path_buf(),
            mp4: mp4::Mp4Info {
                width: 64,
                height: 48,
                frames: 30,
                duration_us: 1_000_000,
                bytes: 12_345,
                avg_fps: 30.0,
            },
            info: serde_json::Value::Null,
            end: serde_json::Value::Null,
            report: Some(glitch::Report {
                frames: 30,
                dropped: 0,
                measured_fps: 30.0,
                baseline: glitch::Baseline::default(),
                events: (0..events as u32).map(|i| event(10 + i)).collect(),
                banding: None,
            }),
            stills,
            events: Vec::new(),
            sheets,
            sheet_notes: Vec::new(),
            analysis: None,
            screen_source: None,
            mode_note: None,
            warnings: Vec::new(),
            exposure_plan: None,
            scores_csv: None,
            sidecar: None,
        }
    }

    fn content(r: &CallToolResult) -> Vec<serde_json::Value> {
        serde_json::to_value(r).unwrap()["content"]
            .as_array()
            .unwrap()
            .clone()
    }

    fn texts(r: &CallToolResult) -> Vec<String> {
        content(r)
            .iter()
            .filter_map(|c| c["text"].as_str().map(str::to_string))
            .collect()
    }

    /// The reply starts with the report text and the download URLs built
    /// from the given host.
    #[test]
    fn record_result_names_the_downloads_on_the_given_host() {
        let d = dir("result-host");
        let small = jpeg(&noise(8, 8, 2), 80);
        let r = record_result(&recording(&d, 0, &small, &[]), Some("tv.example:8080"));
        let t = texts(&r);
        assert!(
            t[0].contains("MP4 http://tv.example:8080/recordings/20260101-120000-123/video.mp4"),
            "{t:?}"
        );
        assert!(
            t[0].contains(
                "report http://tv.example:8080/recordings/20260101-120000-123/report.json"
            ),
            "{t:?}"
        );
        let c = content(&r);
        assert!(c.iter().any(|b| b["type"] == "resource_link"), "{c:?}");
    }

    /// Without a Host the URLs use the machine's (non-empty) hostname.
    #[test]
    fn record_result_without_a_host_uses_the_hostname() {
        let d = dir("result-hostname");
        let small = jpeg(&noise(8, 8, 3), 80);
        let r = record_result(&recording(&d, 0, &small, &[]), None);
        let t = texts(&r);
        let path = "/recordings/20260101-120000-123/video.mp4";
        let hostname = std::fs::read_to_string("/etc/hostname")
            .map(|h| h.trim().to_string())
            .unwrap_or_default();
        if !hostname.is_empty() && mcp_content::host_is_safe(&hostname) {
            assert!(
                t[0].contains(&format!("MP4 http://{hostname}{path}")),
                "{t:?}"
            );
        } else {
            assert!(t[0].contains(&format!("MP4 {path}")), "{t:?}");
        }
    }

    /// Each event gets its own contact sheet (by index), else its still.
    #[test]
    fn record_result_matches_sheets_to_their_event() {
        let d = dir("result-sheets");
        let small = jpeg(&noise(8, 8, 4), 80);
        let r = record_result(&recording(&d, 2, &small, &[0]), Some("tv"));
        let t = texts(&r);
        let e1 = t
            .iter()
            .find(|s| s.starts_with("event 1 "))
            .expect("event 1");
        let e2 = t
            .iter()
            .find(|s| s.starts_with("event 2 "))
            .expect("event 2");
        assert!(e1.contains("sheet-1.jpg"), "{e1}");
        assert!(e1.contains("frames before, during and after"), "{e1}");
        assert!(e2.contains("glitch-2.jpg"), "{e2}");
        assert!(e2.ends_with("before | glitch | after | difference"), "{e2}");
    }

    /// Three stills of up to STILL_MAX_BYTES each all fit the reply.
    #[test]
    fn record_result_has_room_for_three_full_size_stills() {
        let d = dir("result-budget");
        // Each still is above half the 40 KB per-still cap, so a total
        // budget much below 3 x 40 KB leaves some out.
        let big = (8..64)
            .map(|k| jpeg(&noise(k * 8, k * 8, 5), 90))
            .find(|j| j.len() > STILL_MAX_BYTES / 2 + 16 && j.len() <= STILL_MAX_BYTES)
            .expect("a still between 20 and 40 KB");
        let r = record_result(&recording(&d, 3, &big, &[]), Some("tv"));
        let c = content(&r);
        let images = c.iter().filter(|b| b["type"] == "image").count();
        assert_eq!(images, 3, "{:?}", texts(&r));
        assert!(!texts(&r)[0].contains("left out"), "{:?}", texts(&r));
    }

    #[test]
    fn record_dir_is_the_flag_else_under_the_state_dir() {
        let cli = Cli::parse_from(["tailvision", "--state-dir", "/var/lib/tv"]);
        assert_eq!(record_dir_of(&cli), PathBuf::from("/var/lib/tv/recordings"));
        let cli = Cli::parse_from([
            "tailvision",
            "--state-dir",
            "/var/lib/tv",
            "--record-dir",
            "/data/rec",
        ]);
        assert_eq!(record_dir_of(&cli), PathBuf::from("/data/rec"));
    }

    fn app(d: &std::path::Path) -> App {
        let cli = Arc::new(Cli::parse_from([
            "tailvision",
            "--device",
            "/nonexistent/video-for-test",
            "--state-dir",
            d.to_str().unwrap(),
        ]));
        let camera = Camera {
            cli: cli.clone(),
            backend: capture::Backend::V4l2,
            config: Arc::new(RwLock::new(config::Config::default())),
            store: Arc::new(config::Store::new(d)),
            queue: Default::default(),
            corners: Arc::new(pipeline::CornerCache::default()),
            lens: None,
            lens_fixed: false,
        };
        App {
            cli,
            hotspot_password: Arc::new("password".into()),
            wifi_country: None,
            config: camera.config.clone(),
            store: camera.store.clone(),
            net: Arc::new(supervisor::NetState::default()),
            login: Arc::new(tailscale::Login::default()),
            corners: camera.corners.clone(),
            gadget: None,
            backend: camera.backend.clone(),
            camera,
        }
    }

    async fn get_file(
        app: &App,
        id: &str,
        file: &str,
    ) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
        let r = recording_file(
            State(app.clone()),
            axum::extract::Path((id.to_string(), file.to_string())),
            axum::http::Method::GET,
            axum::http::HeaderMap::new(),
        )
        .await;
        let (parts, body) = r.into_parts();
        let body = axum::body::to_bytes(body, 1 << 20).await.unwrap().to_vec();
        (parts.status, parts.headers, body)
    }

    /// A stored file is served from the recordings directory; only the
    /// MP4 is a named download.
    #[tokio::test]
    async fn recording_file_serves_the_file_and_names_only_the_mp4() {
        let d = dir("recording-file");
        let id = "20260101-120000-123";
        let rec = d.join("recordings").join(id);
        std::fs::create_dir_all(&rec).unwrap();
        std::fs::write(rec.join("video.mp4"), b"mp4 bytes").unwrap();
        std::fs::write(rec.join("report.json"), b"{}").unwrap();
        let app = app(&d);

        let (status, h, body) = get_file(&app, id, "video.mp4").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, b"mp4 bytes");
        assert_eq!(h[header::CONTENT_TYPE], "video/mp4");
        let cd = h[header::CONTENT_DISPOSITION].to_str().unwrap();
        assert!(cd.contains(&format!("record-{id}.mp4")), "{cd}");

        let (status, h, body) = get_file(&app, id, "report.json").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, b"{}");
        assert_eq!(h[header::CONTENT_TYPE], "application/json");
        assert!(h.get(header::CONTENT_DISPOSITION).is_none(), "{h:?}");
    }
}

#[cfg(test)]
mod record_wiring_tests {
    use super::*;

    #[test]
    fn record_params_parse_from_json() {
        let p: RecordParams = serde_json::from_str(
            r#"{"seconds":15,"fps":60,"crop":true,"full_exposure":false,"analyse":true,
                "screen":2,"reuse_detection":true,"min_area_ratio":0.2,
                "manual_corners":[[0,0],[1,0],[1,1],[0,1]]}"#,
        )
        .unwrap();
        assert_eq!(p.seconds, Some(15));
        assert_eq!(p.fps, Some(60.0));
        assert_eq!(p.crop, Some(true));
        assert_eq!(p.full_exposure, Some(false));
        assert_eq!(p.screen, Some(2));
        assert_eq!(p.manual_corners.as_ref().map(Vec::len), Some(4));
        let d: RecordParams = serde_json::from_str("{}").unwrap();
        assert!(d.seconds.is_none() && d.crop.is_none());
    }

    #[test]
    fn record_params_parse_from_query() {
        let q: HashMap<String, String> = serde_urlencoded::from_str(
            "seconds=20&fps=30&crop=1&reuse=1&analyse=0&region=1,2,300,400&screen=",
        )
        .unwrap();
        let p = RecordParams::from_query(&q).unwrap();
        assert_eq!(p.seconds, Some(20));
        assert_eq!(p.fps, Some(30.0));
        assert_eq!(p.crop, Some(true));
        assert_eq!(p.reuse_detection, Some(true));
        assert_eq!(p.analyse, Some(false));
        assert_eq!(p.region, Some([1.0, 2.0, 300.0, 400.0]));
        assert_eq!(p.screen, None);
        for bad in ["seconds=x", "crop=maybe", "region=1,2,3", "fps=fast"] {
            let q: HashMap<String, String> = serde_urlencoded::from_str(bad).unwrap();
            assert!(RecordParams::from_query(&q).is_err(), "{bad}");
        }
    }

    #[test]
    fn recording_paths_are_strict() {
        assert_eq!(recording_file_type("video.mp4"), Some("video/mp4"));
        assert_eq!(recording_file_type("report.json"), Some("application/json"));
        assert_eq!(recording_file_type("glitch-3.jpg"), Some("image/jpeg"));
        assert_eq!(recording_file_type("sheet-1.jpg"), Some("image/jpeg"));
        assert_eq!(recording_file_type("video.json"), Some("application/json"));
        assert_eq!(recording_file_type("video.scores.csv"), Some("text/csv"));
        for bad in [
            "",
            "..",
            "../video.mp4",
            "a/video.mp4",
            "video.mp4/",
            "VIDEO.MP4",
            "glitch-.jpg",
            "glitch-x.jpg",
            "sheet-x.jpg",
            "sheets-1.jpg",
            "glitch-1.jpg/../../x",
            "glitch-1234.jpg",
            "video.mp4.part",
            "video.json.tmp123",
            "video.scores.csv.part",
            "%2e%2e",
        ] {
            assert_eq!(recording_file_type(bad), None, "{bad:?}");
        }
        assert!(record::is_recording_id("20260101-120000-123"));
        assert!(record::is_recording_id("20260101-120000-123-2"));
        for bad in [
            "",
            "..",
            "../x",
            "20260101-120000-123/..",
            "latest",
            "20260101-120000-123-",
        ] {
            assert!(!record::is_recording_id(bad), "{bad:?}");
        }
    }

    #[test]
    fn log_level_from_rust_log() {
        use tracing::level_filters::LevelFilter as L;
        // Plain levels, any case, no warning.
        assert_eq!(log_level(Some("debug")), (L::DEBUG, None));
        assert_eq!(log_level(Some(" WARN ")), (L::WARN, None));
        assert_eq!(log_level(Some("Trace")), (L::TRACE, None));
        // Unset or empty: info, silently.
        assert_eq!(log_level(None), (L::INFO, None));
        assert_eq!(log_level(Some("")), (L::INFO, None));
        // module=level: the level is used for everything, with a warning.
        let (l, w) = log_level(Some("tailvision=debug"));
        assert_eq!(l, L::DEBUG);
        assert!(w.unwrap().contains("tailvision=debug"));
        // Comma list: the most verbose level wins.
        let (l, w) = log_level(Some("warn,foo=trace,bar=info"));
        assert_eq!(l, L::TRACE);
        assert!(w.unwrap().contains("warn,foo=trace,bar=info"));
        let (l, w) = log_level(Some("info,foo=warn"));
        assert_eq!(l, L::INFO);
        assert!(w.is_some());
        // Garbage: info, with a warning naming the value.
        let (l, w) = log_level(Some("garbage"));
        assert_eq!(l, L::INFO);
        assert!(w.unwrap().contains("garbage"));
        let (l, w) = log_level(Some("foo=bar,,="));
        assert_eq!(l, L::INFO);
        assert!(w.is_some());
    }
}

#[cfg(test)]
mod gesture_bound_tests {
    use super::*;

    fn d(ms: Option<u64>) -> u128 {
        gesture_duration(ms).as_millis()
    }

    #[test]
    fn swipe_duration_default_and_clamp() {
        assert_eq!(d(None), 300);
        assert_eq!(d(Some(0)), 50);
        assert_eq!(d(Some(49)), 50);
        assert_eq!(d(Some(50)), 50);
        assert_eq!(d(Some(10_000)), 10_000);
        assert_eq!(d(Some(10_001)), 10_000);
        assert_eq!(d(Some(u64::MAX)), 10_000);
    }

    #[test]
    fn tap_hold_default_and_cap() {
        assert_eq!(tap_hold(None).as_millis(), 60);
        assert_eq!(tap_hold(Some(0)).as_millis(), 0);
        assert_eq!(tap_hold(Some(10_000)).as_millis(), 10_000);
        assert_eq!(tap_hold(Some(10_001)).as_millis(), 10_000);
        assert_eq!(tap_hold(Some(u64::MAX)).as_millis(), 10_000);
    }

    #[test]
    fn swipe_steps_bounded_for_every_clamped_duration() {
        for ms in [
            None,
            Some(0),
            Some(49),
            Some(50),
            Some(10_000),
            Some(u64::MAX),
        ] {
            let steps = gadget::swipe_steps(gesture_duration(ms));
            assert!((4..=120).contains(&steps), "{ms:?} -> {steps}");
            // duration / steps must not divide by zero.
            let _ = gesture_duration(ms) / steps;
        }
        assert_eq!(gadget::swipe_steps(Duration::from_millis(50)), 4);
        assert_eq!(gadget::swipe_steps(Duration::from_millis(10_000)), 120);
        // Even an unclamped extreme cannot overflow or reach zero.
        assert_eq!(gadget::swipe_steps(Duration::MAX), 120);
        assert_eq!(gadget::swipe_steps(Duration::ZERO), 4);
    }
}

#[cfg(test)]
mod unit_gap_tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("tailvision-main-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// A minimal `Camera` (missing V4L2 device) over `dir`, like web.rs's test_app.
    fn camera(dir: &std::path::Path, backend: capture::Backend) -> Camera {
        let cli = Arc::new(Cli::parse_from([
            "tailvision",
            "--device",
            "/nonexistent/video-for-test",
            "--state-dir",
            dir.to_str().unwrap(),
            "--frame-timeout",
            "1",
        ]));
        Camera {
            cli,
            backend,
            config: Arc::new(RwLock::new(config::Config::default())),
            store: Arc::new(config::Store::new(dir)),
            queue: Default::default(),
            corners: Arc::new(pipeline::CornerCache::default()),
            lens: None,
            lens_fixed: false,
        }
    }

    fn app(dir: &std::path::Path) -> App {
        let c = camera(dir, capture::Backend::V4l2);
        App {
            cli: c.cli.clone(),
            hotspot_password: Arc::new("password".into()),
            wifi_country: None,
            config: c.config.clone(),
            store: c.store.clone(),
            net: Arc::new(supervisor::NetState::default()),
            login: Arc::new(tailscale::Login::default()),
            corners: c.corners.clone(),
            gadget: None,
            backend: c.backend.clone(),
            camera: c,
        }
    }

    // S4
    #[tokio::test]
    async fn calibrate_on_uvc_needs_the_csi_camera() {
        let d = dir("s4");
        let err = camera(&d, capture::Backend::V4l2)
            .calibrate()
            .await
            .unwrap_err();
        assert!(
            format!("{err:#}").contains("calibration needs the CSI camera"),
            "{err:#}"
        );
    }

    // S6
    #[tokio::test]
    async fn unlock_clears_the_lock_in_memory_and_on_disk() {
        let d = dir("s6");
        let cam = camera(&d, capture::Backend::V4l2);
        let cfg = config::Config {
            camera_lock: Some(libcamera::CameraLock {
                shutter_us: Some(1000),
                ..Default::default()
            }),
            ..Default::default()
        };
        cam.store.save(&cfg).unwrap();
        *cam.config.write().await = cfg;
        cam.unlock().await.unwrap();
        assert!(cam.config.read().await.camera_lock.is_none());
        assert!(cam.store.load().unwrap().camera_lock.is_none());
    }

    // S7
    #[test]
    fn csi_backend_takes_settle_args_and_autofocus() {
        let cli = Cli::parse_from([
            "tailvision",
            "--csi-settle-ms",
            "250",
            "--csi-args=--hflip  --vflip",
        ]);
        let info = libcamera::CameraInfo {
            model: "x".into(),
            autofocus: true,
        };
        for (info, af) in [(Some(&info), true), (None, false)] {
            let capture::Backend::Csi {
                settle,
                autofocus,
                lock,
                extra_args,
            } = csi_backend(&cli, info)
            else {
                panic!("not a CSI backend");
            };
            assert_eq!(settle, Duration::from_millis(250));
            assert_eq!(autofocus, af);
            assert!(lock.is_none());
            assert_eq!(extra_args, ["--hflip", "--vflip"]);
        }
    }

    // S8: the sketch's tool_error is now ToolFail::from(anyhow) + tool_outcome:
    // a failure while a tool runs is an isError result with the context chain.
    #[test]
    fn run_failure_is_an_error_result_with_the_context_chain() {
        let fail: ToolFail = anyhow::anyhow!("inner").context("outer").into();
        let r = tool_outcome(Err(fail)).unwrap();
        assert_eq!(r.is_error, Some(true));
        let v = serde_json::to_value(&r).unwrap();
        assert_eq!(v["content"][0]["type"], "text");
        assert_eq!(v["content"][0]["text"], "outer: inner");
    }

    #[test]
    fn bad_args_stay_a_protocol_error() {
        let e = tool_outcome(Err(bad_args(anyhow::anyhow!("nope")))).unwrap_err();
        assert_eq!(e.code, rmcp::model::ErrorCode::INVALID_PARAMS);
        assert_eq!(e.message, "nope");
    }

    // S9
    #[test]
    fn image_result_is_a_jpeg_block_then_the_note() {
        let r = image_result(&[0xff, 0xd8, 0xff, 0xd9], "note".into());
        assert_ne!(r.is_error, Some(true));
        let v = serde_json::to_value(&r).unwrap();
        let c = v["content"].as_array().unwrap();
        assert_eq!(c.len(), 2);
        assert_eq!(c[0]["type"], "image");
        assert_eq!(c[0]["mimeType"], "image/jpeg");
        assert_eq!(c[0]["data"], "/9j/2Q==");
        assert_eq!(c[1]["type"], "text");
        assert_eq!(c[1]["text"], "note");
    }

    // S15
    fn q(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[tokio::test]
    async fn params_from_query_reads_every_field() {
        let d = dir("s15");
        let app = app(&d);
        let req = params_from_query(
            &app,
            &q(&[
                ("w", "640"),
                ("h", "480"),
                ("skip", "3"),
                ("q", "250"),
                ("ow", "800"),
                ("oh", "600"),
                ("reuse", "1"),
            ]),
        )
        .await
        .unwrap();
        assert_eq!(req.shot.width, Some(640));
        assert_eq!(req.shot.height, Some(480));
        assert_eq!(req.shot.skip_frames, 3);
        assert_eq!(req.shot.quality, 100);
        assert_eq!(req.jpeg_quality, 100);
        assert_eq!(req.options.output_width, Some(800));
        assert_eq!(req.options.output_height, Some(600));
        assert!(req.reuse_detection);
        for extra in [&[("reuse", "0")][..], &[][..]] {
            let r = params_from_query(&app, &q(extra)).await.unwrap();
            assert!(!r.reuse_detection);
        }
    }

    #[tokio::test]
    async fn params_from_query_names_the_bad_parameter() {
        let d = dir("s15b");
        let app = app(&d);
        for k in ["w", "h", "skip", "q", "ow", "oh"] {
            let err = params_from_query(&app, &q(&[(k, "x")])).await.unwrap_err();
            assert!(
                format!("{err:#}").contains(&format!("query parameter {k}")),
                "{k}: {err:#}"
            );
        }
    }

    // S16
    fn cli_with(args: &[&str]) -> Cli {
        let mut v = vec!["tailvision"];
        v.extend_from_slice(args);
        Cli::parse_from(v)
    }

    #[test]
    fn hotspot_password_needs_eight_characters_or_none() {
        let no_file = ["--hotspot-password-file", "/nonexistent/hp"];
        let with = |p: &str| {
            let mut a = vec!["--hotspot-password", p];
            a.extend_from_slice(&no_file);
            hotspot_password(&cli_with(&a))
        };
        let err = with("abcdefg").unwrap_err();
        assert!(err.to_string().contains("at least 8 characters"), "{err}");
        assert_eq!(with("abcdefgh").unwrap(), "abcdefgh");
        assert_eq!(with("").unwrap(), "");
        assert_eq!(
            hotspot_password(&cli_with(&no_file)).unwrap(),
            DEFAULT_HOTSPOT_PASSWORD
        );
    }

    #[test]
    fn hotspot_password_file_is_trimmed_and_checked() {
        let d = dir("s16");
        let f = d.join("hp");
        let path = f.to_str().unwrap();
        std::fs::write(&f, "  secret123\n").unwrap();
        let cli = cli_with(&["--hotspot-password-file", path]);
        assert_eq!(hotspot_password(&cli).unwrap(), "secret123");
        std::fs::write(&f, "short\n").unwrap();
        assert!(hotspot_password(&cli).is_err());
    }

    // S17
    #[test]
    fn wifi_country_is_two_letters_upper_cased_and_the_flag_wins() {
        let d = dir("s17");
        let f = d.join("wc");
        let path = f.to_str().unwrap();
        let file = ["--wifi-country-file", path];
        assert_eq!(wifi_country(&cli_with(&file)), None, "missing file");
        std::fs::write(&f, "jp\n").unwrap();
        assert_eq!(wifi_country(&cli_with(&file)).as_deref(), Some("JP"));
        std::fs::write(&f, "JPN").unwrap();
        assert_eq!(wifi_country(&cli_with(&file)), None);
        std::fs::write(&f, "jp\n").unwrap();
        let flag = cli_with(&["--wifi-country", "de", "--wifi-country-file", path]);
        assert_eq!(wifi_country(&flag).as_deref(), Some("de"));
    }
}

/// Tests for the survivors of the cargo-mutants shard 1/4 re-measure of this file.
#[cfg(test)]
mod shard1_gap_tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "tailvision-main-shard1-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn camera(dir: &std::path::Path, backend: capture::Backend) -> Camera {
        let cli = Arc::new(Cli::parse_from([
            "tailvision",
            "--device",
            "/nonexistent/video-for-test",
            "--state-dir",
            dir.to_str().unwrap(),
            "--frame-timeout",
            "1",
        ]));
        Camera {
            cli,
            backend,
            config: Arc::new(RwLock::new(config::Config::default())),
            store: Arc::new(config::Store::new(dir)),
            queue: Default::default(),
            corners: Arc::new(pipeline::CornerCache::default()),
            lens: None,
            lens_fixed: false,
        }
    }

    #[test]
    fn record_shot_params_carry_the_screen_selection() {
        let corners = vec![[1.0, 2.0], [30.0, 2.0], [30.0, 40.0], [1.0, 40.0]];
        let p = RecordParams {
            seconds: Some(5),
            fps: Some(30.0),
            reuse_detection: Some(true),
            screen: Some(2),
            region: Some([1.0, 2.0, 300.0, 400.0]),
            manual_corners: Some(corners.clone()),
            min_area_ratio: Some(0.2),
            ..Default::default()
        };
        let s = p.shot_params();
        assert_eq!(s.reuse_detection, Some(true));
        assert_eq!(s.screen, Some(2));
        assert_eq!(s.region, Some([1.0, 2.0, 300.0, 400.0]));
        assert_eq!(s.manual_corners, Some(corners));
        assert_eq!(s.min_area_ratio, Some(0.2));
        // The rest is take_screenshot's own and stays unset.
        assert!(s.raw.is_none() && s.width.is_none() && s.quality.is_none());
    }

    #[test]
    fn record_query_keeps_the_mode_and_drops_an_empty_one() {
        let q = |s: &str| -> HashMap<String, String> { serde_urlencoded::from_str(s).unwrap() };
        let p = RecordParams::from_query(&q("mode=fast")).unwrap();
        assert_eq!(p.mode.as_deref(), Some("fast"));
        let p = RecordParams::from_query(&q("mode=")).unwrap();
        assert_eq!(p.mode, None);
    }

    #[tokio::test]
    async fn formats_of_a_missing_uvc_device_is_an_error() {
        let d = dir("formats");
        let r = camera(&d, capture::Backend::V4l2).formats().await;
        assert!(r.is_err(), "{r:?}");
    }

    /// Set in the child processes of the calibration tests: the directory
    /// with the fake still program and its frame.
    const CHILD: &str = "TAILVISION_MAIN_SHARD1_CHILD";

    /// The fake still program: `--list-cameras` names an imx708_wide; a
    /// capture writes converged-settings metadata and prints `frame.jpg`.
    fn fake_still(dir: &std::path::Path) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let script = dir.join("fake-still");
        let frame = dir.join("frame.jpg");
        std::fs::write(
            &script,
            format!(
                r#"#!/bin/sh
meta=""
while [ $# -gt 0 ]; do
  case "$1" in
    --list-cameras)
      echo "Available cameras"
      echo "0 : imx708_wide [4608x2592 10-bit RGGB] (/base/fake)"
      exit 0;;
    --metadata) meta="$2"; shift;;
  esac
  shift
done
if [ -n "$meta" ]; then
  printf '%s' '{{"ExposureTime": 12000, "AnalogueGain": 2.0, "ColourGains": [1.5, 1.8], "LensPosition": 1.0}}' > "$meta"
fi
cat '{}'
"#,
                frame.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        script
    }

    /// A bench scene (textured desk, dark bezel, lit LCD with a title bar and
    /// three tiles) as the wide lens at λ -0.0365 shows it, at half the size
    /// of lens.rs's synthetic scene so the debug-build measurement is quick.
    fn wide_scene() -> image::RgbImage {
        use imageproc::geometric_transformations::{Border, Interpolation, warp_with};
        let (w, h) = (480u32, 360u32);
        let mut ideal = image::RgbImage::from_fn(w, h, |x, y| {
            let n = ((x * 7 + y * 13) % 23) as u8;
            image::Rgb([150 + n, 150 + n / 2, 150 + n])
        });
        let mut fill = |[x0, y0, x1, y1]: [u32; 4], rgb: [u8; 3]| {
            for y in y0..y1 {
                for x in x0..x1 {
                    ideal.put_pixel(x, y, image::Rgb(rgb));
                }
            }
        };
        fill([10, 24, 470, 326], [15, 15, 15]);
        fill([35, 40, 445, 310], [120, 125, 130]);
        fill([51, 51, 429, 64], [40, 90, 200]);
        for i in 0..3 {
            let x0 = 51 + 19 + i * 120;
            fill([x0, 125, x0 + 95, 250], [230, 230, 235]);
        }
        let real = lens::IMX708_WIDE.with_lambda(-0.0365).at(w, h, None);
        warp_with(
            &ideal,
            |x, y| real.undistort((x, y)),
            Interpolation::Bilinear,
            Border::Constant(image::Rgb([0, 0, 0])),
        )
    }

    /// Runs the test `name` (this module's) again in a child process with
    /// [`CHILD`] set, and checks that it ran `child` to the end. The still
    /// program is a process-wide setting, so it is only ever set in a child.
    /// Returns the directory to run `child` in when this is that child.
    fn in_child(name: &str) -> Option<PathBuf> {
        if let Some(d) = std::env::var_os(CHILD) {
            return Some(PathBuf::from(d));
        }
        let d = dir(name);
        let tmp = d.join("tmp");
        std::fs::create_dir_all(&tmp).unwrap();
        let test = format!("shard1_gap_tests::{name}");
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args([&test, "--exact", "--test-threads=1", "--nocapture"])
            .env(CHILD, &d)
            // The still program's metadata files (and set_still's sweep of
            // other processes' ones) stay in this test's directory.
            .env("TMPDIR", &tmp)
            .output()
            .unwrap();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(out.status.success(), "child failed:\n{text}");
        assert!(d.join("child-done").is_file(), "child did not run:\n{text}");
        let _ = std::fs::remove_dir_all(&d);
        None
    }

    /// In the child: the fake still program set up, and a CSI camera with
    /// the wide lens over a fresh state dir in `d`.
    fn csi_camera(d: &std::path::Path, lens_fixed: bool) -> Camera {
        let script = fake_still(d);
        let jpeg = screen::encode_jpeg(&wide_scene(), 95).unwrap();
        std::fs::write(d.join("frame.jpg"), jpeg).unwrap();
        libcamera::set_still(script.to_str().unwrap());
        let csi = csi_backend(
            &Cli::parse_from(["tailvision", "--csi-settle-ms", "1"]),
            None,
        );
        let state = d.join("state");
        std::fs::create_dir_all(&state).unwrap();
        let mut cam = camera(&state, csi);
        cam.lens = Some(lens::IMX708_WIDE);
        cam.lens_fixed = lens_fixed;
        cam
    }

    /// Calibrates `cam` and checks the lock it stored; returns the lens note
    /// and the λ in memory and on disk afterwards.
    async fn calibrate_checked(cam: &Camera) -> (String, Option<f32>, Option<f32>) {
        let (lock, preview, note) = cam.calibrate().await.unwrap();
        assert_eq!(lock.shutter_us, Some(12000));
        assert_eq!(&preview[..2], [0xff, 0xd8]);
        let saved = cam.store.load().unwrap();
        assert_eq!(saved.camera_lock, Some(lock));
        let memory = cam.config.read().await.lens_lambda;
        (note.expect("a lens note"), memory, saved.lens_lambda)
    }

    /// Without --lens-lambda, calibration stores the λ it measured and says so.
    /// Also: the CSI format list is the still program's camera list.
    #[tokio::test]
    async fn calibrate_applies_the_measured_lambda() {
        let Some(d) = in_child("calibrate_applies_the_measured_lambda") else {
            return;
        };
        let cam = csi_camera(&d, false);
        let (note, memory, saved) = calibrate_checked(&cam).await;
        assert!(note.contains("lens measured and applied"), "{note}");
        assert!(memory.is_some(), "{note}");
        assert_eq!(saved, memory, "{note}");
        let formats = cam.formats().await.unwrap();
        assert!(formats.contains("0 : imx708_wide"), "{formats}");
        std::fs::write(d.join("child-done"), "").unwrap();
    }

    /// With --lens-lambda, calibration measures λ but keeps the given one.
    #[tokio::test]
    async fn calibrate_keeps_a_fixed_lambda() {
        let Some(d) = in_child("calibrate_keeps_a_fixed_lambda") else {
            return;
        };
        let cam = csi_camera(&d, true);
        let (note, memory, saved) = calibrate_checked(&cam).await;
        assert!(
            note.contains("not applied because --lens-lambda is set"),
            "{note}"
        );
        assert_eq!(memory, None, "{note}");
        assert_eq!(saved, None, "{note}");
        std::fs::write(d.join("child-done"), "").unwrap();
    }
}

/// Tests for the survivors of the cargo-mutants shard 2/4 re-measure of this
/// file: the screen selection must reach the recorder.
#[cfg(test)]
mod shard2_gap_tests {
    use super::*;

    fn record_camera() -> Camera {
        let cli = Arc::new(Cli::parse_from([
            "tailvision",
            "--device",
            "/nonexistent/video-for-test",
        ]));
        let dir = std::env::temp_dir().join("tailvision-main-shard2-unused");
        Camera {
            cli,
            backend: capture::Backend::V4l2,
            config: Arc::new(RwLock::new(config::Config::default())),
            store: Arc::new(config::Store::new(&dir)),
            queue: Default::default(),
            corners: Arc::new(pipeline::CornerCache::default()),
            lens: None,
            lens_fixed: false,
        }
    }

    /// reuse_detection, screen, manual_corners and min_area_ratio of a
    /// record call reach the recorder's screen request.
    #[test]
    fn record_request_carries_reuse_screen_corners_and_area() {
        let p = RecordParams {
            reuse_detection: Some(true),
            screen: Some(3),
            manual_corners: Some(vec![[1.0, 2.0], [30.0, 2.0], [30.0, 40.0], [1.0, 40.0]]),
            min_area_ratio: Some(0.25),
            ..Default::default()
        };
        let s = record_camera().record_request(&p).unwrap().screen;
        assert!(s.reuse_detection);
        assert_eq!(s.screen, Some(3));
        assert_eq!(
            s.manual_corners,
            Some([(1.0, 2.0), (30.0, 2.0), (30.0, 40.0), (1.0, 40.0)])
        );
        assert_eq!(s.options.min_area_ratio, 0.25);
    }

    /// The region of a record call reaches the recorder's screen request
    /// (it cannot be combined with `screen`, so it has its own call).
    #[test]
    fn record_request_carries_the_region() {
        let p = RecordParams {
            region: Some([1.0, 2.0, 300.0, 400.0]),
            ..Default::default()
        };
        let s = record_camera().record_request(&p).unwrap().screen;
        assert_eq!(s.region, Some([1.0, 2.0, 300.0, 400.0]));
        assert_eq!(s.screen, None);
        assert!(!s.reuse_detection);
        assert_eq!(s.options.min_area_ratio, 0.05);
    }
}

/// Tests for the survivors of the cargo-mutants re-measure at 6724bf9 that
/// need no production change: the request clamps and checks, the lens
/// profile choice and the touch point conversion.
#[cfg(test)]
mod main_gap_tests {
    use super::*;

    fn camera(lens: Option<lens::Profile>, lens_fixed: bool, lambda: Option<f32>) -> Camera {
        let cli = Arc::new(Cli::parse_from([
            "tailvision",
            "--device",
            "/nonexistent/video-for-test",
        ]));
        let dir = std::env::temp_dir().join("tailvision-main-gap-unused");
        let config = config::Config {
            lens_lambda: lambda,
            ..Default::default()
        };
        Camera {
            cli,
            backend: capture::Backend::V4l2,
            config: Arc::new(RwLock::new(config)),
            store: Arc::new(config::Store::new(&dir)),
            queue: Default::default(),
            corners: Arc::new(pipeline::CornerCache::default()),
            lens,
            lens_fixed,
        }
    }

    /// Kills `v.len() == 4` -> `true` in screen_request: any other count is rejected.
    #[test]
    fn screen_request_rejects_manual_corners_not_four() {
        let cam = camera(None, false, None);
        let with = |n: usize| {
            cam.screen_request(&ShotParams {
                manual_corners: Some(vec![[1.0, 2.0]; n]),
                ..Default::default()
            })
        };
        for n in [0, 3, 5] {
            let e = with(n).expect_err("wrong count must be rejected");
            assert!(e.to_string().contains("exactly four"), "{e}");
        }
        assert!(with(4).unwrap().manual_corners.is_some());
    }

    /// Kills the `-` of `clamp(-0.5, 0.5)` in screen_request.
    #[test]
    fn screen_request_margin_ratio_defaults_and_clamps_both_ways() {
        let cam = camera(None, false, None);
        let margin = |m: Option<f32>| {
            let p = ShotParams {
                margin_ratio: m,
                ..Default::default()
            };
            cam.screen_request(&p).unwrap().options.margin_ratio
        };
        assert_eq!(margin(None), 0.0);
        assert_eq!(margin(Some(-0.9)), -0.5);
        assert_eq!(margin(Some(-0.25)), -0.25);
        assert_eq!(margin(Some(0.9)), 0.5);
    }

    /// Kills `||`→`&&` at both places and `>`→`==` / `>`→`>=` of the fps check.
    #[test]
    fn record_request_checks_fps() {
        let cam = camera(None, false, None);
        let fps = |f: f32| {
            cam.record_request(&RecordParams {
                fps: Some(f),
                ..Default::default()
            })
        };
        assert_eq!(fps(30.0).unwrap().fps, Some(30.0));
        assert_eq!(fps(240.0).unwrap().fps, Some(240.0));
        for bad in [0.0, -1.0, f32::NAN, f32::INFINITY, 240.5, 241.0, 1000.0] {
            assert!(fps(bad).is_err(), "fps {bad} must be rejected");
        }
        assert_eq!(
            cam.record_request(&RecordParams::default()).unwrap().fps,
            None
        );
    }

    /// Kills the `!` on `lens_fixed` in lens_profile.
    #[test]
    fn lens_profile_uses_the_measured_lambda_unless_fixed() {
        let base = lens::IMX708_WIDE;
        let measured = base.with_lambda(-0.07);
        assert_ne!(base, measured);
        let free = camera(Some(base), false, Some(-0.07));
        assert_eq!(free.lens_profile(), Some(measured));
        let fixed = camera(Some(base), true, Some(-0.07));
        assert_eq!(fixed.lens_profile(), Some(base));
        assert_eq!(camera(None, false, Some(-0.07)).lens_profile(), None);
    }

    /// A server whose cache holds the geometry of a 640x480 frame with the
    /// screen at (100,100)..(500,300), made by the real pipeline.
    fn server_with_geometry() -> TailvisionServer {
        let cam = camera(None, false, None);
        let img = image::RgbImage::from_pixel(640, 480, image::Rgb([90, 90, 90]));
        let jpeg = screen::encode_jpeg(&img, 80).unwrap();
        let shot = capture::Shot {
            jpeg,
            width: 640,
            height: 480,
            fourcc: v4l2::FourCC(*b"MJPG"),
            frames_skipped: 0,
            crop: None,
        };
        let p = ShotParams {
            manual_corners: Some(vec![
                [100.0, 100.0],
                [500.0, 100.0],
                [500.0, 300.0],
                [100.0, 300.0],
            ]),
            ..Default::default()
        };
        let req = cam.screen_request(&p).unwrap();
        pipeline::screen_from_shot(&req, &cam.corners, shot, std::time::Instant::now()).unwrap();
        TailvisionServer::new(cam, None)
    }

    fn near(got: (u16, u16), want: (u16, u16)) {
        let d = |a: u16, b: u16| a.abs_diff(b);
        assert!(
            d(got.0, want.0) <= 2 && d(got.1, want.1) <= 2,
            "{got:?} != {want:?}"
        );
    }

    /// Kills the `Ok((0,0))`, `Ok((0,1))` and `Ok((1,0))` bodies of point.
    #[test]
    fn point_converts_screenshot_and_frame_pixels_to_the_digitizer() {
        let s = server_with_geometry();
        let g = s.camera.corners.geometry().unwrap();
        let (ow, oh) = (g.output_size.0 as f32, g.output_size.1 as f32);
        // screenshot pixels: the centre and the bottom-right corner
        near(
            s.point(ow / 2.0, oh / 2.0, false).unwrap(),
            touch::to_digitizer(0.5, 0.5),
        );
        near(
            s.point(ow, oh, false).unwrap(),
            (gadget::TOUCH_MAX, gadget::TOUCH_MAX),
        );
        near(
            s.point(ow / 4.0, oh * 0.75, false).unwrap(),
            touch::to_digitizer(0.25, 0.75),
        );
        // frame pixels: the screen centre, its far corner and a quarter point
        near(
            s.point(300.0, 200.0, true).unwrap(),
            touch::to_digitizer(0.5, 0.5),
        );
        near(
            s.point(500.0, 300.0, true).unwrap(),
            (gadget::TOUCH_MAX, gadget::TOUCH_MAX),
        );
        near(
            s.point(200.0, 250.0, true).unwrap(),
            touch::to_digitizer(0.25, 0.75),
        );
    }

    #[test]
    fn point_asks_for_a_screenshot_first() {
        let s = TailvisionServer::new(camera(None, false, None), None);
        for frame in [false, true] {
            let e = s.point(1.0, 1.0, frame).unwrap_err();
            assert!(e.message.contains("take_screenshot first"), "{e:?}");
        }
    }
}

/// Kills the `|=` -> `^=` / `&=` mutants in press_key: the key's own
/// modifiers (shift for "A") and the requested ones are combined by OR.
#[cfg(test)]
mod press_key_tests {
    use super::*;

    #[tokio::test]
    async fn press_key_ors_the_key_and_requested_modifiers() {
        let d =
            std::env::temp_dir().join(format!("tailvision-main-presskey-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        // `send` opens an existing node, as /dev/hidgN is; it never creates.
        std::fs::write(d.join("touch"), "").unwrap();
        std::fs::write(d.join("kbd"), "").unwrap();
        let cli = Arc::new(Cli::parse_from([
            "tailvision",
            "--device",
            "/nonexistent/video-for-test",
        ]));
        let cam = Camera {
            cli,
            backend: capture::Backend::V4l2,
            config: Arc::new(RwLock::new(config::Config::default())),
            store: Arc::new(config::Store::new(&d)),
            queue: Default::default(),
            corners: Arc::new(pipeline::CornerCache::default()),
            lens: None,
            lens_fixed: false,
        };
        let g = gadget::Gadget::with_nodes(d.join("touch"), d.join("kbd"));
        let s = TailvisionServer::new(cam, Some(Arc::new(g)));
        for (key, mods, want) in [
            // ^= would clear shift: 0x02 ^ 0x02 = 0
            ("A", Some("shift"), gadget::MOD_SHIFT),
            // &= would drop ctrl: 0x00 & 0x01 = 0
            ("a", Some("ctrl"), gadget::MOD_CTRL),
            ("A", Some("ctrl"), gadget::MOD_SHIFT | gadget::MOD_CTRL),
            ("A", None, gadget::MOD_SHIFT),
        ] {
            let r = s
                .press_key(Parameters(KeyParams {
                    key: key.into(),
                    modifiers: mods.map(Into::into),
                }))
                .await
                .unwrap();
            let text = serde_json::to_string(&r).unwrap();
            assert_ne!(r.is_error, Some(true), "{text}");
            assert!(
                text.contains(&format!("pressed {key} (modifiers 0x{want:02x})")),
                "{key} {mods:?}: {text}"
            );
        }
        // Every press ends with the all-up report.
        assert_eq!(std::fs::read(d.join("kbd")).unwrap(), [0u8; 8]);
        let _ = std::fs::remove_dir_all(&d);
    }
}

/// Tests for the survivors of the cargo-mutants shard 3/4 re-measure of this
/// file: the `record` reply, the `/record.mp4` headers, the still shrinker,
/// the recordings directory and the gadget's optional functions.
#[cfg(test)]
mod shard3_gap_tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "tailvision-main-shard3-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// A finished 2.5 s recording with no analysis.
    fn recording() -> record::Recording {
        record::Recording {
            id: "20261225T120000Z".into(),
            dir: PathBuf::from("/nonexistent/recordings/20261225T120000Z"),
            mp4: mp4::Mp4Info {
                width: 1280,
                height: 720,
                frames: 75,
                duration_us: 2_500_000,
                bytes: 123_456,
                avg_fps: 30.0,
            },
            info: serde_json::Value::Null,
            end: serde_json::json!({ "dropped": 2 }),
            report: None,
            stills: Vec::new(),
            events: Vec::new(),
            sheets: Vec::new(),
            sheet_notes: Vec::new(),
            analysis: None,
            screen_source: None,
            mode_note: None,
            warnings: Vec::new(),
            exposure_plan: None,
            scores_csv: None,
            sidecar: None,
        }
    }

    fn reply_json(r: &CallToolResult) -> String {
        serde_json::to_string(r).unwrap()
    }

    /// The reply names the MP4 and the report with absolute URLs on the
    /// given host and links the video.
    #[test]
    fn record_reply_links_the_video_and_report() {
        let r = reply_json(&record_result(&recording(), Some("unit.example:8080")));
        let video = "http://unit.example:8080/recordings/20261225T120000Z/video.mp4";
        let report = "http://unit.example:8080/recordings/20261225T120000Z/report.json";
        assert!(r.contains(&format!("MP4 {video} , report {report}")), "{r}");
        assert!(r.contains(&format!("MP4: {video}")), "{r}");
        assert!(r.contains("recorded 2.5 s: 1280x720"), "{r}");
    }

    /// Without a Host, the URLs use this machine's non-empty /etc/hostname
    /// (relative paths only when it has none).
    #[test]
    fn record_reply_without_host_uses_etc_hostname() {
        let path = "/recordings/20261225T120000Z/video.mp4";
        let expect = std::fs::read_to_string("/etc/hostname")
            .ok()
            .map(|h| h.trim().to_string())
            .filter(|h| !h.is_empty())
            .and_then(|h| mcp_content::absolute_url(None, Some(&h), path))
            .unwrap_or_else(|| path.to_string());
        let r = reply_json(&record_result(&recording(), None));
        assert!(r.contains(&format!("MP4: {expect}\"")), "{expect} in {r}");
    }

    /// `--record-dir` wins; else `<state-dir>/recordings`.
    #[test]
    fn record_dir_is_the_flag_or_under_the_state_dir() {
        let cli = Cli::parse_from(["tailvision", "--state-dir", "/var/lib/tv-unit"]);
        assert_eq!(
            record_dir_of(&cli),
            PathBuf::from("/var/lib/tv-unit/recordings")
        );
        let cli = Cli::parse_from([
            "tailvision",
            "--state-dir",
            "/var/lib/tv-unit",
            "--record-dir",
            "/srv/rec",
        ]);
        assert_eq!(record_dir_of(&cli), PathBuf::from("/srv/rec"));
    }

    /// The `/record.mp4` facts are added (duration in seconds), and the file
    /// server's Content-Type and Content-Disposition stay as they were.
    #[test]
    fn record_mp4_headers_add_the_facts_and_keep_the_file_headers() {
        let mut h = header::HeaderMap::new();
        h.insert(header::CONTENT_TYPE, "video/mp4".parse().unwrap());
        h.insert(
            header::CONTENT_DISPOSITION,
            "attachment; x".parse().unwrap(),
        );
        add_record_headers(&mut h, &recording());
        let get = |k: &str| h.get(k).map(|v| v.to_str().unwrap().to_string());
        assert_eq!(get("x-tailvision-duration").as_deref(), Some("2.500"));
        assert_eq!(get("x-tailvision-frames").as_deref(), Some("75"));
        assert_eq!(get("x-tailvision-dropped").as_deref(), Some("2"));
        assert_eq!(
            get("x-tailvision-glitches").as_deref(),
            Some("not analysed")
        );
        assert_eq!(get("content-type").as_deref(), Some("video/mp4"));
        assert_eq!(get("content-disposition").as_deref(), Some("attachment; x"));
    }

    /// A still too big at 640 px wide is scaled to 480 px (3/4) in the second
    /// round, not to 640 again or to the 64 px floor.
    #[test]
    fn shrink_jpeg_steps_down_by_three_quarters() {
        let img = image::RgbImage::from_fn(1280, 720, |x, y| {
            let n = ((x * 31 + y * 17) ^ (x * y)) as u8;
            image::Rgb([n, n.wrapping_mul(3), n.wrapping_add(x as u8)])
        });
        let enc = |w: u32, q: u8| {
            let h = 720 * w / 1280;
            let small = image::imageops::resize(&img, w, h, image::imageops::FilterType::Triangle);
            let mut out = Vec::new();
            let e = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, q);
            small.write_with_encoder(e).unwrap();
            out
        };
        let original = enc(1280, 95);
        let second = enc(480, 55);
        let max = second.len();
        assert!(enc(640, 70).len() > max && enc(640, 55).len() > max);
        assert!(original.len() > max);
        let out = shrink_jpeg(&original, max).expect("fits in the second round");
        let got = image::load_from_memory(&out).unwrap();
        assert_eq!((got.width(), got.height()), (480, 270));
    }

    /// The USB Ethernet and console functions are on by their flag or while
    /// their file exists.
    #[test]
    fn gadget_extra_is_the_flag_or_the_file() {
        let d = dir("gadget");
        let on = d.join("on");
        std::fs::write(&on, "").unwrap();
        let off = d.join("off");
        let parse = |eth: &std::path::Path, con: &std::path::Path, flags: &[&str]| {
            let mut args = vec![
                "tailvision".to_string(),
                "--usb-ethernet-file".into(),
                eth.display().to_string(),
                "--usb-console-file".into(),
                con.display().to_string(),
            ];
            args.extend(flags.iter().map(|f| f.to_string()));
            let cli = Cli::parse_from(args);
            (gadget_extra(&cli), usb_login(&cli))
        };
        let e = |ethernet, console| gadget::Extra { ethernet, console };
        // The serial port is there by default, for the setup console: no login.
        assert_eq!(parse(&off, &off, &[]), (e(false, true), false));
        assert_eq!(parse(&on, &off, &[]), (e(true, true), false));
        // --no-usb-setup leaves it out, unless the login is asked for.
        let no = "--no-usb-setup";
        assert_eq!(parse(&off, &off, &[no]), (e(false, false), false));
        assert_eq!(parse(&on, &off, &[no]), (e(true, false), false));
        assert_eq!(parse(&off, &on, &[no]), (e(false, true), true));
        assert_eq!(parse(&off, &on, &[]), (e(false, true), true));
        assert_eq!(
            parse(&off, &off, &["--usb-ethernet", "--usb-console", no]),
            (e(true, true), true)
        );
        let _ = std::fs::remove_dir_all(&d);
    }
}

#[cfg(test)]
mod startup_decision_tests {
    use super::*;

    fn info(model: &str) -> libcamera::CameraInfo {
        libcamera::CameraInfo {
            model: model.into(),
            autofocus: false,
        }
    }

    #[test]
    fn startup_lens_needs_a_profiled_csi_camera_and_a_nonzero_lambda() {
        let wide = info("0 : imx708_wide [4608x2592]");
        let csi = capture::Backend::Csi {
            settle: Duration::ZERO,
            autofocus: false,
            lock: None,
            extra_args: vec![],
        };
        let base = lens::IMX708_WIDE;
        assert_ne!(base.lambda, 0.0);
        assert_eq!(startup_lens(Some(&wide), &csi, None), Some(base));
        assert_eq!(
            startup_lens(Some(&wide), &csi, Some(-0.07)),
            Some(base.with_lambda(-0.07))
        );
        // λ = 0 turns the correction off.
        assert_eq!(startup_lens(Some(&wide), &csi, Some(0.0)), None);
        // No camera, a camera without a profile, or the UVC backend: none.
        assert_eq!(startup_lens(None, &csi, Some(-0.07)), None);
        assert_eq!(startup_lens(Some(&info("0 : imx219")), &csi, None), None);
        assert_eq!(
            startup_lens(Some(&wide), &capture::Backend::V4l2, None),
            None
        );
    }

    #[test]
    fn usb_start_needs_a_gadget_and_puts_the_login_before_the_setup_console() {
        use UsbSerial::{Login, Off, SetupConsole};
        // (gadget up, usb login, extra.ethernet, extra.console) -> (ethernet, serial)
        let cases = [
            ((false, false, false, false), (false, Off)),
            ((false, false, false, true), (false, Off)),
            ((false, false, true, false), (false, Off)),
            ((false, false, true, true), (false, Off)),
            ((false, true, false, false), (false, Off)),
            ((false, true, false, true), (false, Off)),
            ((false, true, true, false), (false, Off)),
            ((false, true, true, true), (false, Off)),
            ((true, false, false, false), (false, Off)),
            ((true, false, false, true), (false, SetupConsole)),
            ((true, false, true, false), (true, Off)),
            ((true, false, true, true), (true, SetupConsole)),
            ((true, true, false, false), (false, Login)),
            ((true, true, false, true), (false, Login)),
            ((true, true, true, false), (true, Login)),
            ((true, true, true, true), (true, Login)),
        ];
        for ((up, login, ethernet, console), (want_eth, want_serial)) in cases {
            assert_eq!(
                usb_start(up, login, gadget::Extra { ethernet, console }),
                UsbStart {
                    ethernet: want_eth,
                    serial: want_serial
                },
                "up={up} login={login} ethernet={ethernet} console={console}"
            );
        }
    }
}

#[cfg(test)]
mod usb_serial_role_tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "tailvision-main-usbrole-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Every combination of gadget, --no-gadget, --usb-console, the marker
    /// file and --no-usb-setup.
    #[test]
    fn usb_serial_role_covers_every_combination() {
        let d = dir("role");
        let on = d.join("on");
        std::fs::write(&on, "").unwrap();
        let off = d.join("off");
        for has_gadget in [false, true] {
            for no_gadget in [false, true] {
                for flag in [false, true] {
                    for marker in [false, true] {
                        for no_setup in [false, true] {
                            let file = if marker { &on } else { &off };
                            let mut args = vec![
                                "tailvision".to_string(),
                                "--usb-console-file".into(),
                                file.display().to_string(),
                            ];
                            for (set, f) in [
                                (no_gadget, "--no-gadget"),
                                (flag, "--usb-console"),
                                (no_setup, "--no-usb-setup"),
                            ] {
                                if set {
                                    args.push(f.into());
                                }
                            }
                            // Every combination parses, --usb-console with
                            // --no-usb-setup included.
                            let cli = Cli::try_parse_from(&args).expect("parses");
                            let want = if !has_gadget || no_gadget {
                                UsbSerialRole::None
                            } else if flag || marker {
                                UsbSerialRole::Login
                            } else if !no_setup {
                                UsbSerialRole::Setup
                            } else {
                                UsbSerialRole::None
                            };
                            assert_eq!(
                                usb_serial_role(&cli, has_gadget),
                                want,
                                "{args:?} gadget={has_gadget}"
                            );
                        }
                    }
                }
            }
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// The named cases, spelled out.
    #[test]
    fn usb_serial_role_named_cases() {
        let d = dir("named");
        let on = d.join("on");
        std::fs::write(&on, "").unwrap();
        let off = d.join("off");
        let role = |file: &std::path::Path, flags: &[&str], has_gadget: bool| {
            let mut args = vec![
                "tailvision".to_string(),
                "--usb-console-file".into(),
                file.display().to_string(),
            ];
            args.extend(flags.iter().map(|f| f.to_string()));
            usb_serial_role(&Cli::parse_from(args), has_gadget)
        };
        use UsbSerialRole::*;
        assert_eq!(role(&off, &[], true), Setup);
        assert_eq!(role(&off, &[], false), None, "no UDC");
        assert_eq!(role(&on, &["--no-gadget"], true), None);
        assert_eq!(role(&off, &["--usb-console"], true), Login);
        assert_eq!(role(&on, &[], true), Login, "marker");
        assert_eq!(role(&off, &["--no-usb-setup"], true), None);
        assert_eq!(
            role(&off, &["--usb-console", "--no-usb-setup"], true),
            Login
        );
        assert_eq!(role(&on, &["--no-usb-setup"], true), Login);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A fake /proc: a getty and a login holding ttyGS0 are picked; a getty
    /// on another tty, a shell on ttyGS0, the scanner itself, non-pid
    /// entries and a process without a readable fd directory are not.
    #[test]
    fn login_pids_holding_picks_only_logins_on_the_port() {
        use std::os::unix::fs::symlink;
        let d = dir("proc");
        let tty = std::path::Path::new("/dev/ttyGS0");
        let proc_ = |pid: &str, comm: &str, fds: &[&str]| {
            let p = d.join(pid);
            std::fs::create_dir_all(p.join("fd")).unwrap();
            std::fs::write(p.join("comm"), format!("{comm}\n")).unwrap();
            for (i, t) in fds.iter().enumerate() {
                symlink(t, p.join("fd").join(i.to_string())).unwrap();
            }
        };
        proc_("1", "init", &["/dev/console"]);
        proc_(
            "120",
            "getty",
            &["/dev/ttyGS0", "/dev/ttyGS0", "/dev/ttyGS0"],
        );
        proc_("121", "getty", &["/dev/ttyS0"]);
        proc_("130", "login", &["/dev/null", "/dev/ttyGS0"]);
        proc_("131", "sh", &["/dev/ttyGS0"]);
        proc_("140", "tailvision", &["/dev/ttyGS0", "socket:[1234]"]);
        proc_("150", "agetty", &["/dev/ttyGS01"]);
        proc_("self", "getty", &["/dev/ttyGS0"]);
        // A pid whose fd directory cannot be listed (gone, or not ours).
        std::fs::create_dir_all(d.join("160")).unwrap();
        std::fs::write(d.join("160/comm"), "getty\n").unwrap();
        std::fs::write(d.join("uptime"), "1 1\n").unwrap();
        assert_eq!(login_pids_holding(&d, tty), vec![120, 130]);
        assert!(login_pids_holding(&d.join("missing"), tty).is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Logs of the current thread (the test runtime is single-threaded).
    #[derive(Clone, Default)]
    struct GettyLog(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);
    impl std::io::Write for GettyLog {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// Runs `stop_getty` with a fake systemctl (`active`: its `is-active`
    /// exit code, `stop`: its `stop` exit code); returns the commands it was
    /// given and what was logged.
    async fn run_stop_getty(tag: &str, active: i32, stop: i32) -> (String, String) {
        use std::os::unix::fs::PermissionsExt;
        let d = dir(tag);
        let calls = d.join("calls");
        let fake = d.join("systemctl");
        std::fs::write(
            &fake,
            format!(
                "#!/bin/sh\necho \"$@\" >> {}\ncase \"$1\" in is-active) exit {active};; stop) exit {stop};; esac\n",
                calls.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        let log = GettyLog::default();
        let sub = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::INFO)
            .with_ansi(false)
            .with_writer({
                let log = log.clone();
                move || log.clone()
            })
            .finish();
        let _g = tracing::subscriber::set_default(sub);
        let proc_root = d.join("proc");
        std::fs::create_dir_all(&proc_root).unwrap();
        let no_kill = |pid: i32| -> std::io::Result<()> { panic!("signalled pid {pid}") };
        stop_getty_with(fake.to_str(), &proc_root, &d.join("ttyGS0"), &no_kill).await;
        let calls = std::fs::read_to_string(&calls).unwrap_or_default();
        let logged = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
        let _ = std::fs::remove_dir_all(&d);
        (calls, logged)
    }

    #[tokio::test]
    async fn stop_ttygs0_systemctl_stops_the_active_unit() {
        let (calls, logged) = run_stop_getty("stop_ok", 0, 0).await;
        assert_eq!(
            calls,
            "is-active --quiet serial-getty@ttyGS0.service\nstop serial-getty@ttyGS0.service\n"
        );
        assert!(
            logged.contains("stopped serial-getty@ttyGS0.service for the setup console"),
            "{logged}"
        );
    }

    #[tokio::test]
    async fn stop_ttygs0_systemctl_leaves_an_inactive_unit_alone() {
        let (calls, logged) = run_stop_getty("stop_inactive", 3, 0).await;
        assert_eq!(calls, "is-active --quiet serial-getty@ttyGS0.service\n");
        assert!(!logged.contains("serial-getty"), "{logged}");
    }

    /// A failing `systemctl stop` is logged as a warning and the function
    /// returns, so the setup console starts after it.
    #[tokio::test]
    async fn stop_ttygs0_failing_systemctl_warns_and_returns() {
        let (calls, logged) = run_stop_getty("stop_fail", 0, 5).await;
        assert!(
            calls.contains("stop serial-getty@ttyGS0.service"),
            "{calls}"
        );
        assert!(logged.contains("WARN"), "{logged}");
        assert!(
            logged.contains("systemctl stop serial-getty@ttyGS0.service failed"),
            "{logged}"
        );
        assert!(!logged.contains("for the setup console"), "{logged}");
    }

    /// Without systemd, systemctl is never run and nothing is logged for it.
    #[tokio::test]
    async fn stop_ttygs0_without_systemd_skips_systemctl() {
        let log = GettyLog::default();
        let sub = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::INFO)
            .with_writer({
                let log = log.clone();
                move || log.clone()
            })
            .finish();
        let _g = tracing::subscriber::set_default(sub);
        let d = dir("no_systemd");
        let no_kill = |pid: i32| -> std::io::Result<()> { panic!("signalled pid {pid}") };
        stop_getty_with(None, &d, &d.join("ttyGS0"), &no_kill).await;
        assert!(!String::from_utf8_lossy(&log.0.lock().unwrap()).contains("serial-getty"));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// `systemctl stop` that cannot even be started (the fake removes itself
    /// after `is-active`) logs the `Err` line, not the "failed" one.
    #[tokio::test]
    async fn stop_ttygs0_unstartable_systemctl_stop_warns() {
        use std::os::unix::fs::PermissionsExt;
        let d = dir("stop_err");
        let fake = d.join("systemctl");
        std::fs::write(&fake, "#!/bin/sh\nrm -f \"$0\"\nexit 0\n").unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        let log = GettyLog::default();
        let sub = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::INFO)
            .with_ansi(false)
            .with_writer({
                let log = log.clone();
                move || log.clone()
            })
            .finish();
        let _g = tracing::subscriber::set_default(sub);
        let no_kill = |pid: i32| -> std::io::Result<()> { panic!("signalled pid {pid}") };
        stop_getty_with(fake.to_str(), &d, &d.join("ttyGS0"), &no_kill).await;
        let logged = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
        assert!(logged.contains("WARN"), "{logged}");
        assert!(
            logged.contains("systemctl stop serial-getty@ttyGS0.service"),
            "{logged}"
        );
        assert!(logged.contains("error="), "{logged}");
        assert!(!logged.contains("failed"), "{logged}");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Builds a fake proc tree under `d/proc` (pid, comm, fd targets) and
    /// runs the pid scan with `kill`; returns what was logged. The port is
    /// the fake `d/ttyGS0`.
    async fn run_scan(
        d: &std::path::Path,
        procs: &[(&str, &str, &[&str])],
        kill: &(dyn Fn(i32) -> std::io::Result<()> + Sync),
    ) -> String {
        let root = d.join("proc");
        std::fs::create_dir_all(&root).unwrap();
        for (pid, comm, fds) in procs {
            let p = root.join(pid);
            std::fs::create_dir_all(p.join("fd")).unwrap();
            std::fs::write(p.join("comm"), format!("{comm}\n")).unwrap();
            for (i, t) in fds.iter().enumerate() {
                let t = t.replace("TTY", d.join("ttyGS0").to_str().unwrap());
                std::os::unix::fs::symlink(t, p.join("fd").join(i.to_string())).unwrap();
            }
        }
        let log = GettyLog::default();
        let sub = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::INFO)
            .with_ansi(false)
            .with_writer({
                let log = log.clone();
                move || log.clone()
            })
            .finish();
        let _g = tracing::subscriber::set_default(sub);
        stop_getty_with(None, &root, &d.join("ttyGS0"), kill).await;
        String::from_utf8(log.0.lock().unwrap().clone()).unwrap()
    }

    /// A holder in the fake tree gets the signal with its pid; once it lets
    /// go (the fake kill removes its directory) the function returns at once.
    #[tokio::test]
    async fn stop_getty_signals_the_holder_in_the_fake_tree() {
        let d = dir("scan_hit");
        let sent = std::sync::Mutex::new(Vec::new());
        let root = d.join("proc");
        let kill = |pid: i32| -> std::io::Result<()> {
            sent.lock().unwrap().push(pid);
            std::fs::remove_dir_all(root.join(pid.to_string()))
        };
        let logged = run_scan(
            &d,
            &[
                ("120", "getty", &["TTY"]),
                ("121", "getty", &["/dev/other"]),
                ("122", "sh", &["TTY"]),
            ],
            &kill,
        )
        .await;
        assert_eq!(*sent.lock().unwrap(), vec![120]);
        assert!(
            logged.contains("stopped a login holding the USB serial port"),
            "{logged}"
        );
        assert!(logged.contains("pid=120"), "{logged}");
        assert!(!logged.contains("still holds"), "{logged}");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// No holder: no signal, nothing logged.
    #[tokio::test]
    async fn stop_getty_without_a_holder_signals_nothing() {
        let d = dir("scan_none");
        let kill = |pid: i32| -> std::io::Result<()> { panic!("signalled pid {pid}") };
        let logged = run_scan(&d, &[("1", "init", &["/dev/console"])], &kill).await;
        assert!(logged.is_empty(), "{logged}");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// An unreadable (no fd directory) or vanished pid directory is skipped;
    /// the readable holder is still signalled.
    #[tokio::test]
    async fn stop_getty_skips_unreadable_pid_dirs() {
        let d = dir("scan_skip");
        let root = d.join("proc");
        std::fs::create_dir_all(root.join("160")).unwrap();
        std::fs::write(root.join("160/comm"), "getty\n").unwrap();
        // A dangling directory entry: a file named like a pid, no comm.
        std::fs::write(root.join("161"), "").unwrap();
        let sent = std::sync::Mutex::new(Vec::new());
        let kill = |pid: i32| -> std::io::Result<()> {
            sent.lock().unwrap().push(pid);
            std::fs::remove_dir_all(root.join(pid.to_string()))
        };
        run_scan(&d, &[("170", "agetty", &["TTY"])], &kill).await;
        assert_eq!(*sent.lock().unwrap(), vec![170]);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A failed signal is logged as a warning, and a holder that stays is
    /// reported after the wait.
    #[tokio::test]
    async fn stop_getty_logs_a_failed_signal_and_a_stubborn_holder() {
        let d = dir("scan_fail");
        let kill = |_pid: i32| -> std::io::Result<()> {
            Err(std::io::Error::from_raw_os_error(libc::EPERM))
        };
        let logged = run_scan(&d, &[("130", "login", &["TTY"])], &kill).await;
        assert!(
            logged.contains("could not stop a login on the USB serial port"),
            "{logged}"
        );
        assert!(logged.contains("pid=130"), "{logged}");
        assert!(
            logged.contains("a login still holds the USB serial port"),
            "{logged}"
        );
        let _ = std::fs::remove_dir_all(&d);
    }
}
