//! USB gadget: the unit plugs into the device under test and shows up as a
//! touch screen and a keyboard (configfs/libcomposite). Two more functions can
//! be added, each with a command-line flag or a marker file on the boot
//! partition: a USB Ethernet (CDC ECM) link for debugging (`--usb-ethernet`)
//! and a serial console (CDC ACM, `--usb-console`), whose login the system
//! runs on `/dev/ttyGS0`. By default the unit is neither a network adapter nor
//! a serial port for the device under test.
//!
//! Needs `dtoverlay=dwc2,dr_mode=peripheral` and the `libcomposite` module.
//! `dwc2` is deliberately kept from auto-loading (deploy/modprobe-gadget.conf)
//! and loaded here instead, right before the gadget binds: a bound dwc2 with
//! no gadget looks like a broken device to the host, which then retries and
//! may power-cycle the port -- fatal when the unit is powered over that cable.
//! Without a UDC present everything here is a no-op.
//!
//! On a LicheeRV Nano the USB-C port is switched to device mode through
//! `/proc/cviusb/otg_role` instead, and Sipeed's own gadget (`g0`: RNDIS,
//! NCM, ... from the `usb.*` files on the boot partition) must be off, as it
//! is in tailvision's image: only one gadget can hold the UDC.

use std::fs;
use std::io::Write;
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};

const CONFIGFS: &str = "/sys/kernel/config/usb_gadget";
/// The SG2002's USB role switch (LicheeRV Nano).
const OTG_ROLE: &str = "/proc/cviusb/otg_role";
const GADGET: &str = "tailvision";

/// Digitizer logical range on both axes.
pub const TOUCH_MAX: u16 = 32767;

/// Single-touch digitizer: tip switch, 7 bits padding, X, Y (16-bit each).
///
/// No "In Range" usage: Linux maps it to BTN_TOOL_FINGER, and a device with
/// BTN_TOOL_FINGER but no INPUT_PROP_DIRECT is a touchpad to udev
/// (ID_INPUT_TOUCHPAD), so libinput turned taps into nothing and moves into
/// relative motion. With just the tip switch and absolute X/Y it is a
/// touchscreen to Linux, Android and Windows alike.
const TOUCH_REPORT_DESC: &[u8] = &[
    0x05, 0x0D, // Usage Page (Digitizers)
    0x09, 0x04, // Usage (Touch Screen)
    0xA1, 0x01, // Collection (Application)
    0x09, 0x22, //   Usage (Finger)
    0xA1, 0x02, //   Collection (Logical)
    0x09, 0x42, //     Usage (Tip Switch)
    0x15, 0x00, //     Logical Minimum (0)
    0x25, 0x01, //     Logical Maximum (1)
    0x75, 0x01, //     Report Size (1)
    0x95, 0x01, //     Report Count (1)
    0x81, 0x02, //     Input (Data,Var,Abs)
    0x95, 0x07, //     Report Count (7)
    0x81, 0x03, //     Input (Const) padding
    0x05, 0x01, //     Usage Page (Generic Desktop)
    0x09, 0x30, //     Usage (X)
    0x26, 0xFF, 0x7F, // Logical Maximum (32767)
    0x75, 0x10, //     Report Size (16)
    0x95, 0x01, //     Report Count (1)
    0x81, 0x02, //     Input (Data,Var,Abs)
    0x09, 0x31, //     Usage (Y)
    0x81, 0x02, //     Input (Data,Var,Abs)
    0xC0, //         End Collection
    0xC0, //       End Collection
];
const TOUCH_REPORT_LEN: usize = 5;

/// Boot-protocol keyboard: modifiers, reserved, six key codes.
const KEYBOARD_REPORT_DESC: &[u8] = &[
    0x05, 0x01, 0x09, 0x06, 0xA1, 0x01, 0x05, 0x07, 0x19, 0xE0, 0x29, 0xE7, 0x15, 0x00, 0x25, 0x01,
    0x75, 0x01, 0x95, 0x08, 0x81, 0x02, 0x95, 0x01, 0x75, 0x08, 0x81, 0x03, 0x95, 0x05, 0x75, 0x01,
    0x05, 0x08, 0x19, 0x01, 0x29, 0x05, 0x91, 0x02, 0x95, 0x01, 0x75, 0x03, 0x91, 0x03, 0x95, 0x06,
    0x75, 0x08, 0x15, 0x00, 0x25, 0x65, 0x05, 0x07, 0x19, 0x00, 0x29, 0x65, 0x81, 0x00, 0xC0,
];
const KEYBOARD_REPORT_LEN: usize = 8;

/// The touch input report: tip switch (bit 0), X and Y as little-endian u16,
/// both clamped to the descriptor's logical maximum.
/// Number of move reports in a swipe: one per 16 ms, 4..=120.
pub fn swipe_steps(duration: Duration) -> u32 {
    (duration.as_millis() / 16).clamp(4, 120) as u32
}

fn touch_report_bytes(down: bool, x: u16, y: u16) -> [u8; TOUCH_REPORT_LEN] {
    let [xl, xh] = x.min(TOUCH_MAX).to_le_bytes();
    let [yl, yh] = y.min(TOUCH_MAX).to_le_bytes();
    [u8::from(down), xl, xh, yl, yh]
}

/// The boot keyboard input report: modifiers, reserved, up to six key codes
/// (further keys are dropped).
fn key_report_bytes(modifiers: u8, keys: &[u8]) -> [u8; KEYBOARD_REPORT_LEN] {
    let mut r = [0u8; KEYBOARD_REPORT_LEN];
    r[0] = modifiers;
    for (i, k) in keys.iter().take(6).enumerate() {
        r[2 + i] = *k;
    }
    r
}

pub struct Gadget {
    touch: PathBuf,
    keyboard: PathBuf,
    /// Serialises reports so a swipe is not interleaved with a tap, and
    /// holds what the host was last told is pressed.
    lock: Mutex<Pressed>,
}

/// What the host currently sees pressed: updated only by reports that were
/// actually written. Every input sequence ends with a release, so this is
/// empty between calls unless a release failed; such a release is owed and
/// is sent at the start of the next call.
#[derive(Default)]
struct Pressed {
    /// Where the touch is down, as last reported.
    touch: Option<(u16, u16)>,
    /// A key report with keys or modifiers was written and not released.
    keys: bool,
}

/// Detaches the gadget from the UDC. An empty write never reaches configfs,
/// so this sends a bare newline, as `echo "" > UDC` does.
fn unbind(g: &Path) -> Result<()> {
    write(g.join("UDC"), "\n")
}

fn write(path: impl AsRef<Path>, value: impl AsRef<[u8]>) -> Result<()> {
    fs::write(path.as_ref(), value.as_ref())
        .with_context(|| format!("write {}", path.as_ref().display()))
}

/// Loads dwc2 (a no-op when already loaded or built in) and waits briefly
/// for the UDC to appear.
fn load_udc() -> Option<String> {
    load_udc_with(
        crate::board::current(),
        Path::new(OTG_ROLE),
        &udc_name,
        &|| std::process::Command::new("modprobe").arg("dwc2").output(),
        30,
        Duration::from_millis(100),
    )
}

/// `load_udc` with the board, the OTG role file, the UDC lookup, `modprobe
/// dwc2`, and the poll budget (`tries` polls, `pause` apart) as parameters,
/// so a host test can drive every branch.
fn load_udc_with(
    board: crate::board::Board,
    otg_role: &Path,
    udc: &dyn Fn() -> Option<String>,
    modprobe: &dyn Fn() -> std::io::Result<std::process::Output>,
    tries: u32,
    pause: Duration,
) -> Option<String> {
    if board == crate::board::Board::LicheeRvNano {
        // The SG2002's controller is built in; the port starts as a host.
        // Switch only when it is not a device already: the switch restarts
        // the controller, which would drop any gadget bound to it.
        let role = fs::read_to_string(otg_role).unwrap_or_default();
        if role.trim() != "device"
            && let Err(e) = fs::write(otg_role, "device")
        {
            tracing::warn!(error = %e, "{}", otg_role.display());
        }
        for _ in 0..tries {
            if let Some(u) = udc() {
                return Some(u);
            }
            std::thread::sleep(pause);
        }
        return None;
    }
    if let Some(u) = udc() {
        return Some(u);
    }
    match modprobe() {
        Ok(o) if !o.status.success() => {
            tracing::warn!(
                "modprobe dwc2: {}",
                String::from_utf8_lossy(&o.stderr).trim()
            );
        }
        Err(e) => tracing::warn!("modprobe dwc2: {e}"),
        _ => {}
    }
    for _ in 0..tries {
        if let Some(u) = udc() {
            return Some(u);
        }
        std::thread::sleep(pause);
    }
    None
}

/// First UDC the kernel offers, or None when the port is in host mode.
fn udc_name() -> Option<String> {
    first_udc(Path::new("/sys/class/udc"))
}

/// First entry of a `/sys/class/udc`-like directory (a seam for host tests;
/// also the setup lock's unplug watcher).
pub(crate) fn first_udc(dir: &Path) -> Option<String> {
    fs::read_dir(dir)
        .ok()?
        .flatten()
        .next()
        .map(|e| e.file_name().to_string_lossy().into_owned())
}

/// Stable, locally administered MAC addresses derived from the machine id
/// (Sipeed's image has none; its per-board key stands in).
fn mac_pair() -> (String, String) {
    let id = fs::read_to_string("/etc/machine-id")
        .or_else(|_| fs::read_to_string("/device_key"))
        .unwrap_or_default();
    mac_pair_from(&id)
}

/// The (device, host) MAC pair for a machine id: FNV-1a 64 of the trimmed
/// id, its low four bytes after the `02:70:` prefix; the host's last byte
/// has bit 0 flipped.
fn mac_pair_from(id: &str) -> (String, String) {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in id.trim().bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    let b = h.to_le_bytes();
    let dev = format!("02:70:{:02x}:{:02x}:{:02x}:{:02x}", b[0], b[1], b[2], b[3]);
    let host = format!(
        "02:70:{:02x}:{:02x}:{:02x}:{:02x}",
        b[0],
        b[1],
        b[2],
        b[3] ^ 1
    );
    (dev, host)
}

/// Another configfs gadget bound to `udc`, by name.
fn other_gadget_on(root: &Path, udc: &str) -> Option<String> {
    fs::read_dir(root).ok()?.flatten().find_map(|e| {
        let name = e.file_name().to_string_lossy().into_owned();
        let bound = fs::read_to_string(e.path().join("UDC")).unwrap_or_default();
        (name != GADGET && bound.trim() == udc).then_some(name)
    })
}

/// Parses a configfs `dev` file (`MAJOR:MINOR\n`). Anything else, including
/// extra fields such as `1:2:3`, is an error.
fn parse_dev_file(s: &str) -> Result<(u64, u64)> {
    let (major, minor) = s
        .trim()
        .split_once(':')
        .ok_or_else(|| anyhow!("odd dev file: {s}"))?;
    Ok((major.parse()?, minor.parse()?))
}

/// Splits a Linux `st_rdev` into (major, minor) (same as libc::major/minor).
/// The minor is masked to 32 bits like glibc's `unsigned int`; without that the
/// major's high bits (rdev bits 44..) leaked into minors >= 256 with a major >= 4096.
fn dev_major_minor(rdev: u64) -> (u64, u64) {
    (
        ((rdev >> 8) & 0xfff) | ((rdev >> 32) & !0xfff),
        (rdev & 0xff) | ((rdev >> 12) & 0xffff_ff00),
    )
}

/// Whether a node is a character device whose `st_rdev` is the function's
/// `major:minor`.
fn rdev_matches(is_char: bool, rdev: u64, major: u64, minor: u64) -> bool {
    is_char && dev_major_minor(rdev) == (major, minor)
}

/// Finds the /dev/hidgN node whose device number matches the function's `dev` file.
fn hidg_node(function_dir: &Path) -> Result<PathBuf> {
    let dev = fs::read_to_string(function_dir.join("dev"))
        .with_context(|| format!("read {}/dev", function_dir.display()))?;
    let (major, minor) = parse_dev_file(&dev)?;
    for _ in 0..20 {
        for entry in fs::read_dir("/dev")?.flatten() {
            let name = entry.file_name();
            if !name.to_string_lossy().starts_with("hidg") {
                continue;
            }
            let meta = entry.metadata()?;
            if rdev_matches(meta.file_type().is_char_device(), meta.rdev(), major, minor) {
                return Ok(entry.path());
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    bail!("no /dev/hidg* node for {}", function_dir.display())
}

/// The gadget's optional functions.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Extra {
    /// USB Ethernet (CDC ECM) to the device under test, for debugging.
    pub ethernet: bool,
    /// A serial console (CDC ACM) on `/dev/ttyGS0`.
    pub console: bool,
}

impl Extra {
    /// The configuration's name, as the host shows it.
    fn configuration(self) -> String {
        let mut s = String::from("touch + keyboard");
        if self.ethernet {
            s.push_str(" + ethernet");
        }
        if self.console {
            s.push_str(" + console");
        }
        s
    }
}

/// Runs a login on the console function's `/dev/ttyGS0` where the system does
/// not do it by itself. A LicheeRV Nano's inittab already respawns one there;
/// a Raspberry Pi starts systemd's `serial-getty@ttyGS0` once the node exists.
pub async fn start_console_login() {
    console_login(
        Path::new("/dev/ttyGS0"),
        20,
        Duration::from_millis(500),
        "systemctl",
        crate::libcamera::on_path,
    )
    .await;
}

/// `start_console_login` with the tty, the wait, the program and its PATH
/// lookup passed in so host tests can drive it.
async fn console_login(
    tty: &Path,
    tries: u32,
    delay: Duration,
    systemctl: &str,
    on_path: impl Fn(&str) -> bool,
) {
    for _ in 0..tries {
        if tty.exists() {
            break;
        }
        tokio::time::sleep(delay).await;
    }
    if !tty.exists() {
        tracing::warn!("USB console: {} did not appear", tty.display());
        return;
    }
    if !on_path(systemctl) {
        tracing::info!("USB console on {} (login from inittab)", tty.display());
        return;
    }
    match tokio::process::Command::new(systemctl)
        .args(["start", "serial-getty@ttyGS0.service"])
        .status()
        .await
    {
        Ok(st) if st.success() => tracing::info!("USB console on /dev/ttyGS0"),
        Ok(st) => tracing::warn!(%st, "USB console: serial-getty@ttyGS0 did not start"),
        Err(e) => tracing::warn!(error = %e, "USB console: systemctl"),
    }
}

/// Removes a configfs directory. Real configfs deletes a directory's
/// attribute files with it, so a plain `rmdir` is enough there; a plain
/// directory (the host tests' fake tree) still holds them and needs
/// `remove_dir_all`. A missing directory is not an error.
fn rmdir(p: &Path) -> std::io::Result<()> {
    match fs::remove_dir(p) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) if p.is_dir() => fs::remove_dir_all(p),
        r => r,
    }
}

/// Tears a gadget down in the reverse order of its construction: config
/// links, functions, the config's strings, the config, the gadget's strings,
/// then the gadget itself. Missing parts are tolerated, so it also clears a
/// half-built tree. The gadget must be unbound (a bound one refuses rmdir).
fn teardown(g: &Path) -> Result<()> {
    let c = g.join("configs/c.1");
    if let Ok(rd) = fs::read_dir(&c) {
        for e in rd.flatten() {
            // Only the function links are symlinks; MaxPower and strings/ are not.
            if e.file_type().is_ok_and(|t| t.is_symlink()) {
                let _ = fs::remove_file(e.path());
            }
        }
    }
    let subdirs = |d: PathBuf| -> Vec<PathBuf> {
        fs::read_dir(d)
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.path())
                    .filter(|p| p.is_dir())
                    .collect()
            })
            .unwrap_or_default()
    };
    for d in [
        subdirs(g.join("functions")),
        subdirs(c.join("strings")),
        vec![c.clone()],
        subdirs(g.join("strings")),
    ]
    .concat()
    {
        // Errors are ignored: the final rmdir of the gadget reports whether
        // anything was left. (Real configfs creates `strings` and `configs`
        // itself and removes them with the gadget.)
        let _ = rmdir(&d);
    }
    rmdir(g).with_context(|| format!("remove {}", g.display()))
}

/// True when both HID functions are linked into the configuration: what a
/// finished construction always leaves, and a killed one may not.
fn is_complete(g: &Path) -> bool {
    ["hid.touch", "hid.keyboard"]
        .iter()
        .all(|f| g.join("configs/c.1").join(f).symlink_metadata().is_ok())
}

/// `build`, but a failure removes what it made: configfs outlives the
/// process, and a partial gadget must not be left behind.
fn build_or_clean(g: &Path, serial: &str, product: &str, extra: Extra) -> Result<()> {
    build(g, serial, product, extra).inspect_err(|_| {
        let _ = teardown(g);
    })
}

/// Writes the descriptors, functions and the config link of a new gadget.
fn build(g: &Path, serial: &str, product: &str, extra: Extra) -> Result<()> {
    fs::create_dir_all(g)?;
    write(g.join("idVendor"), "0x1d6b")?; // Linux Foundation
    write(g.join("idProduct"), "0x0104")?; // Multifunction Composite Gadget
    write(g.join("bcdDevice"), "0x0100")?;
    write(g.join("bcdUSB"), "0x0200")?;
    fs::create_dir_all(g.join("strings/0x409"))?;
    write(g.join("strings/0x409/serialnumber"), serial)?;
    write(g.join("strings/0x409/manufacturer"), "Signal Slot Inc.")?;
    write(g.join("strings/0x409/product"), product)?;

    fs::create_dir_all(g.join("configs/c.1/strings/0x409"))?;
    write(
        g.join("configs/c.1/strings/0x409/configuration"),
        extra.configuration(),
    )?;
    write(g.join("configs/c.1/MaxPower"), "500")?;

    let touch = g.join("functions/hid.touch");
    fs::create_dir_all(&touch)?;
    write(touch.join("protocol"), "0")?;
    write(touch.join("subclass"), "0")?;
    write(touch.join("report_length"), TOUCH_REPORT_LEN.to_string())?;
    write(touch.join("report_desc"), TOUCH_REPORT_DESC)?;

    let kbd = g.join("functions/hid.keyboard");
    fs::create_dir_all(&kbd)?;
    write(kbd.join("protocol"), "1")?;
    write(kbd.join("subclass"), "1")?;
    write(kbd.join("report_length"), KEYBOARD_REPORT_LEN.to_string())?;
    write(kbd.join("report_desc"), KEYBOARD_REPORT_DESC)?;

    for f in ["hid.touch", "hid.keyboard"] {
        std::os::unix::fs::symlink(g.join("functions").join(f), g.join("configs/c.1").join(f))?;
    }
    Ok(())
}

/// Builds (or brings up to date) the gadget under the configfs `root` and
/// binds it to `udc`; returns the gadget's directory. Split from `setup` so
/// host tests can run it over a fake tree.
fn configure(root: &Path, udc: &str, product: &str, serial: &str, extra: Extra) -> Result<PathBuf> {
    let g = root.join(GADGET);
    if !root.exists() {
        bail!("{} missing: is libcomposite loaded?", root.display());
    }
    let unbound = fs::read_to_string(g.join("UDC"))
        .map(|s| s.trim().is_empty())
        .unwrap_or(true);
    if g.exists() && !is_complete(&g) && unbound {
        // Left by a run that died during the build: rebuild it. (A bound
        // gadget is never touched here: no needless unbind.)
        tracing::warn!("USB gadget left half built; rebuilding");
        teardown(&g)?;
    }
    let fresh = !g.exists();
    if fresh {
        build_or_clean(&g, serial, product, extra)?;
    }
    let mut bound = fs::read_to_string(g.join("UDC"))
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false);
    // The serial number is the hostname, which follows the board; the host
    // only reads it again when the gadget re-enumerates.
    let serial_file = g.join("strings/0x409/serialnumber");
    if fs::read_to_string(&serial_file)
        .ok()
        .as_deref()
        .map(str::trim)
        != Some(serial)
    {
        if bound {
            unbind(&g).context("unbind gadget to update the serial number")?;
            bound = false;
        }
        write(&serial_file, serial)?;
        tracing::info!(serial, "USB serial number updated");
    }
    // The optional functions follow the settings of this run, whatever an
    // earlier run left (configfs outlives the process).
    let mut changed = false;
    for (name, wanted) in [("ecm.usb0", extra.ethernet), ("acm.gs0", extra.console)] {
        let link = g.join("configs/c.1").join(name);
        if link.symlink_metadata().is_ok() == wanted {
            continue;
        }
        if bound {
            unbind(&g).with_context(|| format!("unbind gadget to change {name}"))?;
            bound = false;
        }
        if wanted {
            let f = g.join("functions").join(name);
            if !f.exists() {
                fs::create_dir_all(&f)?;
                if name == "ecm.usb0" {
                    let (dev_addr, host_addr) = mac_pair();
                    write(f.join("dev_addr"), &dev_addr)?;
                    write(f.join("host_addr"), &host_addr)?;
                }
            }
            std::os::unix::fs::symlink(&f, &link)?;
        } else {
            fs::remove_file(&link)?;
        }
        changed = true;
    }
    if changed {
        write(
            g.join("configs/c.1/strings/0x409/configuration"),
            extra.configuration(),
        )?;
    }
    // A gadget left by an earlier run keeps its old descriptors: refresh
    // any that this build changed. f_hid refuses the write (EBUSY) while
    // the function is part of a configuration, so unbind, unlink it from
    // the config, write, link it back; the host re-enumerates on rebind.
    for (name, desc, len) in [
        ("hid.touch", TOUCH_REPORT_DESC, TOUCH_REPORT_LEN),
        ("hid.keyboard", KEYBOARD_REPORT_DESC, KEYBOARD_REPORT_LEN),
    ] {
        let f = g.join("functions").join(name);
        if hid_function_is_current(&f, desc, len) {
            continue;
        }
        if bound {
            unbind(&g).context("unbind gadget to update descriptors")?;
            bound = false;
        }
        let link = g.join("configs/c.1").join(name);
        let linked = link.symlink_metadata().is_ok();
        if linked {
            fs::remove_file(&link)?;
        }
        write(f.join("report_length"), len.to_string())?;
        write(f.join("report_desc"), desc)?;
        if linked {
            std::os::unix::fs::symlink(&f, &link)?;
        }
        tracing::info!(function = name, "USB HID report descriptor updated");
    }
    if !bound {
        if let Some(other) = other_gadget_on(root, udc) {
            bail!(
                "the UDC {udc} is held by the gadget \"{other}\"{}",
                if other == "g0" {
                    " (Sipeed's USB networking: remove usb.dev from the boot partition)"
                } else {
                    ""
                }
            );
        }
        write(g.join("UDC"), udc).context("bind gadget to the UDC")?;
    }
    Ok(g)
}

impl Gadget {
    /// Builds and binds the gadget, or returns Ok(None) when there is no UDC.
    /// `extra` adds the optional functions (the Ethernet link itself is
    /// configured by `netmgr::ensure_usb_ethernet`, the console's login by
    /// `start_console_login`).
    pub fn setup(product: &str, serial: &str, extra: Extra) -> Result<Option<Gadget>> {
        // Leave the port alone if another gadget (Sipeed's USB networking on
        // the LicheeRV Nano) holds it.
        if let Some(udc) = udc_name()
            && let Some(other) = other_gadget_on(Path::new(CONFIGFS), &udc)
        {
            bail!(
                "the UDC {udc} is held by the gadget \"{other}\"{}",
                if other == "g0" {
                    " (Sipeed's USB networking: remove usb.dev from the boot partition)"
                } else {
                    ""
                }
            );
        }
        let Some(udc) = load_udc() else {
            return Ok(None);
        };
        let g = configure(Path::new(CONFIGFS), &udc, product, serial, extra)?;
        let touch = hidg_node(&g.join("functions/hid.touch"))?;
        let keyboard = hidg_node(&g.join("functions/hid.keyboard"))?;
        tracing::info!(udc, touch = %touch.display(), keyboard = %keyboard.display(), "USB gadget bound");
        Ok(Some(Gadget {
            touch,
            keyboard,
            lock: Mutex::default(),
        }))
    }

    /// A gadget that writes its reports to the given existing nodes (regular
    /// files in tests), for tests of the tools in main.rs.
    #[cfg(test)]
    pub(crate) fn with_nodes(touch: PathBuf, keyboard: PathBuf) -> Gadget {
        Gadget {
            touch,
            keyboard,
            lock: Mutex::default(),
        }
    }

    fn send(path: &Path, report: &[u8]) -> Result<()> {
        #[cfg(test)]
        sequence_tests::injected_failure(path)?;
        send_within(path, report, REPORT_TIMEOUT)
    }

    fn touch_report(&self, held: &mut Pressed, down: bool, x: u16, y: u16) -> Result<()> {
        Self::send(&self.touch, &touch_report_bytes(down, x, y))?;
        held.touch = down.then_some((x, y));
        Ok(())
    }

    fn key_report(&self, held: &mut Pressed, modifiers: u8, keys: &[u8]) -> Result<()> {
        Self::send(&self.keyboard, &key_report_bytes(modifiers, keys))?;
        held.keys = modifiers != 0 || !keys.is_empty();
        Ok(())
    }

    /// Releases whatever the host still sees pressed: the touch at its last
    /// reported point, all keys and modifiers. Tries both, returns the first
    /// error; what could not be released stays owed.
    fn release(&self, held: &mut Pressed) -> Result<()> {
        let mut first = None;
        if let Some((x, y)) = held.touch
            && let Err(e) = self.touch_report(held, false, x, y)
        {
            first = Some(e);
        }
        if held.keys
            && let Err(e) = self.key_report(held, 0, &[])
        {
            first.get_or_insert(e);
        }
        first.map_or(Ok(()), Err)
    }

    /// Runs one input sequence under the lock. A release owed by an earlier
    /// failed call is sent first; if the sequence fails, whatever it left
    /// pressed is released before the sequence's own error is returned, and
    /// a release that fails too is owed to the next call. Nothing extra is
    /// written when every report goes through.
    fn input<T>(&self, seq: impl FnOnce(&mut Pressed) -> Result<T>) -> Result<T> {
        let mut held = self.lock.lock().unwrap();
        self.release(&mut held)
            .context("release still owed from an earlier failed input")?;
        seq(&mut held).inspect_err(|_| {
            if let Err(e) = self.release(&mut held) {
                tracing::warn!(error = %format!("{e:#}"), "release after a failed input failed; owed to the next input");
            }
        })
    }

    /// Press at a point for `hold`, then release.
    pub fn tap(&self, x: u16, y: u16, hold: Duration) -> Result<()> {
        self.input(|held| {
            self.touch_report(held, true, x, y)?;
            std::thread::sleep(hold);
            self.touch_report(held, false, x, y)
        })
    }

    /// Press, move in small steps over `duration`, release.
    pub fn swipe(&self, from: (u16, u16), to: (u16, u16), duration: Duration) -> Result<()> {
        self.input(|held| {
            let steps = swipe_steps(duration);
            self.touch_report(held, true, from.0, from.1)?;
            for i in 1..=steps {
                let t = i as f32 / steps as f32;
                let x = from.0 as f32 + (to.0 as f32 - from.0 as f32) * t;
                let y = from.1 as f32 + (to.1 as f32 - from.1 as f32) * t;
                std::thread::sleep(duration / steps);
                self.touch_report(held, true, x.round() as u16, y.round() as u16)?;
            }
            std::thread::sleep(Duration::from_millis(30));
            self.touch_report(held, false, to.0, to.1)
        })
    }

    /// Presses and releases one key code with modifiers.
    pub fn key(&self, modifiers: u8, code: u8) -> Result<()> {
        self.input(|held| {
            self.key_report(held, modifiers, &[code])?;
            std::thread::sleep(Duration::from_millis(20));
            self.key_report(held, 0, &[])
        })
    }

    /// Types printable ASCII (US layout) plus newline (Enter), tab, and the
    /// control characters `\b` (Backspace), `\r` (Enter; `\r\n` is one
    /// Enter), ESC (Escape) and DEL (Delete). Other characters are skipped.
    /// Returns how many characters were typed (both of a `\r\n` count).
    pub fn type_text(&self, text: &str) -> Result<usize> {
        self.input(|held| {
            let mut typed = 0;
            let total = text.chars().count();
            for (modifiers, code, chars) in text_to_usages(text) {
                self.key_report(held, modifiers, &[code])
                    .and_then(|()| {
                        std::thread::sleep(Duration::from_millis(12));
                        self.key_report(held, 0, &[])
                    })
                    .with_context(|| format!("typed {typed} of {total} characters"))?;
                std::thread::sleep(Duration::from_millis(12));
                typed += chars;
            }
            Ok(typed)
        })
    }
}

/// True when the configfs HID function at `f` already has this build's
/// report descriptor and report length.
fn hid_function_is_current(f: &Path, desc: &[u8], len: usize) -> bool {
    fs::read(f.join("report_desc")).ok().as_deref() == Some(desc)
        && fs::read_to_string(f.join("report_length"))
            .ok()
            .and_then(|s| s.trim().parse::<usize>().ok())
            == Some(len)
}

/// How long one HID report may wait for the host to take the previous one.
/// f_hid holds a single report in flight: a host that is attached but not
/// polling (suspended, or a driver that never reads) would otherwise block
/// the write, and with it the gadget's lock and every later input, forever.
const REPORT_TIMEOUT: Duration = Duration::from_secs(2);

/// Writes one report to a `/dev/hidg*` node, waiting at most `timeout` for
/// it to be accepted: the node is opened non-blocking and polled for
/// POLLOUT (f_hid answers EAGAIN while a report is still pending).
fn send_within(path: &Path, report: &[u8], timeout: Duration) -> Result<()> {
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::OpenOptionsExt;

    let mut f = fs::OpenOptions::new()
        .write(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)
        .with_context(|| format!("open {}", path.display()))?;
    let fd = f.as_raw_fd();
    write_report(
        path,
        report,
        timeout,
        |buf| f.write(buf),
        |left| {
            let mut pfd = libc::pollfd {
                fd,
                events: libc::POLLOUT,
                revents: 0,
            };
            let ms = left.as_millis().clamp(1, libc::c_int::MAX as u128) as libc::c_int;
            // SAFETY: `pfd` is one valid pollfd for an fd `f` keeps open.
            if unsafe { libc::poll(&mut pfd, 1, ms) } < 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        },
    )
}

/// First and largest sleep between write attempts that keep getting EAGAIN.
/// A suspended UDC (dwc2 refuses to queue) leaves f_hid reporting POLLOUT
/// while every write still fails with EAGAIN, so without a sleep the loop
/// would spin at full CPU until the deadline.
const EAGAIN_BACKOFF_MIN: Duration = Duration::from_millis(1);
const EAGAIN_BACKOFF_MAX: Duration = Duration::from_millis(20);

/// The write loop of `send_within`, with the write and the POLLOUT wait
/// passed in so tests can drive it without a device.
fn write_report(
    path: &Path,
    report: &[u8],
    timeout: Duration,
    mut write: impl FnMut(&[u8]) -> std::io::Result<usize>,
    mut wait_writable: impl FnMut(Duration) -> std::io::Result<()>,
) -> Result<()> {
    let hint = "is the USB cable plugged into a host that reads it?";
    let deadline = Instant::now() + timeout;
    let mut backoff = EAGAIN_BACKOFF_MIN;
    let mut rest = report;
    while !rest.is_empty() {
        match write(rest) {
            Ok(n) if n < rest.len() => bail!(
                "write {}: short write, expected {} bytes, wrote {n} ({hint})",
                path.display(),
                rest.len()
            ),
            Ok(n) => {
                rest = &rest[n..];
                backoff = EAGAIN_BACKOFF_MIN;
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                let left = deadline.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    bail!(
                        "write {}: timed out after {} ms ({hint})",
                        path.display(),
                        timeout.as_millis()
                    );
                }
                std::thread::sleep(backoff.min(left));
                backoff = (backoff * 2).min(EAGAIN_BACKOFF_MAX);
                let left = deadline.saturating_duration_since(Instant::now());
                if let Err(e) = wait_writable(left)
                    && e.kind() != std::io::ErrorKind::Interrupted
                {
                    return Err(e).with_context(|| format!("poll {}", path.display()));
                }
            }
            Err(e) => {
                return Err(e).with_context(|| format!("write {} ({hint})", path.display()));
            }
        }
    }
    Ok(())
}

pub const MOD_CTRL: u8 = 0x01;
pub const MOD_SHIFT: u8 = 0x02;
pub const MOD_ALT: u8 = 0x04;
pub const MOD_GUI: u8 = 0x08;

/// What `type_text` presses for `text`: (modifiers, usage, characters
/// consumed) per key press. `\r\n` is one Enter consuming two characters;
/// characters without a mapping are left out.
pub fn text_to_usages(text: &str) -> Vec<(u8, u8, usize)> {
    let mut out = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        let mut consumed = 1;
        if ch == '\r' && chars.peek() == Some(&'\n') {
            chars.next();
            consumed = 2;
        }
        if let Some((m, c)) = ascii_to_usage(ch) {
            out.push((m, c, consumed));
        }
    }
    out
}

/// US-layout mapping of a character to (modifiers, HID usage). Includes the
/// control characters `\b` (Backspace), `\r` (Enter), ESC (Escape) and DEL
/// (Delete).
pub fn ascii_to_usage(ch: char) -> Option<(u8, u8)> {
    let shifted = |c: u8| Some((MOD_SHIFT, c));
    let plain = |c: u8| Some((0, c));
    match ch {
        'a'..='z' => plain(0x04 + (ch as u8 - b'a')),
        'A'..='Z' => shifted(0x04 + (ch as u8 - b'A')),
        '1'..='9' => plain(0x1E + (ch as u8 - b'1')),
        '0' => plain(0x27),
        '\n' | '\r' => plain(0x28),
        '\x1b' => plain(0x29),
        '\x08' => plain(0x2A),
        '\x7f' => plain(0x4C),
        '\t' => plain(0x2B),
        ' ' => plain(0x2C),
        '-' => plain(0x2D),
        '_' => shifted(0x2D),
        '=' => plain(0x2E),
        '+' => shifted(0x2E),
        '[' => plain(0x2F),
        '{' => shifted(0x2F),
        ']' => plain(0x30),
        '}' => shifted(0x30),
        '\\' => plain(0x31),
        '|' => shifted(0x31),
        ';' => plain(0x33),
        ':' => shifted(0x33),
        '\'' => plain(0x34),
        '"' => shifted(0x34),
        '`' => plain(0x35),
        '~' => shifted(0x35),
        ',' => plain(0x36),
        '<' => shifted(0x36),
        '.' => plain(0x37),
        '>' => shifted(0x37),
        '/' => plain(0x38),
        '?' => shifted(0x38),
        '!' => shifted(0x1E),
        '@' => shifted(0x1F),
        '#' => shifted(0x20),
        '$' => shifted(0x21),
        '%' => shifted(0x22),
        '^' => shifted(0x23),
        '&' => shifted(0x24),
        '*' => shifted(0x25),
        '(' => shifted(0x26),
        ')' => shifted(0x27),
        _ => None,
    }
}

/// Named keys for `press_key`: "enter", "esc", "tab", "backspace", "space",
/// "up"/"down"/"left"/"right", "home", "end", "pageup", "pagedown",
/// "delete", "f1".."f12", or a single character.
pub fn key_name_to_usage(name: &str) -> Option<(u8, u8)> {
    // A name that is exactly one character is that character, untrimmed and
    // case-sensitive: " " is Space and "A" keeps Shift.
    let mut single = name.chars();
    if let (Some(c), None) = (single.next(), single.next()) {
        return ascii_to_usage(c);
    }
    let n = name.trim().to_ascii_lowercase();
    let code = match n.as_str() {
        "enter" | "return" => 0x28,
        "esc" | "escape" => 0x29,
        "backspace" => 0x2A,
        "tab" => 0x2B,
        "space" => 0x2C,
        "capslock" => 0x39,
        "printscreen" => 0x46,
        "insert" => 0x49,
        "home" => 0x4A,
        "pageup" => 0x4B,
        "delete" | "del" => 0x4C,
        "end" => 0x4D,
        "pagedown" => 0x4E,
        "right" => 0x4F,
        "left" => 0x50,
        "down" => 0x51,
        "up" => 0x52,
        _ => {
            if let Some(num) = n.strip_prefix('f').and_then(|f| f.parse::<u8>().ok())
                && (1..=12).contains(&num)
            {
                0x3A + (num - 1)
            } else {
                return None;
            }
        }
    };
    Some((0, code))
}

/// Parses "ctrl+shift+c" style modifiers.
pub fn parse_modifiers(spec: &str) -> Result<u8> {
    let mut m = 0;
    for part in spec
        .split('+')
        .map(|p| p.trim().to_ascii_lowercase())
        .filter(|p| !p.is_empty())
    {
        m |= match part.as_str() {
            "ctrl" | "control" => MOD_CTRL,
            "shift" => MOD_SHIFT,
            "alt" | "option" => MOD_ALT,
            "gui" | "meta" | "super" | "win" | "cmd" => MOD_GUI,
            other => bail!("unknown modifier {other:?}"),
        };
    }
    Ok(m)
}

#[cfg(test)]
mod sequence_tests;

#[cfg(test)]
mod hid_tests;

#[cfg(test)]
mod hidg_node_tests;

#[cfg(test)]
mod gap_tests;

#[cfg(test)]
mod e2e_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_name_literal_space_is_the_space_key() {
        assert_eq!(key_name_to_usage(" "), Some((0, 0x2C)));
        assert_eq!(key_name_to_usage("space"), Some((0, 0x2C)));
    }

    #[test]
    fn key_name_uppercase_letter_keeps_shift() {
        assert_eq!(key_name_to_usage("A"), Some((MOD_SHIFT, 0x04)));
        assert_eq!(key_name_to_usage("a"), Some((0, 0x04)));
        // A single F is the letter, not a function key.
        assert_eq!(key_name_to_usage("F"), Some((MOD_SHIFT, 0x09)));
        assert_eq!(key_name_to_usage("f"), Some((0, 0x09)));
    }

    #[test]
    fn key_names_stay_case_insensitive_and_padding_tolerant() {
        assert_eq!(key_name_to_usage("Enter"), Some((0, 0x28)));
        assert_eq!(key_name_to_usage("ESC"), Some((0, 0x29)));
        assert_eq!(key_name_to_usage("F5"), Some((0, 0x3E)));
        assert_eq!(key_name_to_usage(" enter "), Some((0, 0x28)));
        assert_eq!(key_name_to_usage("  Tab"), Some((0, 0x2B)));
        assert_eq!(key_name_to_usage(""), None);
        assert_eq!(key_name_to_usage("  "), None);
    }

    #[test]
    fn control_characters_map_to_their_keys() {
        assert_eq!(ascii_to_usage('\x08'), Some((0, 0x2A)));
        assert_eq!(ascii_to_usage('\r'), Some((0, 0x28)));
        assert_eq!(ascii_to_usage('\x1b'), Some((0, 0x29)));
        assert_eq!(ascii_to_usage('\x7f'), Some((0, 0x4C)));
        assert_eq!(ascii_to_usage('\x01'), None);
    }

    #[test]
    fn crlf_is_one_enter_and_lone_cr_is_enter() {
        assert_eq!(text_to_usages("\r\n"), [(0, 0x28, 2)]);
        assert_eq!(text_to_usages("\r"), [(0, 0x28, 1)]);
        assert_eq!(
            text_to_usages("\r\r\n\n"),
            [(0, 0x28, 1), (0, 0x28, 2), (0, 0x28, 1)]
        );
        assert_eq!(
            text_to_usages("a\x08b\r\n"),
            [(0, 0x04, 1), (0, 0x2A, 1), (0, 0x05, 1), (0, 0x28, 2)]
        );
    }

    #[test]
    fn configuration_names_the_functions() {
        assert_eq!(Extra::default().configuration(), "touch + keyboard");
        let all = Extra {
            ethernet: true,
            console: true,
        };
        assert_eq!(all.configuration(), "touch + keyboard + ethernet + console");
    }

    #[test]
    fn key_mapping() {
        assert_eq!(ascii_to_usage('a'), Some((0, 0x04)));
        assert_eq!(ascii_to_usage('Z'), Some((MOD_SHIFT, 0x1D)));
        assert_eq!(ascii_to_usage('0'), Some((0, 0x27)));
        assert_eq!(ascii_to_usage('!'), Some((MOD_SHIFT, 0x1E)));
        assert_eq!(ascii_to_usage('あ'), None);
        assert_eq!(key_name_to_usage("Enter"), Some((0, 0x28)));
        assert_eq!(key_name_to_usage("f12"), Some((0, 0x45)));
        assert_eq!(key_name_to_usage("f13"), None);
        assert_eq!(key_name_to_usage("x"), Some((0, 0x1B)));
        assert_eq!(parse_modifiers("ctrl+alt").unwrap(), MOD_CTRL | MOD_ALT);
        assert!(parse_modifiers("hyper").is_err());
    }

    #[test]
    fn descriptors_have_sane_sizes() {
        assert_eq!(TOUCH_REPORT_DESC.len(), 45);
        assert_eq!(KEYBOARD_REPORT_DESC.len(), 63);
        let (a, b) = mac_pair();
        assert_ne!(a, b);
        assert!(a.starts_with("02:70:"));
    }

    #[test]
    fn mac_pair_is_fnv1a_of_the_trimmed_id() {
        // FNV-1a 64: "" = 0xcbf29ce484222325, "a" = 0xaf63dc4c8601ec8c,
        // "0123456789abcdef" = 0x2e373913e5ad677d; low four bytes, LE.
        let pair = |d: &str, h: &str| (d.to_string(), h.to_string());
        assert_eq!(
            mac_pair_from("0123456789abcdef\n"),
            pair("02:70:7d:67:ad:e5", "02:70:7d:67:ad:e4")
        );
        assert_eq!(
            mac_pair_from("a"),
            pair("02:70:8c:ec:01:86", "02:70:8c:ec:01:87")
        );
        assert_eq!(
            mac_pair_from(""),
            pair("02:70:25:23:22:84", "02:70:25:23:22:85")
        );
    }

    #[test]
    fn unbind_writes_a_newline_to_udc() {
        let f = Fake::new("unbind-nl");
        fs::write(f.0.join("UDC"), "fake.udc").unwrap();
        unbind(&f.0).unwrap();
        assert_eq!(fs::read_to_string(f.0.join("UDC")).unwrap(), "\n");
    }

    #[test]
    fn hidg_node_without_a_dev_file_is_an_error() {
        let f = Fake::new("hidg-nodev");
        let e = hidg_node(&f.0).unwrap_err().to_string();
        assert!(e.contains("/dev"), "{e}");
    }

    #[test]
    fn hidg_node_only_considers_hidg_nodes() {
        // /dev/null is the char device 1:3 but not a hidg node: it must not
        // be taken (the search gives up after its 2 s of retries instead).
        let f = Fake::new("hidg-null");
        fs::write(f.0.join("dev"), "1:3\n").unwrap();
        let r = hidg_node(&f.0);
        assert!(r.is_err(), "took {r:?}");
    }

    #[test]
    fn rmdir_of_a_missing_directory_is_ok() {
        let f = Fake::new("rmdir-missing");
        rmdir(&f.0.join("nope")).unwrap();
    }

    #[test]
    fn rmdir_of_a_file_is_an_error_and_keeps_it() {
        let f = Fake::new("rmdir-file");
        let file = f.0.join("plain");
        fs::write(&file, "x").unwrap();
        assert!(rmdir(&file).is_err());
        assert!(file.exists(), "rmdir must not delete a regular file");
        // A symlink to a file is not a directory either: it must stay.
        // (`remove_dir_all` would remove the link itself.)
        let link = f.0.join("link");
        std::os::unix::fs::symlink(&file, &link).unwrap();
        assert!(rmdir(&link).is_err());
        assert!(
            link.symlink_metadata().is_ok(),
            "rmdir must not delete a symlink to a file"
        );
    }

    #[test]
    fn rmdir_removes_a_directory_with_files() {
        let f = Fake::new("rmdir-full");
        let d = f.0.join("d");
        fs::create_dir_all(d.join("sub")).unwrap();
        fs::write(d.join("attr"), "1").unwrap();
        rmdir(&d).unwrap();
        assert!(!d.exists());
    }

    #[test]
    fn complete_unbound_gadget_is_kept_not_rebuilt() {
        let f = Fake::new("keep-unbound");
        f.run("sn", Extra::default()).unwrap();
        unbind(&f.g()).unwrap();
        assert!(is_complete(&f.g()));
        fs::write(f.g().join("marker"), "m").unwrap();
        f.run("sn", Extra::default()).unwrap();
        assert!(
            f.g().join("marker").exists(),
            "complete gadget was torn down"
        );
        assert_eq!(f.read("UDC"), "fake.udc");

        // Without the keyboard link it is half built and is rebuilt.
        unbind(&f.g()).unwrap();
        fs::remove_file(f.g().join("configs/c.1/hid.keyboard")).unwrap();
        assert!(!is_complete(&f.g()));
        f.run("sn", Extra::default()).unwrap();
        assert!(!f.g().join("marker").exists(), "half-built gadget kept");
        assert!(f.linked("hid.keyboard"));
    }

    #[test]
    fn incomplete_but_bound_gadget_is_not_torn_down() {
        // A bound gadget is never rebuilt here, even when a link is missing.
        let f = Fake::new("keep-bound");
        f.run("sn", Extra::default()).unwrap();
        fs::remove_file(f.g().join("configs/c.1/hid.keyboard")).unwrap();
        fs::write(f.g().join("marker"), "m").unwrap();
        f.run("sn", Extra::default()).unwrap();
        assert!(f.g().join("marker").exists(), "bound gadget was torn down");
    }

    // Fake configfs. Limits, deliberately not imitated: real configfs creates
    // the attribute files itself on mkdir (here `write` creates them), refuses
    // rmdir of a function that is still linked into a config, refuses writes
    // to `report_desc` (EBUSY) of a linked HID function, and rejects a UDC
    // write that names no real UDC. The unbound state is the file `UDC`
    // holding "\n" (what `unbind` writes); real configfs would show it empty.
    struct Fake(PathBuf);
    impl Fake {
        fn new(tag: &str) -> Fake {
            let d = std::env::temp_dir()
                .join(format!("tailvision-gadget-{}-{tag}", std::process::id()));
            let _ = fs::remove_dir_all(&d);
            fs::create_dir_all(&d).unwrap();
            Fake(d)
        }
        fn g(&self) -> PathBuf {
            self.0.join(GADGET)
        }
        fn run(&self, serial: &str, extra: Extra) -> Result<PathBuf> {
            configure(&self.0, "fake.udc", "Prod", serial, extra)
        }
        fn read(&self, rel: &str) -> String {
            fs::read_to_string(self.g().join(rel)).unwrap_or_else(|_| panic!("read {rel}"))
        }
        fn linked(&self, f: &str) -> bool {
            self.g()
                .join("configs/c.1")
                .join(f)
                .symlink_metadata()
                .is_ok()
        }
    }
    impl Drop for Fake {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// A FIFO in a fresh directory, with a reader that never reads (a host
    /// that does not poll the HID endpoint). Returns (dir, fifo, reader).
    fn stalled_fifo(tag: &str) -> (Fake, PathBuf, fs::File) {
        use std::os::unix::ffi::OsStrExt;
        use std::os::unix::fs::OpenOptionsExt;
        let f = Fake::new(tag);
        let fifo = f.0.join("hidg0");
        let c = std::ffi::CString::new(fifo.as_os_str().as_bytes()).unwrap();
        // SAFETY: `c` is a valid NUL-terminated path.
        assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
        let reader = fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(&fifo)
            .unwrap();
        (f, fifo, reader)
    }

    #[test]
    fn hid_write_to_a_host_that_does_not_read_times_out() {
        let (_f, fifo, _reader) = stalled_fifo("stall");
        // Fill the pipe: the next write would block, as f_hid's does while
        // the previous report is still pending.
        {
            use std::os::unix::fs::OpenOptionsExt;
            let mut w = fs::OpenOptions::new()
                .write(true)
                .custom_flags(libc::O_NONBLOCK)
                .open(&fifo)
                .unwrap();
            let chunk = [0u8; 4096];
            loop {
                match w.write(&chunk) {
                    Ok(_) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                    Err(e) => panic!("fill: {e}"),
                }
            }
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let p = fifo.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Gadget::send(&p, &[1, 2, 3, 4, 5]));
        });
        let r = rx
            .recv_timeout(REPORT_TIMEOUT + Duration::from_secs(5))
            .expect("a HID write to a host that never reads must not block forever");
        let e = r.unwrap_err().to_string();
        assert!(e.contains("timed out"), "{e}");
    }

    #[test]
    fn hid_write_waits_for_a_host_that_reads_late() {
        use std::io::Read;
        use std::os::unix::fs::OpenOptionsExt;
        let (_f, fifo, mut reader) = stalled_fifo("late");
        let mut filled = 0usize;
        {
            let mut w = fs::OpenOptions::new()
                .write(true)
                .custom_flags(libc::O_NONBLOCK)
                .open(&fifo)
                .unwrap();
            let chunk = [0u8; 4096];
            loop {
                match w.write(&chunk) {
                    Ok(n) => filled += n,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                    Err(e) => panic!("fill: {e}"),
                }
            }
        }
        let mut drain = reader.try_clone().unwrap();
        let host = std::thread::spawn(move || {
            // The host starts reading only after the first write got EAGAIN.
            std::thread::sleep(Duration::from_millis(100));
            let mut left = filled;
            let mut buf = [0u8; 4096];
            while left > 0 {
                match drain.read(&mut buf[..left.min(4096)]) {
                    Ok(n) => left -= n,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(1));
                    }
                    Err(e) => panic!("drain: {e}"),
                }
            }
        });
        send_within(&fifo, &[1, 2, 3, 4, 5], Duration::from_secs(2)).unwrap();
        host.join().unwrap();
        let mut got = [0u8; 8];
        let n = reader.read(&mut got).unwrap();
        assert_eq!(&got[..n], &[1, 2, 3, 4, 5]);
    }

    /// Runs `write_report` over scripted write results; returns the result,
    /// the number of write attempts and of POLLOUT waits.
    fn scripted_write(script: Vec<std::io::Result<usize>>) -> (Result<()>, usize, usize) {
        scripted_write_and_wait(script, Vec::new())
    }

    /// `scripted_write` with scripted POLLOUT wait results as well (each
    /// defaults to success once its script runs out).
    fn scripted_write_and_wait(
        writes: Vec<std::io::Result<usize>>,
        waits: Vec<std::io::Result<()>>,
    ) -> (Result<()>, usize, usize) {
        let (mut writes, mut wait_results) = (writes.into_iter(), waits.into_iter());
        let (mut attempts, mut waits) = (0, 0);
        let r = write_report(
            Path::new("/dev/hidg-fake"),
            &[1, 2, 3, 4, 5],
            Duration::from_millis(200),
            |buf| {
                attempts += 1;
                writes.next().unwrap_or(Ok(buf.len()))
            },
            |_| {
                waits += 1;
                wait_results.next().unwrap_or(Ok(()))
            },
        );
        (r, attempts, waits)
    }

    #[test]
    fn failed_pollout_wait_is_an_error() {
        let (r, attempts, waits) = scripted_write_and_wait(
            vec![Err(std::io::ErrorKind::WouldBlock.into())],
            vec![Err(std::io::Error::from_raw_os_error(libc::EBADF))],
        );
        let e = format!("{:#}", r.unwrap_err());
        assert!(e.contains("poll /dev/hidg-fake"), "{e}");
        assert_eq!((attempts, waits), (1, 1));
    }

    #[test]
    fn interrupted_pollout_wait_is_retried() {
        let (r, attempts, waits) = scripted_write_and_wait(
            vec![Err(std::io::ErrorKind::WouldBlock.into())],
            vec![Err(std::io::ErrorKind::Interrupted.into())],
        );
        r.unwrap();
        assert_eq!((attempts, waits), (2, 1));
    }

    #[test]
    fn interrupted_write_is_retried_at_once() {
        let (r, attempts, waits) =
            scripted_write(vec![Err(std::io::ErrorKind::Interrupted.into())]);
        r.unwrap();
        assert_eq!((attempts, waits), (2, 0));
    }

    #[test]
    fn other_write_errors_fail_at_once() {
        let (r, attempts, waits) = scripted_write(vec![Err(std::io::Error::from_raw_os_error(
            libc::ESHUTDOWN,
        ))]);
        let e = format!("{:#}", r.unwrap_err());
        assert!(!e.contains("timed out"), "{e}");
        assert!(e.contains("write /dev/hidg-fake"), "{e}");
        assert_eq!((attempts, waits), (1, 0));
    }

    #[test]
    fn held_state_follows_the_written_reports() {
        let f = Fake::new("held");
        let g = Gadget {
            touch: f.0.join("touch"),
            keyboard: f.0.join("kbd"),
            lock: Mutex::default(),
        };
        // `send` opens an existing node, as /dev/hidgN is; it never creates.
        fs::write(&g.touch, "").unwrap();
        fs::write(&g.keyboard, "").unwrap();
        let mut held = Pressed::default();
        for (mods, keys, pressed) in [
            (0, &[0x04u8][..], true),
            (MOD_SHIFT, &[][..], true),
            (MOD_CTRL, &[0x06][..], true),
            (0, &[][..], false),
        ] {
            g.key_report(&mut held, mods, keys).unwrap();
            assert_eq!(held.keys, pressed, "{mods:#x} {keys:?}");
            assert_eq!(fs::read(&g.keyboard).unwrap(), key_report_bytes(mods, keys));
        }
        g.touch_report(&mut held, true, 10, 20).unwrap();
        assert_eq!(held.touch, Some((10, 20)));
        assert_eq!(fs::read(&g.touch).unwrap(), [1, 10, 0, 20, 0]);
        g.touch_report(&mut held, false, 10, 20).unwrap();
        assert_eq!(held.touch, None);
        assert_eq!(fs::read(&g.touch).unwrap(), [0, 10, 0, 20, 0]);
    }

    #[test]
    fn hid_write_with_room_goes_through() {
        use std::io::Read;
        let (_f, fifo, mut reader) = stalled_fifo("room");
        send_within(&fifo, &[1, 2, 3, 4, 5], Duration::from_millis(100)).unwrap();
        let mut got = [0u8; 8];
        let n = reader.read(&mut got).unwrap();
        assert_eq!(&got[..n], &[1, 2, 3, 4, 5]);
    }

    fn ext(ethernet: bool, console: bool) -> Extra {
        Extra { ethernet, console }
    }

    #[test]
    fn fresh_tree_for_each_option_combination() {
        for (eth, con) in [(false, false), (true, false), (false, true), (true, true)] {
            let f = Fake::new(&format!("fresh{}{}", eth as u8, con as u8));
            let e = ext(eth, con);
            let g = f.run("sn1", e).unwrap();
            assert_eq!(g, f.g());
            assert_eq!(f.read("idVendor"), "0x1d6b");
            assert_eq!(f.read("idProduct"), "0x0104");
            assert_eq!(f.read("strings/0x409/serialnumber"), "sn1");
            assert_eq!(f.read("strings/0x409/product"), "Prod");
            assert_eq!(f.read("configs/c.1/MaxPower"), "500");
            assert_eq!(
                f.read("configs/c.1/strings/0x409/configuration"),
                e.configuration()
            );
            assert_eq!(f.read("UDC"), "fake.udc");
            assert_eq!(f.read("functions/hid.touch/report_length"), "5");
            assert_eq!(f.read("functions/hid.keyboard/report_length"), "8");
            assert_eq!(
                fs::read(g.join("functions/hid.touch/report_desc")).unwrap(),
                TOUCH_REPORT_DESC
            );
            assert_eq!(
                fs::read(g.join("functions/hid.keyboard/report_desc")).unwrap(),
                KEYBOARD_REPORT_DESC
            );
            for n in ["hid.touch", "hid.keyboard"] {
                assert_eq!(
                    fs::read_link(g.join("configs/c.1").join(n)).unwrap(),
                    g.join("functions").join(n)
                );
            }
            assert_eq!(f.linked("ecm.usb0"), eth);
            assert_eq!(f.linked("acm.gs0"), con);
            assert_eq!(g.join("functions/ecm.usb0").exists(), eth);
            assert_eq!(g.join("functions/acm.gs0").exists(), con);
            if eth {
                let (dev, host) = mac_pair();
                assert_eq!(f.read("functions/ecm.usb0/dev_addr"), dev);
                assert_eq!(f.read("functions/ecm.usb0/host_addr"), host);
            }
            // The ACM function has no attributes to set.
            if con {
                assert_eq!(
                    fs::read_dir(g.join("functions/acm.gs0")).unwrap().count(),
                    0
                );
            }
        }
    }

    #[test]
    fn missing_configfs_is_an_error() {
        let f = Fake::new("noconfigfs");
        let gone = f.0.join("nope");
        let e = configure(&gone, "fake.udc", "P", "s", Extra::default()).unwrap_err();
        assert!(e.to_string().contains("libcomposite"), "{e}");
    }

    #[test]
    fn other_gadget_holding_the_udc_is_refused() {
        let f = Fake::new("other");
        fs::create_dir_all(f.0.join("g0")).unwrap();
        fs::write(f.0.join("g0/UDC"), "fake.udc\n").unwrap();
        assert_eq!(other_gadget_on(&f.0, "fake.udc").as_deref(), Some("g0"));
        assert_eq!(other_gadget_on(&f.0, "other.udc"), None);
        let e = f.run("s", Extra::default()).unwrap_err().to_string();
        assert!(e.contains("Sipeed"), "{e}");
        // Nothing was written to the other gadget.
        assert_eq!(
            fs::read_to_string(f.0.join("g0/UDC")).unwrap(),
            "fake.udc\n"
        );
    }

    #[test]
    fn own_gadget_is_not_another_gadget() {
        let f = Fake::new("own");
        f.run("s", Extra::default()).unwrap();
        assert_eq!(other_gadget_on(&f.0, "fake.udc"), None);
    }

    #[test]
    fn rerun_over_a_bound_gadget_changes_nothing() {
        let f = Fake::new("idem");
        let e = ext(true, true);
        f.run("sn", e).unwrap();
        // A killed run leaves everything as it was, UDC included.
        let before = fs::metadata(f.g().join("UDC")).unwrap().modified().unwrap();
        std::thread::sleep(Duration::from_millis(20));
        f.run("sn", e).unwrap();
        assert_eq!(f.read("UDC"), "fake.udc");
        assert_eq!(
            fs::metadata(f.g().join("UDC")).unwrap().modified().unwrap(),
            before,
            "UDC must not be rewritten (that would re-enumerate)"
        );
        assert!(f.linked("ecm.usb0") && f.linked("acm.gs0"));
        assert!(f.linked("hid.touch") && f.linked("hid.keyboard"));
    }

    #[test]
    fn stale_tree_is_unbound_and_rebound_when_the_options_change() {
        let f = Fake::new("stale-opts");
        f.run("sn", ext(true, false)).unwrap();
        // Older run had ethernet only; now: console only.
        f.run("sn", ext(false, true)).unwrap();
        assert!(!f.linked("ecm.usb0"));
        assert!(f.linked("acm.gs0"));
        assert_eq!(
            f.read("configs/c.1/strings/0x409/configuration"),
            "touch + keyboard + console"
        );
        assert_eq!(f.read("UDC"), "fake.udc");
        // The function directory of the dropped option stays for reuse:
        // setup only unlinks (real configfs would allow rmdir once unlinked).
        assert!(f.g().join("functions/ecm.usb0").exists());
    }

    #[test]
    fn stale_acm_function_from_an_older_configuration_is_unlinked() {
        let f = Fake::new("stale-acm");
        f.run("sn", ext(false, true)).unwrap();
        f.run("sn", Extra::default()).unwrap();
        assert!(!f.linked("acm.gs0"));
        assert_eq!(
            f.read("configs/c.1/strings/0x409/configuration"),
            "touch + keyboard"
        );
        assert_eq!(f.read("UDC"), "fake.udc");
        // An acm.* function directory that was never linked is reused, not
        // recreated, when the console is wanted again.
        f.run("sn", ext(false, true)).unwrap();
        assert!(f.linked("acm.gs0"));
    }

    #[test]
    fn stale_acm_with_foreign_name_is_left_alone() {
        // An `acm.usb0` from some older configuration is not tracked by name;
        // documented here: only `acm.gs0` is managed.
        let f = Fake::new("stale-acm-name");
        f.run("sn", Extra::default()).unwrap();
        fs::create_dir_all(f.g().join("functions/acm.usb0")).unwrap();
        std::os::unix::fs::symlink(
            f.g().join("functions/acm.usb0"),
            f.g().join("configs/c.1/acm.usb0"),
        )
        .unwrap();
        f.run("sn", Extra::default()).unwrap();
        assert!(f.linked("acm.usb0"));
    }

    #[test]
    fn serial_change_rebinds() {
        let f = Fake::new("serial");
        f.run("old", Extra::default()).unwrap();
        f.run("new", Extra::default()).unwrap();
        assert_eq!(f.read("strings/0x409/serialnumber"), "new");
        assert_eq!(f.read("UDC"), "fake.udc");
    }

    #[test]
    fn stale_unbound_tree_is_bound() {
        let f = Fake::new("unbound");
        f.run("sn", Extra::default()).unwrap();
        unbind(&f.g()).unwrap();
        f.run("sn", Extra::default()).unwrap();
        assert_eq!(f.read("UDC"), "fake.udc");
    }

    #[test]
    fn old_descriptors_are_refreshed_through_unlink_and_relink() {
        let f = Fake::new("desc");
        f.run("sn", Extra::default()).unwrap();
        fs::write(f.g().join("functions/hid.touch/report_desc"), [1u8, 2, 3]).unwrap();
        fs::write(f.g().join("functions/hid.touch/report_length"), "9").unwrap();
        f.run("sn", Extra::default()).unwrap();
        assert_eq!(
            fs::read(f.g().join("functions/hid.touch/report_desc")).unwrap(),
            TOUCH_REPORT_DESC
        );
        assert_eq!(f.read("functions/hid.touch/report_length"), "5");
        assert!(f.linked("hid.touch"), "relinked");
        assert_eq!(f.read("UDC"), "fake.udc");
    }

    #[test]
    fn a_wrong_report_length_alone_triggers_a_rebuild() {
        let f = Fake::new("rlen");
        f.run("sn", Extra::default()).unwrap();
        for name in ["hid.touch", "hid.keyboard"] {
            assert!(hid_function_is_current(
                &f.g().join("functions").join(name),
                if name == "hid.touch" {
                    TOUCH_REPORT_DESC
                } else {
                    KEYBOARD_REPORT_DESC
                },
                if name == "hid.touch" {
                    TOUCH_REPORT_LEN
                } else {
                    KEYBOARD_REPORT_LEN
                }
            ));
        }
        fs::write(f.g().join("functions/hid.touch/report_length"), "9").unwrap();
        assert!(!hid_function_is_current(
            &f.g().join("functions/hid.touch"),
            TOUCH_REPORT_DESC,
            TOUCH_REPORT_LEN
        ));
        f.run("sn", Extra::default()).unwrap();
        assert_eq!(f.read("functions/hid.touch/report_length"), "5");
        assert!(f.linked("hid.touch"));
    }

    #[test]
    fn half_built_tree_is_completed() {
        let f = Fake::new("half");
        // Killed right after the directory and ids were written.
        fs::create_dir_all(f.g()).unwrap();
        fs::write(f.g().join("idVendor"), "0x1d6b").unwrap();
        f.run("sn", Extra::default())
            .expect("setup should finish a half-built gadget");
        assert!(f.linked("hid.touch") && f.linked("hid.keyboard"));
        assert_eq!(f.read("UDC"), "fake.udc");
    }

    #[test]
    fn incomplete_gadget_is_rebuilt() {
        for (extra, strings_only) in [(ext(false, false), true), (ext(true, true), false)] {
            let f = Fake::new(&format!("rebuild{strings_only}"));
            // Killed after the strings (plain dirs here; real configfs
            // would also have created the attribute files itself).
            fs::create_dir_all(f.g().join("strings/0x409")).unwrap();
            if !strings_only {
                fs::create_dir_all(f.g().join("functions/hid.touch")).unwrap();
                fs::create_dir_all(f.g().join("configs/c.1/strings/0x409")).unwrap();
            }
            f.run("sn", extra).unwrap();
            assert!(f.linked("hid.touch") && f.linked("hid.keyboard"));
            assert_eq!(f.linked("ecm.usb0"), extra.ethernet);
            assert_eq!(f.linked("acm.gs0"), extra.console);
            assert_eq!(f.read("UDC"), "fake.udc");
        }
    }

    #[test]
    fn failed_fresh_build_is_removed() {
        let f = Fake::new("failed");
        let g = f.g();
        // A plain file where the build needs the function's directory makes
        // it fail midway, after the strings and the config exist.
        fs::create_dir_all(g.join("functions")).unwrap();
        fs::write(g.join("functions/hid.touch"), "x").unwrap();
        assert!(build_or_clean(&g, "sn", "Prod", Extra::default()).is_err());
        assert!(!g.exists(), "partial gadget left behind");
    }
}
