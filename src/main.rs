// tailvision: an MCP server that photographs whatever a USB webcam is pointed at.
//
// Runs on the machine the camera is plugged into (a Raspberry Pi Zero W, say)
// and speaks MCP over Streamable HTTP at `/mcp`. A plain `GET /shot.jpg` is
// served for browsers and curl, and `/` is a setup page for Wi-Fi, hostname,
// Tailscale and the access key. When no network is reachable the device
// raises an open `<hostname>-setup` hotspot so the setup page can be reached.
//
// Plain comments, not `//!`: fuzz/src/lib.rs and tests/fuzz_regressions.rs
// include!() this file, and inner doc comments are not allowed there.

mod banding;
mod board;
mod camera_lock;
mod capture;
mod config;
mod encode_params;
mod event_area;
<<<<<<< HEAD
mod exposure_plan;
=======
mod contact_sheet;
>>>>>>> d50691d (src/contact_sheet.rs: one small JPEG strip of the frames around an event (turn 1))
#[allow(dead_code)]
mod file_serve;
mod gadget;
mod glitch;
mod glitch_period;
mod glitch_stills;
mod h264_sps;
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
#[allow(dead_code)]
mod record_cleanup;
#[allow(dead_code)]
mod record_headers;
#[allow(dead_code)]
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
mod score_plot;
mod screen;
mod sensor_modes;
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
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::{StreamableHttpServerConfig, StreamableHttpService};
use rmcp::{ServerHandler, tool, tool_handler, tool_router};
use tokio::sync::{Mutex, RwLock};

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
    /// Where the access key is stored.
    #[arg(long, default_value = "/var/lib/tailvision")]
    state_dir: PathBuf,
    /// Wi-Fi interface managed by NetworkManager.
    #[arg(long, default_value = "wlan0")]
    pub wifi_iface: String,
    /// Seconds without any network before the setup hotspot is raised.
    #[arg(long, default_value_t = 60)]
    pub hotspot_after: u64,
    /// Seconds between attempts to leave the hotspot for a saved network.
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
    /// Never raise the setup hotspot (for development machines).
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

#[derive(Clone)]
pub struct Camera {
    cli: Arc<Cli>,
    backend: capture::Backend,
    config: Arc<RwLock<config::Config>>,
    store: Arc<config::Store>,
    /// Only one capture at a time: the device cannot be opened twice.
    lock: Arc<Mutex<()>>,
    corners: Arc<pipeline::CornerCache>,
    /// Distortion of the CSI module's lens, when it needs undoing.
    lens: Option<lens::Profile>,
    /// λ came from --lens-lambda: calibration measures but does not apply it.
    lens_fixed: bool,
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
        let _guard = self.lock.lock().await;
        tokio::task::spawn_blocking(move || capture::take_shot(&req))
            .await
            .context("capture task")?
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
        let _guard = self.lock.lock().await;
        let cache = self.corners.clone();
        tokio::task::spawn_blocking(move || {
            if debug {
                pipeline::take_debug(&req, &cache)
            } else {
                pipeline::take_screen(&req, &cache)
            }
        })
        .await
        .context("capture task")?
    }

    /// Measures focus / exposure / white balance on the CSI camera and stores
    /// them as the lock for all later captures; on a wide-angle module also
    /// measures the lens distortion from the screen's edges. Returns the lock,
    /// a preview and what the lens measurement found.
    pub async fn calibrate(
        &self,
    ) -> anyhow::Result<(libcamera::CameraLock, Vec<u8>, Option<String>)> {
        let _guard = self.lock.lock().await;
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
        let (lock, frame, measured) = tokio::task::spawn_blocking(move || {
            let (lock, frame) = libcamera::calibrate(&req)?;
            let measured = start.map(|p| {
                let img = screen::decode_jpeg(&frame.jpeg)?;
                lens::measure(&img, &p.at(img.width(), img.height(), frame.crop))
            });
            anyhow::Ok((lock, frame, measured))
        })
        .await
        .context("calibration task")??;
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
        let _guard = self.lock.lock().await;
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

fn tool_error(e: anyhow::Error) -> ErrorData {
    ErrorData::internal_error(format!("{e:#}"), None)
}

fn image_result(jpeg: &[u8], note: String) -> CallToolResult {
    let b64 = base64::engine::general_purpose::STANDARD.encode(jpeg);
    CallToolResult::success(vec![
        ContentBlock::image(b64, "image/jpeg"),
        ContentBlock::text(note),
    ])
}

#[tool_router]
impl TailvisionServer {
    fn new(camera: Camera, gadget: Option<Arc<gadget::Gadget>>) -> Self {
        Self { camera, gadget }
    }

    fn gadget(&self) -> Result<Arc<gadget::Gadget>, ErrorData> {
        self.gadget.clone().ok_or_else(|| {
            ErrorData::internal_error(
                "USB gadget is not active: the unit's USB port must be in peripheral mode and plugged into the device under test",
                None,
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
        let g = self.gadget()?;
        let (x, y) = self.point(p.x, p.y, p.frame_coords.unwrap_or(false))?;
        let hold = Duration::from_millis(p.hold_ms.unwrap_or(60).min(10_000));
        tokio::task::spawn_blocking(move || g.tap(x, y, hold))
            .await
            .map_err(|e| tool_error(e.into()))?
            .map_err(tool_error)?;
        Ok(CallToolResult::success(vec![ContentBlock::text(format!(
            "tapped ({:.0}, {:.0}) → digitizer ({x}, {y}), held {} ms",
            p.x,
            p.y,
            hold.as_millis()
        ))]))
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
        let g = self.gadget()?;
        let fc = p.frame_coords.unwrap_or(false);
        let from = self.point(p.x1, p.y1, fc)?;
        let to = self.point(p.x2, p.y2, fc)?;
        let duration = Duration::from_millis(p.duration_ms.unwrap_or(300).clamp(50, 10_000));
        tokio::task::spawn_blocking(move || g.swipe(from, to, duration))
            .await
            .map_err(|e| tool_error(e.into()))?
            .map_err(tool_error)?;
        Ok(CallToolResult::success(vec![ContentBlock::text(format!(
            "swiped {from:?} → {to:?} over {} ms",
            duration.as_millis()
        ))]))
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
        let g = self.gadget()?;
        let text = p.text.clone();
        let n = tokio::task::spawn_blocking(move || g.type_text(&text))
            .await
            .map_err(|e| tool_error(e.into()))?
            .map_err(tool_error)?;
        Ok(CallToolResult::success(vec![ContentBlock::text(format!(
            "typed {n} of {} characters",
            p.text.chars().count()
        ))]))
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
        let g = self.gadget()?;
        let (mut modifiers, code) = gadget::key_name_to_usage(&p.key)
            .ok_or_else(|| ErrorData::invalid_params(format!("unknown key {:?}", p.key), None))?;
        if let Some(m) = &p.modifiers {
            modifiers |= gadget::parse_modifiers(m)
                .map_err(|e| ErrorData::invalid_params(format!("{e:#}"), None))?;
        }
        tokio::task::spawn_blocking(move || g.key(modifiers, code))
            .await
            .map_err(|e| tool_error(e.into()))?
            .map_err(tool_error)?;
        Ok(CallToolResult::success(vec![ContentBlock::text(format!(
            "pressed {} (modifiers 0x{modifiers:02x})",
            p.key
        ))]))
    }

    #[tool(
        name = "take_screenshot",
        description = "Photograph the LCD the webcam is pointed at and return just the screen, perspective-corrected, as a JPEG. The screen is auto-detected each time unless reuse_detection or manual_corners is given; pass raw=true for the whole camera frame. The image comes out the way the camera sees it: the camera may be held at any angle and may move between calls, and the unit never guesses which way is up. If the text reads sideways or upside down, call again with rotation_degrees (90, 180 or 270); tap and swipe coordinates always refer to the image you received, whichever rotation it had.",
        annotations(read_only_hint = true, idempotent_hint = true)
    )]
    async fn take_screenshot(
        &self,
        Parameters(p): Parameters<ShotParams>,
    ) -> Result<CallToolResult, ErrorData> {
        if p.raw.unwrap_or(false) {
            let req = self
                .camera
                .request(p.width, p.height, p.skip_frames, p.quality);
            let shot = self.camera.shoot(req).await.map_err(tool_error)?;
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
        let req = self.camera.screen_request(&p).map_err(tool_error)?;
        let shot = self.camera.screen(req, false).await.map_err(tool_error)?;
        Ok(image_result(&shot.jpeg, pipeline::describe(&shot)))
    }

    #[tool(
        name = "capture_debug",
        description = "Return the camera frame (with a wide-angle module's lens distortion removed) with every screen found outlined in yellow and numbered from the left (pass that number as take_screenshot's screen, or a rough box around the one you want as its region), and the outline take_screenshot would use in green (big dot = top-left), to check or tune the detection.",
        annotations(read_only_hint = true, idempotent_hint = true)
    )]
    async fn capture_debug(
        &self,
        Parameters(p): Parameters<ShotParams>,
    ) -> Result<CallToolResult, ErrorData> {
        let req = self.camera.screen_request(&p).map_err(tool_error)?;
        let shot = self.camera.screen(req, true).await.map_err(tool_error)?;
        Ok(image_result(&shot.jpeg, pipeline::describe(&shot)))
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
        if !p.lock.unwrap_or(true) {
            self.camera.unlock().await.map_err(tool_error)?;
            return Ok(CallToolResult::success(vec![ContentBlock::text(
                "camera back to automatic focus, exposure and white balance",
            )]));
        }
        let (lock, jpeg, lens) = self.camera.calibrate().await.map_err(tool_error)?;
        let mut note = format!("camera locked: {lock}");
        if let Some(l) = lens {
            note.push_str("; ");
            note.push_str(&l);
        }
        Ok(image_result(&jpeg, note))
    }

    #[tool(
        name = "list_formats",
        description = "What the camera can capture: pixel formats and frame sizes of a UVC webcam, or the sensor and its modes for a CSI camera module.",
        annotations(read_only_hint = true, idempotent_hint = true)
    )]
    async fn list_formats(&self) -> Result<CallToolResult, ErrorData> {
        let text = self.camera.formats().await.map_err(tool_error)?;
        Ok(CallToolResult::success(vec![ContentBlock::text(text)]))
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
when the camera, the device or the lighting moves. list_formats tells what the camera can capture.";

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
        (StatusCode::INTERNAL_SERVER_ERROR, format!("{:#}\n", self.0)).into_response()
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

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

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
    let hotspot_password = match &cli.hotspot_password {
        Some(p) => p.clone(),
        None => std::fs::read_to_string(&cli.hotspot_password_file)
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|_| DEFAULT_HOTSPOT_PASSWORD.to_string()),
    };
    if !hotspot_password.is_empty() && hotspot_password.len() < 8 {
        anyhow::bail!("hotspot password must be at least 8 characters");
    }
    let wifi_country = cli.wifi_country.clone().or_else(|| {
        std::fs::read_to_string(&cli.wifi_country_file)
            .ok()
            .map(|s| s.trim().to_uppercase())
            .filter(|s| s.len() == 2)
    });
    let corners = Arc::new(pipeline::CornerCache::default());
    let config_shared = Arc::new(RwLock::new(config));
    let store_shared = Arc::new(store);
    libcamera::set_hang_limit(cli.csi_hang_limit_s);
    libcamera::set_still(&cli.csi_still);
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
    let lens = csi
        .as_ref()
        .filter(|_| matches!(backend, capture::Backend::Csi { .. }))
        .and_then(|i| lens::for_model(&i.model))
        .map(|p| match cli.lens_lambda {
            Some(l) => p.with_lambda(l),
            None => p,
        })
        .filter(|p| p.lambda != 0.0);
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
    let extra = gadget::Extra {
        ethernet: cli.usb_ethernet || std::path::Path::new(&cli.usb_ethernet_file).exists(),
        console: cli.usb_console || std::path::Path::new(&cli.usb_console_file).exists(),
    };
    let gadget = if cli.no_gadget {
        None
    } else {
        match gadget::Gadget::setup(PRODUCT_NAME, &hostname, extra) {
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
            lock: Arc::new(Mutex::new(())),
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
    if let Ok(h) = netmgr::hostname().await {
        netmgr::write_local_dns(&h);
    }
    if gadget.is_some() && extra.ethernet {
        tracing::info!("debugging USB Ethernet link enabled");
        tokio::spawn(netmgr::ensure_usb_ethernet());
    }
    if gadget.is_some() && extra.console {
        tokio::spawn(gadget::start_console_login());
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
    let serve = axum::serve(
        listener,
        router.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    );
    // SIGTERM (systemd, the LicheeRV Nano's init script) or Ctrl-C: return,
    // so the runtime drops its tasks and what they hold puts things back
    // (the status LED its trigger). Open connections are not waited for: an
    // MCP stream would hold the stop for as long as its client stays.
    tokio::select! {
        r = serve.into_future() => r?,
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
