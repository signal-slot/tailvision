// SPDX-License-Identifier: MIT
//! End to end on a real configfs and a real (emulated) USB link: the gadget
//! is built by `Gadget::setup` itself, bound to `dummy_udc.0`, and read back
//! on the same kernel's host side (`dummy_hcd`) with python-evdev.
//!
//! Opt-in only: `#[ignore]`, and it returns at once unless
//! `TAILVISION_GADGET_E2E=1`. It must run as root in a throwaway guest with
//! `dummy_hcd` built in and no other gadget, which is what
//! `tools/hid-gadget-qemu/e2e.sh` (through `run.sh`) provides. Never run it
//! on a board or a development host: it creates and removes
//! `/sys/kernel/config/usb_gadget/tailvision` and types into the console.
//!
//! Emulation only: `dummy_udc` stands in for the Pi's dwc2 and the SG2002's
//! controller, neither of which this exercises.
//!
//! Key codes are expected from hid-input's own usage -> KEY_* table
//! (`hid_keyboard[]`, copied below) and a US layout written from the HID
//! Usage Tables, never from `ascii_to_usage`: every printable ASCII
//! character plus tab and newline is typed once in one string and once per
//! character, and each must arrive as its KEY_* code and MSC_SCAN usage
//! with KEY_LEFTSHIFT exactly where US needs it.
//!
//! Prints `PASS:`/`FAIL:` per check and `INFO:` lines with what was observed
//! (run it with `--nocapture`); fails at the end if any check failed.

use super::*;
use crate::touch;
use serde_json::Value;
use std::io::{BufRead, BufReader};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};

const PRODUCT: &str = "TailVision E2E";
const DEVICE_NAME: &str = "Signal Slot Inc. TailVision E2E";
const VID: &str = "1d6b";
const PID: &str = "0104";
const UDC: &str = "dummy_udc.0";

// linux/input-event-codes.h
const EV_SYN: u16 = 0;
const EV_KEY: u16 = 1;
const EV_ABS: u16 = 3;
const EV_MSC: u16 = 4;
const MSC_SCAN: u16 = 4;
const ABS_X: u16 = 0;
const ABS_Y: u16 = 1;
const BTN_TOUCH: u16 = 330;
const BTN_TOOL_FINGER: u16 = 325;
const INPUT_PROP_DIRECT: u64 = 1;
const KEY_LEFTCTRL: u16 = 29;
const KEY_LEFTSHIFT: u16 = 42;
const KEY_LEFTALT: u16 = 56;
const KEY_LEFTMETA: u16 = 125;
/// HID usage page 0x0D (Digitizers), usage 0x42 (Tip Switch), as MSC_SCAN.
const SCAN_TIP_SWITCH: i64 = 0x000d_0042;

/// python-evdev reader. argv: vid pid name timeout [excluded sysfs paths].
/// Waits for the touch (has ABS_X) and keyboard (has KEY_A) input devices
/// with that id and name, prints one JSON line describing both, then one
/// JSON line per event `[dev, type, code, value]` (dev "t" or "k"), or
/// `["gone", dev]` when a device disappears. Exits when stdin closes.
const READER: &str = r#"
import json, os, select, sys, time
import evdev
from evdev import ecodes as e

vid, pid, name = int(sys.argv[1], 16), int(sys.argv[2], 16), sys.argv[3]
deadline = time.time() + float(sys.argv[4])
exclude = set(sys.argv[5:])

def sysfs(d):
    return os.path.realpath("/sys/class/input/%s/device" % os.path.basename(d.path))

def describe(d):
    caps = d.capabilities(absinfo=True)
    absinfo = {str(c): [a.value, a.min, a.max, a.fuzz, a.flat, a.resolution]
               for c, a in caps.get(e.EV_ABS, [])}
    drv = os.path.realpath(sysfs(d) + "/device/driver")
    return {"path": d.path, "name": d.name, "sysfs": sysfs(d),
            "vendor": d.info.vendor, "product": d.info.product, "bustype": d.info.bustype,
            "ev": sorted(caps.keys()), "abs": absinfo, "keys": sorted(caps.get(e.EV_KEY, [])),
            "props": sorted(d.input_props()), "driver": os.path.basename(drv)}

touch = kbd = None
while time.time() < deadline:
    touch = kbd = None
    for p in evdev.list_devices():
        try:
            d = evdev.InputDevice(p)
        except OSError:
            continue
        if (d.info.vendor, d.info.product, d.name) != (vid, pid, name) or sysfs(d) in exclude:
            d.close()
            continue
        caps = d.capabilities(absinfo=False)
        if e.ABS_X in caps.get(e.EV_ABS, []):
            touch = d
        elif e.KEY_A in caps.get(e.EV_KEY, []):
            kbd = d
        else:
            d.close()
    if touch and kbd:
        break
    time.sleep(0.1)
if not (touch and kbd):
    print(json.dumps({"error": "input devices not found (touch=%s keyboard=%s)" % (bool(touch), bool(kbd))}), flush=True)
    sys.exit(1)
print(json.dumps({"touch": describe(touch), "keyboard": describe(kbd)}), flush=True)

devs = {touch.fd: ("t", touch), kbd.fd: ("k", kbd)}
stdin = sys.stdin.fileno()
while True:
    r, _, _ = select.select(list(devs) + [stdin], [], [])
    if stdin in r and not os.read(stdin, 4096):
        break
    for fd in [f for f in r if f in devs]:
        tag, d = devs[fd]
        try:
            for ev in d.read():
                print(json.dumps([tag, ev.type, ev.code, ev.value]), flush=True)
        except OSError:
            print(json.dumps(["gone", tag]), flush=True)
            del devs[fd]
"#;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Line {
    Ev {
        dev: char,
        ty: u16,
        code: u16,
        value: i64,
    },
    Gone(char),
}

struct Reader {
    child: Child,
    stdin: Option<ChildStdin>,
    rx: Receiver<Value>,
    info: Value,
}

impl Reader {
    /// Starts the reader; waits for both input devices, skipping the ones
    /// whose sysfs paths are in `exclude` (devices of an earlier binding).
    fn start(exclude: &[String]) -> Result<Reader> {
        let mut child = Command::new("python3")
            .arg("-c")
            .arg(READER)
            .args([VID, PID, DEVICE_NAME, "30"])
            .args(exclude)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .context("spawn python3 (python-evdev reader)")?;
        let stdout = child.stdout.take().unwrap();
        let stdin = child.stdin.take();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(|l| l.ok()) {
                match serde_json::from_str::<Value>(&line) {
                    Ok(v) => {
                        if tx.send(v).is_err() {
                            break;
                        }
                    }
                    Err(_) => println!("INFO: reader: {line}"),
                }
            }
        });
        let info = rx
            .recv_timeout(Duration::from_secs(120))
            .map_err(|_| anyhow!("python-evdev reader said nothing"))?;
        if let Some(err) = info.get("error") {
            let _ = child.kill();
            bail!("python-evdev reader: {err}");
        }
        Ok(Reader {
            child,
            stdin,
            rx,
            info,
        })
    }

    fn sysfs(&self) -> Vec<String> {
        ["touch", "keyboard"]
            .iter()
            .map(|d| {
                self.info[d]["sysfs"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned()
            })
            .collect()
    }

    fn path(&self, dev: &str) -> String {
        self.info[dev]["path"]
            .as_str()
            .unwrap_or_default()
            .to_owned()
    }

    /// Reads lines until none came for `idle` (at most `max` in all).
    fn drain(&self, idle: Duration, max: Duration) -> Vec<Line> {
        let end = Instant::now() + max;
        let mut out = Vec::new();
        loop {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            match self.rx.recv_timeout(idle.min(left)) {
                Ok(v) => {
                    let a = v.as_array().cloned().unwrap_or_default();
                    let tag = a.first().and_then(Value::as_str).unwrap_or("?");
                    let num = |i: usize| a.get(i).and_then(Value::as_i64).unwrap_or(-1);
                    if tag == "gone" {
                        let d = a.get(1).and_then(Value::as_str).unwrap_or("?");
                        out.push(Line::Gone(d.chars().next().unwrap_or('?')));
                    } else {
                        out.push(Line::Ev {
                            dev: tag.chars().next().unwrap_or('?'),
                            ty: num(1) as u16,
                            code: num(2) as u16,
                            value: num(3),
                        });
                    }
                }
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        out
    }

    /// Events of an action, read until the device has been quiet a while.
    fn events(&self) -> Vec<Line> {
        self.drain(Duration::from_millis(700), Duration::from_secs(15))
    }

    /// Waits until both devices have been reported gone.
    fn wait_gone(&self) -> bool {
        let end = Instant::now() + Duration::from_secs(15);
        let (mut t, mut k) = (false, false);
        while !(t && k) && Instant::now() < end {
            for l in self.drain(Duration::from_millis(200), Duration::from_millis(500)) {
                match l {
                    Line::Gone('t') => t = true,
                    Line::Gone('k') => k = true,
                    _ => {}
                }
            }
        }
        t && k
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        drop(self.stdin.take());
        let end = Instant::now() + Duration::from_secs(2);
        while Instant::now() < end {
            if let Ok(Some(_)) = self.child.try_wait() {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The events of one device, split into SYN_REPORT frames (empty frames
/// dropped).
fn frames(lines: &[Line], want: char) -> Vec<Vec<(u16, u16, i64)>> {
    let mut out = Vec::new();
    let mut cur = Vec::new();
    for l in lines {
        if let Line::Ev {
            dev,
            ty,
            code,
            value,
        } = *l
            && dev == want
        {
            if ty == EV_SYN {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            } else {
                cur.push((ty, code, value));
            }
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Keyboard frames as sorted (code, value) key events; autorepeat (2) and
/// non-key events left out. Consecutive frames that only press (or only
/// release) are merged: the input core sizes its per-device event buffer
/// from the capabilities (keys count for 7 events, about 9 values in all),
/// so a report with four modifiers and a key (MSC_SCAN + KEY each, 10
/// values) reaches evdev with an extra SYN_REPORT in the middle.
fn key_frames(lines: &[Line]) -> Vec<Vec<(u16, i64)>> {
    let mut out: Vec<Vec<(u16, i64)>> = Vec::new();
    for f in frames(lines, 'k') {
        let k: Vec<(u16, i64)> = f
            .into_iter()
            .filter(|&(ty, _, v)| ty == EV_KEY && v != 2)
            .map(|(_, c, v)| (c, v))
            .collect();
        let Some(&(_, v)) = k.first() else {
            continue;
        };
        let same = |f: &[(u16, i64)]| f.iter().all(|e| e.1 == v);
        match out.last_mut() {
            Some(last) if same(&k) && same(last) => last.extend(k),
            _ => out.push(k),
        }
        out.last_mut().unwrap().sort();
    }
    out
}

/// Expected frames of one press and release of `key` with `mods` held.
fn press(mods: &[u16], key: u16) -> [Vec<(u16, i64)>; 2] {
    let mut down: Vec<(u16, i64)> = mods.iter().map(|&m| (m, 1)).collect();
    down.push((key, 1));
    down.sort();
    let up = down.iter().map(|&(c, _)| (c, 0)).collect();
    [down, up]
}

/// `hid_keyboard[]` of linux `drivers/hid/hid-input.c` (v6.12.122, the
/// harness kernel), usages 0x00..=0x3F, copied verbatim: the evdev KEY_*
/// code hid-input gives a usage of the keyboard page (0x07). 0 = none.
const HID_KEYBOARD_00_3F: [u16; 64] = [
    0, 0, 0, 0, 30, 48, 46, 32, 18, 33, 34, 35, 23, 36, 37, 38, //
    50, 49, 24, 25, 16, 19, 31, 20, 22, 47, 17, 45, 21, 44, 2, 3, //
    4, 5, 6, 7, 8, 9, 10, 11, 28, 1, 14, 15, 57, 12, 13, 26, //
    27, 43, 43, 39, 40, 41, 51, 52, 53, 58, 59, 60, 61, 62, 63, 64, //
];
/// The same table, usages 0xE0..=0xE7 (LeftControl .. Right GUI).
const HID_KEYBOARD_E0_E7: [u16; 8] = [29, 42, 56, 125, 97, 54, 100, 126];
/// HID usage of Keyboard LeftShift.
const USAGE_LEFTSHIFT: u8 = 0xE1;

/// The evdev KEY_* code of a keyboard-page usage, as hid-input maps it.
fn hid_keyboard(usage: u8) -> Option<u16> {
    let k = match usage {
        0x00..=0x3F => HID_KEYBOARD_00_3F[usage as usize],
        0xE0..=0xE7 => HID_KEYBOARD_E0_E7[(usage - 0xE0) as usize],
        _ => 0,
    };
    (k != 0).then_some(k)
}

/// US layout, written out from the HID Usage Tables (keyboard page 0x07)
/// and independently of `ascii_to_usage`: the usage of a character and
/// whether shift is held. Non-US `#~` (0x32) is not part of the US layout.
fn us_usage(c: char) -> Option<(u8, bool)> {
    // (usage, without shift, with shift)
    const KEYS: [(u8, char, char); 21] = [
        (0x1E, '1', '!'),
        (0x1F, '2', '@'),
        (0x20, '3', '#'),
        (0x21, '4', '$'),
        (0x22, '5', '%'),
        (0x23, '6', '^'),
        (0x24, '7', '&'),
        (0x25, '8', '*'),
        (0x26, '9', '('),
        (0x27, '0', ')'),
        (0x2D, '-', '_'),
        (0x2E, '=', '+'),
        (0x2F, '[', '{'),
        (0x30, ']', '}'),
        (0x31, '\\', '|'),
        (0x33, ';', ':'),
        (0x34, '\'', '"'),
        (0x35, '`', '~'),
        (0x36, ',', '<'),
        (0x37, '.', '>'),
        (0x38, '/', '?'),
    ];
    match c {
        'a'..='z' => Some((0x04 + (c as u8 - b'a'), false)),
        'A'..='Z' => Some((0x04 + (c as u8 - b'A'), true)),
        '\n' => Some((0x28, false)), // Keyboard Return (ENTER)
        '\t' => Some((0x2B, false)), // Keyboard Tab
        ' ' => Some((0x2C, false)),  // Keyboard Spacebar
        _ => KEYS.iter().find_map(|&(u, p, s)| {
            (c == p)
                .then_some((u, false))
                .or((c == s).then_some((u, true)))
        }),
    }
}

/// The evdev KEY_* code of a character on a US layout and whether shift is
/// held: `us_usage` through hid-input's `hid_keyboard[]`.
fn us_key(c: char) -> Option<(u16, bool)> {
    us_usage(c).and_then(|(u, shift)| Some((hid_keyboard(u)?, shift)))
}

/// MSC_SCAN value hid-input reports for a keyboard-page usage.
fn scan(usage: u8) -> i64 {
    0x0007_0000 | usage as i64
}

/// Keyboard frames as sorted (MSC_SCAN, code, value) per EV_KEY event, the
/// scan code being the MSC_SCAN that came right before the key event in its
/// frame (-1 if none). Autorepeat (value 2) is kept. Consecutive frames
/// that only press (or only release) are merged, as in `key_frames`.
fn scanned_key_frames(lines: &[Line]) -> Vec<Vec<(i64, u16, i64)>> {
    let mut out: Vec<Vec<(i64, u16, i64)>> = Vec::new();
    for f in frames(lines, 'k') {
        let mut k = Vec::new();
        let mut last_scan = -1;
        for (ty, code, v) in f {
            match (ty, code) {
                (EV_MSC, MSC_SCAN) => last_scan = v,
                (EV_KEY, _) => {
                    k.push((last_scan, code, v));
                    last_scan = -1;
                }
                _ => {}
            }
        }
        let Some(&(_, _, v)) = k.first() else {
            continue;
        };
        let same = |f: &[(i64, u16, i64)]| f.iter().all(|e| e.2 == v && v != 2);
        match out.last_mut() {
            Some(last) if same(&k) && same(last) => last.extend(k),
            _ => out.push(k),
        }
        out.last_mut().unwrap().sort();
    }
    out
}

/// Expected scanned frames of one character typed on a US layout: the key
/// (and LeftShift where US needs it) pressed, then all released.
fn press_scanned(usage: u8, shift: bool) -> Option<Vec<Vec<(i64, u16, i64)>>> {
    let mut down = vec![(scan(usage), hid_keyboard(usage)?, 1)];
    if shift {
        down.push((scan(USAGE_LEFTSHIFT), hid_keyboard(USAGE_LEFTSHIFT)?, 1));
    }
    down.sort();
    let up = down.iter().map(|&(s, c, _)| (s, c, 0)).collect();
    Some(vec![down, up])
}

struct Checks {
    fails: Vec<String>,
}

impl Checks {
    fn check(&mut self, what: &str, ok: bool, detail: impl std::fmt::Display) -> bool {
        println!("{}: {what} ({detail})", if ok { "PASS" } else { "FAIL" });
        if !ok {
            self.fails.push(what.to_owned());
        }
        ok
    }
}

/// Follows ABS_X/ABS_Y through the frames from `start`; returns, per frame,
/// the position after it and the BTN_TOUCH value it carried (if any) and
/// whether MSC_SCAN of the tip switch came before BTN_TOUCH.
fn track(start: (i64, i64), fr: &[Vec<(u16, u16, i64)>]) -> Vec<((i64, i64), Option<i64>, bool)> {
    let mut pos = start;
    fr.iter()
        .map(|f| {
            let mut btn = None;
            let mut scan_first = false;
            let mut scan = false;
            for &(ty, code, v) in f {
                match (ty, code) {
                    (EV_ABS, ABS_X) => pos.0 = v,
                    (EV_ABS, ABS_Y) => pos.1 = v,
                    (EV_MSC, MSC_SCAN) if v == SCAN_TIP_SWITCH => scan = true,
                    (EV_KEY, BTN_TOUCH) => {
                        btn = Some(v);
                        scan_first = scan;
                    }
                    _ => {}
                }
            }
            (pos, btn, scan_first)
        })
        .collect()
}

struct Rig {
    c: Checks,
    /// Last known position of the touch device (evdev only reports changes).
    pos: (i64, i64),
}

impl Rig {
    fn tap_check(
        &mut self,
        g: &Gadget,
        r: &Reader,
        label: &str,
        sent: (u16, u16),
        want: (i64, i64),
    ) {
        let res = g.tap(sent.0, sent.1, Duration::from_millis(50));
        let lines = r.events();
        let fr = frames(&lines, 't');
        let tr = track(self.pos, &fr);
        let btns: Vec<i64> = tr.iter().filter_map(|t| t.1).collect();
        let down = tr.iter().find(|t| t.1 == Some(1));
        let up = tr.iter().find(|t| t.1 == Some(0));
        println!(
            "INFO: tap {label}: sent {sent:?}, frames {fr:?}, down at {:?}, up at {:?}",
            down.map(|t| t.0),
            up.map(|t| t.0)
        );
        self.c.check(
            &format!("tap {label}: sent {sent:?} -> ABS_X,ABS_Y {want:?} with BTN_TOUCH 1 then 0"),
            res.is_ok()
                && btns == [1, 0]
                && down.is_some_and(|t| t.0 == want && t.2)
                && up.is_some_and(|t| t.0 == want && t.2),
            format!(
                "write {:?}, BTN_TOUCH {btns:?}, down {:?}, up {:?}, MSC_SCAN 0xd0042 before BTN_TOUCH {:?}",
                res.as_ref().err(),
                down.map(|t| t.0),
                up.map(|t| t.0),
                down.map(|t| t.2)
            ),
        );
        if let Some(t) = tr.last() {
            self.pos = t.0;
        }
    }

    /// A tap and a key press both arrive: the gadget still works.
    fn still_works(&mut self, g: &Gadget, r: &Reader, label: &str) {
        let p = touch::to_digitizer(0.3, 0.7);
        self.tap_check(g, r, &format!("after {label}"), p, (p.0 as i64, p.1 as i64));
        let res = g.key(0, key_name_to_usage("enter").unwrap().1);
        let got = key_frames(&r.events());
        let want = press(&[], 28).to_vec();
        self.c.check(
            &format!("key enter after {label}: KEY_ENTER 1 then 0"),
            res.is_ok() && got == want,
            format!("{got:?}"),
        );
    }
}

fn configfs_gadget() -> PathBuf {
    Path::new(CONFIGFS).join(GADGET)
}

fn read_trim(p: impl AsRef<Path>) -> String {
    fs::read_to_string(p)
        .map(|s| s.trim().to_owned())
        .unwrap_or_default()
}

/// Host side of dummy_hcd: (serial, product) of the enumerated gadget.
fn host_usb_device() -> Option<(String, String)> {
    fs::read_dir("/sys/bus/usb/devices")
        .ok()?
        .flatten()
        .map(|e| e.path())
        .find(|p| read_trim(p.join("idVendor")) == VID && read_trim(p.join("idProduct")) == PID)
        .map(|p| (read_trim(p.join("serial")), read_trim(p.join("product"))))
}

/// Polls `f` for up to 10 s.
fn wait_for(mut f: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        if f() {
            return true;
        }
        if Instant::now() > end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Host-side CDC ACM tty and CDC ECM network interface of the gadget.
fn host_acm() -> bool {
    fs::read_dir("/sys/class/tty").is_ok_and(|rd| {
        rd.flatten()
            .any(|e| e.file_name().to_string_lossy().starts_with("ttyACM"))
    })
}
fn host_ecm() -> bool {
    fs::read_dir("/sys/class/net").is_ok_and(|rd| {
        rd.flatten().any(|e| {
            fs::canonicalize(e.path().join("device/driver"))
                .ok()
                .and_then(|p| p.file_name().map(|n| n == "cdc_ether"))
                .unwrap_or(false)
        })
    })
}
fn hidg_nodes() -> Vec<String> {
    fs::read_dir("/dev")
        .map(|rd| {
            rd.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| n.starts_with("hidg"))
                .collect()
        })
        .unwrap_or_default()
}

/// A descriptor an older build might have left: the touch descriptor with
/// X/Y logical max 4095 instead of 32767.
fn old_touch_desc() -> Vec<u8> {
    let mut d = TOUCH_REPORT_DESC.to_vec();
    let i = d
        .windows(3)
        .position(|w| w == [0x26, 0xFF, 0x7F])
        .expect("logical max item");
    d[i + 2] = 0x0F;
    d
}

#[test]
#[ignore = "end to end on real configfs + dummy_udc: TAILVISION_GADGET_E2E=1 in the qemu guest (tools/hid-gadget-qemu/e2e.sh)"]
fn gadget_end_to_end_on_dummy_udc() {
    if std::env::var("TAILVISION_GADGET_E2E").as_deref() != Ok("1") {
        eprintln!("skipped: set TAILVISION_GADGET_E2E=1 (root, dummy_hcd guest only)");
        return;
    }
    let mut rig = Rig {
        c: Checks { fails: Vec::new() },
        pos: (0, 0),
    };
    let c = &mut rig.c;

    // ------------------------------------------------------------ preconditions
    let udcs: Vec<String> = fs::read_dir("/sys/class/udc")
        .map(|rd| {
            rd.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    assert_eq!(udcs, [UDC], "needs exactly {UDC} (the qemu harness guest)");
    let others: Vec<_> = fs::read_dir(CONFIGFS)
        .expect("configfs usb_gadget")
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert!(others.is_empty(), "other gadgets present: {others:?}");
    println!("INFO: kernel {}", read_trim("/proc/sys/kernel/osrelease"));

    // -------------------------------------------------------- setup and bind
    let extra0 = Extra::default();
    let g = match Gadget::setup(PRODUCT, "e2e-0001", extra0) {
        Ok(Some(g)) => g,
        r => panic!("Gadget::setup: {:?}", r.map(|o| o.is_some())),
    };
    let gdir = configfs_gadget();
    c.check(
        "setup: configfs tree built and bound",
        read_trim(gdir.join("UDC")) == UDC && is_complete(&gdir),
        format!(
            "UDC={:?}, touch={}, keyboard={}",
            read_trim(gdir.join("UDC")),
            g.touch.display(),
            g.keyboard.display()
        ),
    );
    c.check(
        "setup: report descriptors accepted by f_hid",
        fs::read(gdir.join("functions/hid.touch/report_desc"))
            .ok()
            .as_deref()
            == Some(TOUCH_REPORT_DESC)
            && fs::read(gdir.join("functions/hid.keyboard/report_desc"))
                .ok()
                .as_deref()
                == Some(KEYBOARD_REPORT_DESC),
        "read back from configfs",
    );
    let r = Reader::start(&[]).expect("input devices on the host side");
    let t = &r.info["touch"];
    let k = &r.info["keyboard"];
    println!("INFO: touch device {t}");
    println!(
        "INFO: keyboard device {} {} driver {} ev {} props {} keys {} codes",
        k["path"],
        k["name"],
        k["driver"],
        k["ev"],
        k["props"],
        k["keys"].as_array().map_or(0, Vec::len)
    );
    c.check(
        "host side: device name, VID:PID, driver",
        t["name"] == DEVICE_NAME
            && t["vendor"] == 0x1d6b
            && t["product"] == 0x0104
            && k["name"] == DEVICE_NAME,
        format!(
            "{} {:04x}:{:04x} touch driver {} keyboard driver {}",
            t["name"],
            t["vendor"].as_i64().unwrap_or(-1),
            t["product"].as_i64().unwrap_or(-1),
            t["driver"],
            k["driver"]
        ),
    );
    for (code, axis) in [(ABS_X, "ABS_X"), (ABS_Y, "ABS_Y")] {
        let a = &t["abs"][code.to_string()];
        c.check(
            &format!("touch {axis} range min 0 max {TOUCH_MAX}"),
            a[1] == 0 && a[2] == TOUCH_MAX,
            format!("value,min,max,fuzz,flat,resolution = {a}"),
        );
    }
    let keys: Vec<u64> = t["keys"]
        .as_array()
        .map(|v| v.iter().filter_map(Value::as_u64).collect())
        .unwrap_or_default();
    let props: Vec<u64> = t["props"]
        .as_array()
        .map(|v| v.iter().filter_map(Value::as_u64).collect())
        .unwrap_or_default();
    c.check(
        "touch is a touchscreen: BTN_TOUCH, and INPUT_PROP_DIRECT or no BTN_TOOL_FINGER",
        keys.contains(&(BTN_TOUCH as u64))
            && (props.contains(&INPUT_PROP_DIRECT) || !keys.contains(&(BTN_TOOL_FINGER as u64))),
        format!("EV_KEY {keys:?}, props {props:?}"),
    );
    c.check(
        "keyboard has the four left modifiers and KEY_A..KEY_Z",
        [
            KEY_LEFTCTRL,
            KEY_LEFTSHIFT,
            KEY_LEFTALT,
            KEY_LEFTMETA,
            30,
            44,
        ]
        .iter()
        .all(|code| {
            k["keys"]
                .as_array()
                .is_some_and(|v| v.contains(&(*code).into()))
        }),
        format!("{} key codes", k["keys"].as_array().map_or(0, Vec::len)),
    );
    rig.pos = (
        t["abs"][ABS_X.to_string()][0].as_i64().unwrap_or(0),
        t["abs"][ABS_Y.to_string()][0].as_i64().unwrap_or(0),
    );

    // ------------------------------------------------------------------ taps
    let d = |p: (u16, u16)| (p.0 as i64, p.1 as i64);
    for (label, u, v) in [
        ("centre to_digitizer(0.5,0.5)", 0.5, 0.5),
        ("max to_digitizer(1,1)", 1.0, 1.0),
        ("min to_digitizer(0,0)", 0.0, 0.0),
        ("clamped to_digitizer(-0.5,1.5)", -0.5, 1.5),
        ("to_digitizer(0.25,0.75)", 0.25, 0.75),
    ] {
        let p = touch::to_digitizer(u, v);
        rig.tap_check(&g, &r, label, p, d(p));
    }
    // Above the logical maximum: touch_report clamps to TOUCH_MAX.
    rig.tap_check(
        &g,
        &r,
        "raw (40000,65535) clamped",
        (40000, 65535),
        (32767, 32767),
    );
    rig.tap_check(&g, &r, "raw (1,2)", (1, 2), (1, 2));

    // ----------------------------------------------------------------- swipe
    let from = touch::to_digitizer(0.1, 0.2);
    let to = touch::to_digitizer(0.9, 0.6);
    let dur = Duration::from_millis(200);
    let steps = (dur.as_millis() / 16).clamp(4, 120) as usize;
    let res = g.swipe(from, to, dur);
    let fr = frames(&r.events(), 't');
    let tr = track(rig.pos, &fr);
    let btns: Vec<(usize, i64)> = tr
        .iter()
        .enumerate()
        .filter_map(|(i, t)| t.1.map(|b| (i, b)))
        .collect();
    println!(
        "INFO: swipe {from:?} -> {to:?} over {dur:?}: positions {:?}",
        tr.iter().map(|t| (t.0, t.1)).collect::<Vec<_>>()
    );
    let ok_btn = btns.len() == 2 && btns[0] == (0, 1) && btns[1] == (tr.len() - 1, 0);
    rig.c.check(
        "swipe: BTN_TOUCH 1 at the start point, 0 once at the end",
        res.is_ok() && ok_btn && tr.first().is_some_and(|t| t.0 == d(from) && t.2),
        format!("write {:?}, BTN_TOUCH frames {btns:?}", res.as_ref().err()),
    );
    let moves: Vec<(i64, i64)> = tr.iter().filter(|t| t.1.is_none()).map(|t| t.0).collect();
    let monotonic = moves.windows(2).all(|w| w[1].0 > w[0].0 && w[1].1 > w[0].1)
        && moves
            .first()
            .is_some_and(|m| m.0 > d(from).0 && m.1 > d(from).1);
    rig.c.check(
        &format!("swipe: {steps} intermediate positions, strictly increasing on both axes"),
        moves.len() == steps && monotonic,
        format!("{} moves: {moves:?}", moves.len()),
    );
    rig.c.check(
        "swipe: ends at the end point, then BTN_TOUCH 0 there",
        moves.last() == Some(&d(to)) && tr.last().is_some_and(|t| t.0 == d(to) && t.1 == Some(0)),
        format!(
            "last move {:?}, up at {:?}",
            moves.last(),
            tr.last().map(|t| t.0)
        ),
    );
    if let Some(t) = tr.last() {
        rig.pos = t.0;
    }

    // ------------------------------------------------------------- type_text
    let text: String = (' '..='~').chain(['\t', '\n']).collect();
    let res = g.type_text(&text);
    let got = key_frames(&r.events());
    let mut want = Vec::new();
    for ch in text.chars() {
        let (key, shift) = us_key(ch).expect("US layout");
        let mods: &[u16] = if shift { &[KEY_LEFTSHIFT] } else { &[] };
        want.extend(press(mods, key));
    }
    let first_bad = got.iter().zip(&want).position(|(a, b)| a != b);
    let shifted = text.chars().filter(|&ch| us_key(ch).unwrap().1).count();
    rig.c.check(
        &format!(
            "type_text: all {} printable ASCII + tab + newline -> KEY_* codes, KEY_LEFTSHIFT around the {shifted} shifted",
            text.len() - 2
        ),
        res.as_ref().ok() == Some(&text.len()) && got == want,
        format!(
            "typed {:?}, {} frames (want {}), first mismatch {:?}",
            res.as_ref().ok(),
            got.len(),
            want.len(),
            first_bad.map(|i| (i, got.get(i), want.get(i)))
        ),
    );
    println!("INFO: type_text frames {got:?}");

    // ------------------------------------- type_text, one character at a time
    // Every printable ASCII character plus tab and newline, each typed by
    // its own type_text call and read back on its own: the KEY_* code and
    // the MSC_SCAN usage from hid-input's hid_keyboard[] (US layout),
    // KEY_LEFTSHIFT pressed with it exactly where US needs shift, both
    // released in the next report, no autorepeat and nothing else.
    let shift_code = hid_keyboard(USAGE_LEFTSHIFT);
    rig.c.check(
        "hid_keyboard[0xE1] (LeftShift) is KEY_LEFTSHIFT",
        shift_code == Some(KEY_LEFTSHIFT),
        format!("{shift_code:?}"),
    );
    let (mut ok_chars, mut shifted) = (0, 0);
    let chars: Vec<char> = (' '..='~').chain(['\t', '\n']).collect();
    for &ch in &chars {
        let (usage, shift) = us_usage(ch).expect("US layout covers printable ASCII");
        let want = press_scanned(usage, shift).expect("hid_keyboard[] maps the usage");
        let res = g.type_text(&ch.to_string());
        let got = scanned_key_frames(&r.drain(Duration::from_millis(250), Duration::from_secs(5)));
        let ok = rig.c.check(
            &format!(
                "type_text {ch:?}: usage {usage:#04x} -> KEY {}{}, pressed and released",
                want[0].iter().find(|e| e.0 == scan(usage)).unwrap().1,
                if shift { " with KEY_LEFTSHIFT" } else { "" }
            ),
            res.as_ref().ok() == Some(&1) && got == want,
            format!(
                "typed {:?}, (MSC_SCAN, code, value) frames {got:?}",
                res.as_ref().map_err(|e| format!("{e:#}"))
            ),
        );
        ok_chars += ok as usize;
        shifted += shift as usize;
    }
    rig.c.check(
        &format!(
            "type_text per character: {ok_chars}/{} correct ({} printable ASCII + tab + newline, {shifted} with shift)",
            chars.len(),
            chars.len() - 2
        ),
        ok_chars == chars.len() && chars.len() == 97,
        "KEY_* and MSC_SCAN from hid-input.c hid_keyboard[], not from ascii_to_usage",
    );

    // ------------------------------------------------------------- named keys
    for (name, code) in [
        ("enter", 28),
        ("esc", 1),
        ("tab", 15),
        ("backspace", 14),
        ("space", 57),
        ("up", 103),
        ("down", 108),
        ("left", 105),
        ("right", 106),
        ("home", 102),
        ("end", 107),
        ("pageup", 104),
        ("pagedown", 109),
        ("insert", 110),
        ("delete", 111),
        ("f1", 59),
        ("f12", 88),
    ] {
        let (m, u) = key_name_to_usage(name).unwrap();
        let res = g.key(m, u);
        let got = key_frames(&r.events());
        rig.c.check(
            &format!("key \"{name}\" -> code {code} down then up"),
            res.is_ok() && got == press(&[], code).to_vec(),
            format!("{got:?}"),
        );
    }
    for (mods, name, want_mods, code) in [
        ("ctrl+shift", "c", &[KEY_LEFTCTRL, KEY_LEFTSHIFT][..], 46),
        ("alt", "tab", &[KEY_LEFTALT][..], 15),
        ("gui", "r", &[KEY_LEFTMETA][..], 19),
        (
            "ctrl+alt+shift+gui",
            "f5",
            &[KEY_LEFTCTRL, KEY_LEFTSHIFT, KEY_LEFTALT, KEY_LEFTMETA][..],
            63,
        ),
    ] {
        let m = parse_modifiers(mods).unwrap();
        let (m2, u) = key_name_to_usage(name).unwrap();
        let res = g.key(m | m2, u);
        let lines = r.events();
        println!(
            "INFO: key {mods}+{name}: evdev frames as delivered {:?}",
            frames(&lines, 'k')
        );
        let got = key_frames(&lines);
        rig.c.check(
            &format!("key {mods}+{name} -> modifiers {want_mods:?} + code {code}"),
            res.is_ok() && got == press(want_mods, code).to_vec(),
            format!("modifier byte {:#04x}, {got:?}", m | m2),
        );
    }

    // ------------------------------------------- rebuild: same options again
    let in1 = r.sysfs();
    let g2 = Gadget::setup(PRODUCT, "e2e-0001", extra0);
    let same = matches!(&g2, Ok(Some(n)) if n.touch == g.touch && n.keyboard == g.keyboard);
    let g = g2.ok().flatten().expect("setup again");
    rig.c.check(
        "rebuild, same options: still bound, same /dev/hidg nodes, no re-enumeration",
        same && read_trim(gdir.join("UDC")) == UDC
            && in1.iter().all(|p| Path::new(p).exists())
            && Path::new(&r.path("touch")).exists(),
        format!("input devices {in1:?}"),
    );
    // The reader opened before still gets the events: nothing re-enumerated.
    rig.still_works(&g, &r, "setup with the same options");

    // -------------------------------------- rebuild: ethernet + console on
    let both = Extra {
        ethernet: true,
        console: true,
    };
    let g3 = Gadget::setup(PRODUCT, "e2e-0001", both);
    rig.c.check(
        "rebuild, ethernet+console on: setup succeeds and rebinds",
        matches!(g3, Ok(Some(_))) && read_trim(gdir.join("UDC")) == UDC,
        format!(
            "{:?}",
            g3.as_ref()
                .map(|o| o.is_some())
                .map_err(|e| format!("{e:#}"))
        ),
    );
    let gone = r.wait_gone();
    drop(r);
    rig.c.check(
        "rebuild, ethernet+console on: old input devices went away (re-enumerated)",
        gone,
        "python-evdev saw ENODEV on both",
    );
    let g = g3.ok().flatten().expect("setup with ethernet+console");
    let links = |n: &str| gdir.join("configs/c.1").join(n).symlink_metadata().is_ok();
    rig.c.check(
        "rebuild, ethernet+console on: ecm.usb0 and acm.gs0 linked, configuration named",
        links("ecm.usb0")
            && links("acm.gs0")
            && read_trim(gdir.join("configs/c.1/strings/0x409/configuration"))
                == "touch + keyboard + ethernet + console",
        read_trim(gdir.join("configs/c.1/strings/0x409/configuration")),
    );
    let acm = wait_for(host_acm);
    let ecm = wait_for(host_ecm);
    let gs0 = wait_for(|| Path::new("/dev/ttyGS0").exists());
    rig.c.check(
        "rebuild, ethernet+console on: host has ttyACM* and a cdc_ether interface, gadget has /dev/ttyGS0",
        acm && ecm && gs0,
        format!("ttyACM {acm}, cdc_ether {ecm}, ttyGS0 {gs0}"),
    );
    let r = Reader::start(&in1).expect("input devices after rebind");
    rig.pos = (
        r.info["touch"]["abs"][ABS_X.to_string()][0]
            .as_i64()
            .unwrap_or(0),
        r.info["touch"]["abs"][ABS_Y.to_string()][0]
            .as_i64()
            .unwrap_or(0),
    );
    rig.still_works(&g, &r, "ethernet+console on");

    // ------------------------------------- rebuild: ethernet + console off
    let in2 = r.sysfs();
    let g4 = Gadget::setup(PRODUCT, "e2e-0001", extra0);
    rig.c.check(
        "rebuild, ethernet+console off: setup succeeds and rebinds",
        matches!(g4, Ok(Some(_))) && read_trim(gdir.join("UDC")) == UDC,
        format!(
            "{:?}",
            g4.as_ref()
                .map(|o| o.is_some())
                .map_err(|e| format!("{e:#}"))
        ),
    );
    let gone = r.wait_gone();
    drop(r);
    let g = g4.ok().flatten().expect("setup with options off");
    let acm_gone = wait_for(|| !host_acm());
    let ecm_gone = wait_for(|| !host_ecm());
    rig.c.check(
        "rebuild, ethernet+console off: links removed, ttyACM and cdc_ether gone, re-enumerated",
        gone && !links("ecm.usb0")
            && !links("acm.gs0")
            && acm_gone
            && ecm_gone
            && read_trim(gdir.join("configs/c.1/strings/0x409/configuration"))
                == "touch + keyboard",
        format!("old devices gone {gone}, ttyACM gone {acm_gone}, cdc_ether gone {ecm_gone}"),
    );
    let r = Reader::start(&[in1.clone(), in2].concat()).expect("input devices after rebind");
    rig.pos = (
        r.info["touch"]["abs"][ABS_X.to_string()][0]
            .as_i64()
            .unwrap_or(0),
        r.info["touch"]["abs"][ABS_Y.to_string()][0]
            .as_i64()
            .unwrap_or(0),
    );
    rig.still_works(&g, &r, "ethernet+console off");

    // ------------------------------------------- rebuild: changed serial
    let in3 = r.sysfs();
    let before = host_usb_device();
    let g5 = Gadget::setup(PRODUCT, "e2e-0002", extra0);
    let gone = r.wait_gone();
    drop(r);
    let after = wait_for(|| host_usb_device().is_some_and(|d| d.0 == "e2e-0002"));
    rig.c.check(
        "rebuild, serial changed: rebound, host reads the new serial",
        matches!(g5, Ok(Some(_)))
            && gone
            && after
            && read_trim(gdir.join("strings/0x409/serialnumber")) == "e2e-0002",
        format!("host before {before:?}, after {:?}", host_usb_device()),
    );
    let g = g5.ok().flatten().expect("setup with a new serial");
    let mut seen = [in1.clone(), in3].concat();
    let r = Reader::start(&seen).expect("input devices after the serial change");
    rig.pos = (
        r.info["touch"]["abs"][ABS_X.to_string()][0]
            .as_i64()
            .unwrap_or(0),
        r.info["touch"]["abs"][ABS_Y.to_string()][0]
            .as_i64()
            .unwrap_or(0),
    );
    rig.still_works(&g, &r, "serial change");

    // ------------------------------- rebuild: stale descriptor is refreshed
    // What an older build would have left: the gadget bound with another
    // touch descriptor (f_hid refuses report_desc writes while linked).
    let tf = gdir.join("functions/hid.touch");
    let tl = gdir.join("configs/c.1/hid.touch");
    seen.extend(r.sysfs());
    unbind(&gdir).unwrap();
    let gone_prev = r.wait_gone();
    drop(r);
    fs::remove_file(&tl).unwrap();
    // While linked, f_hid refuses the write: the real-configfs rule that
    // configure's unlink/relink exists for.
    write(tf.join("report_desc"), old_touch_desc()).unwrap();
    std::os::unix::fs::symlink(&tf, &tl).unwrap();
    let busy = write(tf.join("report_desc"), TOUCH_REPORT_DESC);
    println!("INFO: report_desc write while linked: {busy:?}");
    write(gdir.join("UDC"), UDC).unwrap();
    let r_old = Reader::start(&seen);
    let old_max = r_old
        .as_ref()
        .ok()
        .and_then(|r| r.info["touch"]["abs"][ABS_X.to_string()][2].as_i64());
    if let Ok(ro) = &r_old {
        seen.extend(ro.sysfs());
    }
    let g6 = Gadget::setup(PRODUCT, "e2e-0002", extra0);
    let gone_old = r_old.as_ref().map(|ro| ro.wait_gone()).unwrap_or(false);
    drop(r_old);
    let r = Reader::start(&seen).expect("input devices after the descriptor refresh");
    let max = r.info["touch"]["abs"][ABS_X.to_string()][2].as_i64();
    rig.c.check(
        "rebuild, stale descriptor: setup rewrites it (unbind, unlink, write, relink, bind)",
        matches!(g6, Ok(Some(_)))
            && gone_prev
            && busy.is_err()
            && gone_old
            && old_max == Some(4095)
            && max == Some(TOUCH_MAX as i64)
            && fs::read(tf.join("report_desc")).ok().as_deref() == Some(TOUCH_REPORT_DESC),
        format!(
            "report_desc write while linked refused: {}, ABS_X max with the old descriptor {old_max:?}, after setup {max:?}",
            busy.is_err()
        ),
    );
    let g = g6.ok().flatten().expect("setup over a stale descriptor");
    rig.pos = (
        r.info["touch"]["abs"][ABS_X.to_string()][0]
            .as_i64()
            .unwrap_or(0),
        r.info["touch"]["abs"][ABS_Y.to_string()][0]
            .as_i64()
            .unwrap_or(0),
    );
    rig.still_works(&g, &r, "descriptor refresh");
    seen.extend(r.sysfs());

    // -------------------------------------------------------------- teardown
    let ub = unbind(&gdir);
    let gone = r.wait_gone();
    drop(r);
    let td = teardown(&gdir);
    let left: Vec<_> = fs::read_dir(CONFIGFS)
        .map(|rd| rd.flatten().map(|e| e.file_name()).collect())
        .unwrap_or_default();
    let nodes_gone = wait_for(|| hidg_nodes().is_empty());
    rig.c.check(
        "teardown: unbind + teardown leave no gadget in configfs, input devices and /dev/hidg* gone",
        ub.is_ok() && td.is_ok() && !gdir.exists() && left.is_empty() && gone && nodes_gone,
        format!(
            "unbind {:?}, teardown {:?}, configfs left {left:?}, /dev/hidg* {:?}, UDC state {:?}",
            ub.as_ref().err(),
            td.as_ref().err().map(|e| format!("{e:#}")),
            hidg_nodes(),
            read_trim(format!("/sys/class/udc/{UDC}/state"))
        ),
    );

    // --------------------------- fresh build after teardown, then teardown
    let g7 = Gadget::setup(PRODUCT, "e2e-0003", both);
    let ok7 = matches!(g7, Ok(Some(_)));
    let r = Reader::start(&seen);
    let fresh_ok = ok7 && r.is_ok();
    if let (Ok(Some(g)), Ok(r)) = (&g7, &r) {
        rig.pos = (
            r.info["touch"]["abs"][ABS_X.to_string()][0]
                .as_i64()
                .unwrap_or(0),
            r.info["touch"]["abs"][ABS_Y.to_string()][0]
                .as_i64()
                .unwrap_or(0),
        );
        rig.still_works(g, r, "fresh build after teardown");
    }
    rig.c.check(
        "fresh build after teardown (ethernet+console): built, bound, enumerated",
        fresh_ok,
        format!(
            "{:?}",
            g7.as_ref()
                .map(|o| o.is_some())
                .map_err(|e| format!("{e:#}"))
        ),
    );
    let ub = unbind(&gdir);
    let gone = r.as_ref().map(|r| r.wait_gone()).unwrap_or(false);
    drop(r);
    let td = teardown(&gdir);
    let nodes_gone = wait_for(|| hidg_nodes().is_empty() && !host_acm() && !host_ecm());
    rig.c.check(
        "teardown with ethernet+console: nothing left in configfs, devices gone",
        ub.is_ok() && td.is_ok() && !gdir.exists() && gone && nodes_gone,
        format!(
            "teardown {:?}, /dev/hidg* {:?}, ttyACM {}, cdc_ether {}",
            td.as_ref().err().map(|e| format!("{e:#}")),
            hidg_nodes(),
            host_acm(),
            host_ecm()
        ),
    );

    let fails = &rig.c.fails;
    println!(
        "{}",
        if fails.is_empty() {
            "e2e: all PASS".to_owned()
        } else {
            format!("e2e: {} FAIL", fails.len())
        }
    );
    assert!(fails.is_empty(), "failed checks: {fails:#?}");
}
