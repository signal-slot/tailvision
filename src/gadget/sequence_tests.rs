// SPDX-License-Identifier: MIT
//! Report sequences written by `tap`, `swipe`, `key` and `type_text`.
//!
//! `Gadget::send` opens its path itself and writes in place, so the paths
//! point at FIFOs. The test keeps one non-blocking read/write descriptor on
//! each FIFO, which lets the gadget's opens succeed and keeps every report
//! queued until the test drains it (reports are far below PIPE_BUF, so each
//! write is atomic and there is no need for a reader thread).

use super::*;
use std::ffi::CString;
use std::io::Read;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::OpenOptionsExt;

struct Rig {
    dir: PathBuf,
    touch_rx: fs::File,
    key_rx: fs::File,
    gadget: Gadget,
}

fn fifo(path: &Path) -> fs::File {
    let c = CString::new(path.as_os_str().as_bytes()).unwrap();
    assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0, "mkfifo");
    fs::OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)
        .unwrap()
}

impl Rig {
    fn new(tag: &str) -> Rig {
        let dir = std::env::temp_dir().join(format!("tv-seq-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let (touch, keyboard) = (dir.join("touch"), dir.join("kbd"));
        let touch_rx = fifo(&touch);
        let key_rx = fifo(&keyboard);
        Rig {
            dir,
            touch_rx,
            key_rx,
            gadget: Gadget {
                touch,
                keyboard,
                lock: Mutex::new(()),
            },
        }
    }

    fn drain(f: &mut fs::File, len: usize) -> Vec<Vec<u8>> {
        let mut all = Vec::new();
        let mut buf = [0u8; 4096];
        loop {
            match f.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => all.extend_from_slice(&buf[..n]),
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(e) => panic!("read: {e}"),
            }
        }
        assert_eq!(all.len() % len, 0, "partial report");
        all.chunks(len).map(<[u8]>::to_vec).collect()
    }

    /// Touch reports as (tip, x, y).
    fn touches(&mut self) -> Vec<(bool, u16, u16)> {
        Self::drain(&mut self.touch_rx, 5)
            .into_iter()
            .map(|r| {
                assert!(r[0] <= 1, "only the tip bit may be set");
                (
                    r[0] & 1 == 1,
                    u16::from_le_bytes([r[1], r[2]]),
                    u16::from_le_bytes([r[3], r[4]]),
                )
            })
            .collect()
    }

    fn keys(&mut self) -> Vec<Vec<u8>> {
        Self::drain(&mut self.key_rx, 8)
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

const MS: fn(u64) -> Duration = Duration::from_millis;

#[test]
fn tap_is_a_down_then_an_up_at_the_same_point() {
    let mut r = Rig::new("tap");
    r.gadget.tap(1234, 4321, MS(1)).unwrap();
    assert_eq!(r.touches(), [(true, 1234, 4321), (false, 1234, 4321)]);
    assert!(r.keys().is_empty());
}

#[test]
fn tap_clamps_to_touch_max() {
    let mut r = Rig::new("tapclamp");
    r.gadget.tap(u16::MAX, 40000, MS(1)).unwrap();
    let m = TOUCH_MAX;
    assert_eq!(r.touches(), [(true, m, m), (false, m, m)]);
    r.gadget.tap(0, m, MS(1)).unwrap();
    assert_eq!(r.touches(), [(true, 0, m), (false, 0, m)]);
}

/// Checks the shape of a swipe and returns the move reports.
fn check_swipe(
    r: &mut Rig,
    from: (u16, u16),
    to: (u16, u16),
    ms: u64,
    steps: usize,
) -> Vec<(u16, u16)> {
    r.gadget.swipe(from, to, MS(ms)).unwrap();
    let t = r.touches();
    assert_eq!(t.len(), steps + 2, "down + {steps} moves + up");
    assert_eq!(t[0], (true, from.0, from.1));
    let moves: Vec<(u16, u16)> = t[1..=steps]
        .iter()
        .map(|&(tip, x, y)| {
            assert!(tip, "every move keeps the tip down");
            (x, y)
        })
        .collect();
    assert_eq!(*moves.last().unwrap(), to);
    assert_eq!(t[steps + 1], (false, to.0, to.1));
    let path = std::iter::once(from).chain(moves.iter().copied());
    let path: Vec<_> = path.collect();
    for w in path.windows(2) {
        let (a, b) = (w[0], w[1]);
        for (p, q, s, e) in [(a.0, b.0, from.0, to.0), (a.1, b.1, from.1, to.1)] {
            if s <= e {
                assert!(p <= q, "not monotonic: {path:?}");
            } else {
                assert!(p >= q, "not monotonic: {path:?}");
            }
        }
    }
    moves
}

#[test]
fn swipe_short_duration_uses_four_steps() {
    let mut r = Rig::new("swshort");
    let m = check_swipe(&mut r, (100, 200), (900, 1000), 10, 4);
    assert_eq!(m[0], (300, 400));
    // Below 4 * 16 ms still gives 4.
    check_swipe(&mut r, (0, 0), (40, 40), 0, 4);
    // 64 ms is exactly 4 steps.
    check_swipe(&mut r, (0, 0), (40, 40), 64, 4);
}

#[test]
fn swipe_long_duration_is_capped_at_120_steps() {
    let mut r = Rig::new("swlong");
    check_swipe(&mut r, (0, 32767), (32767, 0), 2000, 120);
}

#[test]
fn swipe_midrange_step_count_follows_the_duration() {
    let mut r = Rig::new("swmid");
    check_swipe(&mut r, (10, 10), (20, 5000), 96, 6);
}

#[test]
fn swipe_in_each_direction_and_to_the_same_point() {
    let mut r = Rig::new("swdir");
    check_swipe(&mut r, (5000, 100), (100, 5000), 64, 4);
    check_swipe(&mut r, (700, 700), (700, 700), 64, 4);
    check_swipe(&mut r, (0, 500), (32767, 500), 64, 4);
}

#[test]
fn swipe_clamps_out_of_range_endpoints() {
    let mut r = Rig::new("swclamp");
    r.gadget.swipe((0, 0), (60000, 60000), MS(64)).unwrap();
    let t = r.touches();
    let m = TOUCH_MAX;
    assert!(t.iter().all(|&(_, x, y)| x <= m && y <= m));
    assert_eq!(t[t.len() - 1], (false, m, m));
    assert_eq!(t[t.len() - 2], (true, m, m));
}

#[test]
fn key_is_press_then_all_zero_release() {
    let mut r = Rig::new("key");
    r.gadget.key(MOD_CTRL | MOD_ALT, 0x4c).unwrap();
    assert_eq!(
        r.keys(),
        [vec![MOD_CTRL | MOD_ALT, 0, 0x4c, 0, 0, 0, 0, 0], vec![0; 8]]
    );
    assert!(r.touches().is_empty());
}

#[test]
fn type_text_presses_and_releases_each_character() {
    let mut r = Rig::new("type");
    let n = r.gadget.type_text("aA!\n\t").unwrap();
    assert_eq!(n, 5);
    let reports = r.keys();
    assert_eq!(reports.len(), 10);
    for (i, ch) in "aA!\n\t".chars().enumerate() {
        let (m, c) = ascii_to_usage(ch).unwrap();
        assert_eq!(reports[2 * i], vec![m, 0, c, 0, 0, 0, 0, 0], "press {ch:?}");
        assert_eq!(reports[2 * i + 1], vec![0; 8], "release {ch:?}");
    }
    assert_eq!(reports[0][0], 0);
    assert_eq!(reports[2][0], MOD_SHIFT);
    assert_eq!(reports[4][0], MOD_SHIFT);
    assert_eq!(reports[6][0], 0);
    assert_eq!(reports[8][0], 0);
}

#[test]
fn type_text_releases_between_repeated_characters() {
    let mut r = Rig::new("typerep");
    assert_eq!(r.gadget.type_text("aa").unwrap(), 2);
    let k = r.keys();
    let press = vec![0, 0, 0x04, 0, 0, 0, 0, 0];
    assert_eq!(k, [press.clone(), vec![0; 8], press, vec![0; 8]]);
}

#[test]
fn type_text_skips_unmapped_characters() {
    let mut r = Rig::new("typeskip");
    assert_eq!(r.gadget.type_text("\u{e9}\u{7f}").unwrap(), 0);
    assert!(r.keys().is_empty());
    assert_eq!(r.gadget.type_text("a\u{e9}b\u{7f}").unwrap(), 2);
    let k = r.keys();
    assert_eq!(k.len(), 4);
    assert_eq!(k[0][2], 0x04);
    assert_eq!(k[2][2], 0x05);
    assert_eq!(r.gadget.type_text("").unwrap(), 0);
    assert!(r.keys().is_empty());
}

/// Exact linear position after `i` of `steps` steps, in 1/steps units.
fn ideal(from: u16, to: u16, i: i64, steps: i64) -> (i64, i64) {
    let num = from as i64 * steps + (to as i64 - from as i64) * i;
    (num.div_euclid(steps), num.rem_euclid(steps))
}

/// Every move must be within one unit of the ideal linear position.
fn assert_near_ideal(from: (u16, u16), to: (u16, u16), moves: &[(u16, u16)]) {
    let steps = moves.len() as i64;
    for (k, &(x, y)) in moves.iter().enumerate() {
        let i = k as i64 + 1;
        for (got, f, t) in [(x, from.0, to.0), (y, from.1, to.1)] {
            let (q, rem) = ideal(f, t, i, steps);
            let exact = q as f64 + rem as f64 / steps as f64;
            assert!(
                (got as f64 - exact).abs() <= 1.0,
                "step {i}/{steps}: {got} vs ideal {exact} ({f}->{t})"
            );
            assert!(got <= TOUCH_MAX);
        }
    }
}

#[test]
fn swipe_full_range_both_directions_hits_exact_endpoints() {
    let m = TOUCH_MAX;
    let mut r = Rig::new("swfull");
    // 4 steps, a prime-ish middle count, and the 120 cap.
    for ms in [0u64, 112, 1000, 5000] {
        let steps = (ms / 16).clamp(4, 120) as usize;
        for (from, to) in [((0, 0), (m, m)), ((m, m), (0, 0)), ((0, m), (m, 0))] {
            let moves = check_swipe(&mut r, from, to, ms, steps);
            assert_eq!(*moves.last().unwrap(), to);
            assert_near_ideal(from, to, &moves);
        }
    }
}

#[test]
fn swipe_every_step_count_stays_within_one_unit_and_in_range() {
    let m = TOUCH_MAX;
    let mut r = Rig::new("swsteps");
    for steps in [4usize, 5, 7, 13, 31, 64, 97, 119, 120] {
        let ms = steps as u64 * 16;
        for (from, to) in [((0, 0), (m, m)), ((m, m), (0, 0)), ((1, m - 1), (m - 1, 1))] {
            let moves = check_swipe(&mut r, from, to, ms, steps);
            assert_near_ideal(from, to, &moves);
        }
    }
}

#[test]
fn swipe_zero_length_stays_put_at_the_extremes() {
    let m = TOUCH_MAX;
    let mut r = Rig::new("swzero");
    for p in [(0, 0), (m, m), (0, m), (m, 0)] {
        let moves = check_swipe(&mut r, p, p, 64, 4);
        assert!(moves.iter().all(|&q| q == p));
        let moves = check_swipe(&mut r, p, p, 2000, 120);
        assert!(moves.iter().all(|&q| q == p));
    }
}

#[test]
fn swipe_single_axis_at_the_extremes_keeps_the_other_axis_fixed() {
    let m = TOUCH_MAX;
    let mut r = Rig::new("swaxis");
    let moves = check_swipe(&mut r, (0, m), (m, m), 1000, 62);
    assert!(moves.iter().all(|&(_, y)| y == m));
    let moves = check_swipe(&mut r, (m, 0), (m, m), 1000, 62);
    assert!(moves.iter().all(|&(x, _)| x == m));
}

// swipe() never uses fewer than 4 steps, so step counts of 1 and 2 cannot
// be requested; the minimum is covered by the 4-step cases above.
