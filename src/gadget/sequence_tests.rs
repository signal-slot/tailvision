// SPDX-License-Identifier: MIT
//! Report sequences written by `tap`, `swipe`, `key` and `type_text`.
//!
//! `Gadget::send` opens its path itself and writes in place, so the paths
//! point at FIFOs. The test keeps one non-blocking read/write descriptor on
//! each FIFO, which lets the gadget's opens succeed and keeps every report
//! queued until the test drains it (reports are far below PIPE_BUF, so each
//! write is atomic and there is no need for a reader thread).

use super::*;
use std::cell::RefCell;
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
                lock: Mutex::default(),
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
fn type_text_maps_backspace_and_crlf() {
    let mut r = Rig::new("typectl");
    assert_eq!(r.gadget.type_text("a\u{8}b\r\n").unwrap(), 5);
    let k = r.keys();
    let codes: Vec<u8> = k.iter().step_by(2).map(|p| p[2]).collect();
    assert_eq!(codes, [0x04, 0x2A, 0x05, 0x28]);
    assert!(k.iter().skip(1).step_by(2).all(|p| *p == vec![0; 8]));
    assert_eq!(r.gadget.type_text("\u{1b}\u{7f}\r").unwrap(), 3);
    let codes: Vec<u8> = r.keys().iter().step_by(2).map(|p| p[2]).collect();
    assert_eq!(codes, [0x29, 0x4C, 0x28]);
}

#[test]
fn type_text_skips_unmapped_characters() {
    let mut r = Rig::new("typeskip");
    assert_eq!(r.gadget.type_text("\u{e9}\u{1}").unwrap(), 0);
    assert!(r.keys().is_empty());
    assert_eq!(r.gadget.type_text("a\u{e9}b\u{1}").unwrap(), 2);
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

// A writer that fails on chosen writes. `Gadget::send` asks
// `injected_failure` before each real write; the plan is per thread, so
// tests running in parallel do not see each other's.

thread_local! {
    /// (writes so far, 1-based numbers of the writes to fail)
    static FAIL: RefCell<(usize, Vec<usize>)> = const { RefCell::new((0, Vec::new())) };
}

/// Fails the given writes (1-based, counted from now) on this thread; the
/// failed reports never reach the FIFO, as a real failed write does not.
fn fail_writes(which: &[usize]) {
    FAIL.with(|f| *f.borrow_mut() = (0, which.to_vec()));
}

pub(super) fn injected_failure(path: &Path) -> Result<()> {
    FAIL.with(|f| {
        let (n, which) = &mut *f.borrow_mut();
        *n += 1;
        if which.contains(n) {
            bail!("write {}: injected failure (write {n})", path.display());
        }
        Ok(())
    })
}

#[test]
fn tap_with_failed_press_holds_nothing() {
    let mut r = Rig::new("fpress");
    fail_writes(&[1]);
    assert!(r.gadget.tap(10, 20, MS(1)).is_err());
    assert!(
        r.touches().is_empty(),
        "no press reached the host, no release needed"
    );
    r.gadget.tap(30, 40, MS(1)).unwrap();
    assert_eq!(r.touches(), [(true, 30, 40), (false, 30, 40)]);
    assert!(r.keys().is_empty());
}

#[test]
fn tap_with_failed_release_is_released_right_away() {
    let mut r = Rig::new("frel");
    fail_writes(&[2]);
    let e = r.gadget.tap(10, 20, MS(1)).unwrap_err();
    assert!(
        format!("{e:#}").contains("injected failure (write 2)"),
        "{e:#}"
    );
    assert_eq!(r.touches(), [(true, 10, 20), (false, 10, 20)]);
    // Nothing owed: the next tap is exactly a tap.
    r.gadget.tap(30, 40, MS(1)).unwrap();
    assert_eq!(r.touches(), [(true, 30, 40), (false, 30, 40)]);
}

#[test]
fn tap_failed_release_is_owed_to_the_next_call() {
    let mut r = Rig::new("fowed");
    // The tap's release and the retry right after it both fail.
    fail_writes(&[2, 3]);
    let e = r.gadget.tap(10, 20, MS(1)).unwrap_err();
    assert!(
        format!("{e:#}").contains("(write 2)"),
        "the sequence's own error: {e:#}"
    );
    assert_eq!(r.touches(), [(true, 10, 20)], "still down on the host");
    r.gadget.tap(30, 40, MS(1)).unwrap();
    assert_eq!(
        r.touches(),
        [(false, 10, 20), (true, 30, 40), (false, 30, 40)],
        "owed release first, then the tap"
    );
    // Paid: the next call is a plain tap again.
    r.gadget.tap(1, 2, MS(1)).unwrap();
    assert_eq!(r.touches(), [(true, 1, 2), (false, 1, 2)]);
}

#[test]
fn owed_release_that_fails_again_stays_owed_and_blocks_the_call() {
    let mut r = Rig::new("fowed2");
    fail_writes(&[2, 3, 4]);
    assert!(r.gadget.tap(10, 20, MS(1)).is_err());
    assert_eq!(r.touches(), [(true, 10, 20)]);
    // Write 4 is the owed release at the start of this call.
    let e = r.gadget.tap(30, 40, MS(1)).unwrap_err();
    assert!(format!("{e:#}").contains("release still owed"), "{e:#}");
    assert!(
        r.touches().is_empty(),
        "no new press while one is still held"
    );
    r.gadget.tap(30, 40, MS(1)).unwrap();
    assert_eq!(
        r.touches(),
        [(false, 10, 20), (true, 30, 40), (false, 30, 40)]
    );
}

#[test]
fn owed_touch_release_is_sent_before_a_key() {
    let mut r = Rig::new("fcross");
    fail_writes(&[2, 3]);
    assert!(r.gadget.tap(10, 20, MS(1)).is_err());
    assert_eq!(r.touches(), [(true, 10, 20)]);
    r.gadget.key(0, 0x28).unwrap();
    assert_eq!(r.touches(), [(false, 10, 20)]);
    assert_eq!(r.keys(), [vec![0, 0, 0x28, 0, 0, 0, 0, 0], vec![0; 8]]);
}

#[test]
fn owed_key_release_is_sent_before_a_tap() {
    let mut r = Rig::new("fcross2");
    fail_writes(&[2, 3]);
    assert!(r.gadget.key(MOD_CTRL, 0x06).is_err());
    assert_eq!(r.keys(), [vec![MOD_CTRL, 0, 0x06, 0, 0, 0, 0, 0]]);
    r.gadget.tap(5, 6, MS(1)).unwrap();
    assert_eq!(r.keys(), [vec![0; 8]], "modifier and key released");
    assert_eq!(r.touches(), [(true, 5, 6), (false, 5, 6)]);
}

#[test]
fn key_with_failed_press_holds_nothing() {
    let mut r = Rig::new("fkpress");
    fail_writes(&[1]);
    assert!(r.gadget.key(MOD_SHIFT, 0x04).is_err());
    assert!(r.keys().is_empty());
    r.gadget.key(MOD_SHIFT, 0x04).unwrap();
    assert_eq!(
        r.keys(),
        [vec![MOD_SHIFT, 0, 0x04, 0, 0, 0, 0, 0], vec![0; 8]]
    );
}

#[test]
fn key_failed_release_is_retried_then_owed() {
    let mut r = Rig::new("fkrel");
    let press = vec![MOD_ALT, 0, 0x2b, 0, 0, 0, 0, 0];
    fail_writes(&[2]);
    assert!(r.gadget.key(MOD_ALT, 0x2b).is_err());
    assert_eq!(r.keys(), [press.clone(), vec![0; 8]], "released right away");
    fail_writes(&[2, 3]);
    assert!(r.gadget.key(MOD_ALT, 0x2b).is_err());
    assert_eq!(r.keys(), std::slice::from_ref(&press));
    r.gadget.key(MOD_ALT, 0x2b).unwrap();
    assert_eq!(r.keys(), [vec![0; 8], press, vec![0; 8]]);
}

#[test]
fn type_text_failing_mid_text_leaves_no_key_held() {
    let mut r = Rig::new("ftype");
    let a = vec![0, 0, 0x04, 0, 0, 0, 0, 0];
    let b = vec![MOD_SHIFT, 0, 0x05, 0, 0, 0, 0, 0];
    // The press of 'B' fails: 'a' is already released, nothing to undo.
    fail_writes(&[3]);
    assert!(r.gadget.type_text("aBc").is_err());
    assert_eq!(r.keys(), [a.clone(), vec![0; 8]]);
    // The release of 'B' fails: released at once before the error.
    fail_writes(&[4]);
    assert!(r.gadget.type_text("aBc").is_err());
    assert_eq!(r.keys(), [a.clone(), vec![0; 8], b.clone(), vec![0; 8]]);
    // Release and retry fail: owed, sent before the next text.
    fail_writes(&[4, 5]);
    assert!(r.gadget.type_text("aBc").is_err());
    assert_eq!(r.keys(), [a.clone(), vec![0; 8], b.clone()]);
    assert_eq!(r.gadget.type_text("a").unwrap(), 1);
    assert_eq!(r.keys(), [vec![0; 8], a, vec![0; 8]]);
    assert!(r.touches().is_empty());
}

#[test]
fn swipe_failing_mid_move_releases_where_the_touch_last_was() {
    let mut r = Rig::new("fswipe");
    // 4 steps: down (0,0), moves (100,200) (200,400) ..., up.
    fail_writes(&[3]);
    assert!(r.gadget.swipe((0, 0), (400, 800), MS(64)).is_err());
    assert_eq!(
        r.touches(),
        [(true, 0, 0), (true, 100, 200), (false, 100, 200)]
    );
    // The first move and the retry fail: owed at (0, 0).
    fail_writes(&[2, 3]);
    assert!(r.gadget.swipe((0, 0), (400, 800), MS(64)).is_err());
    assert_eq!(r.touches(), [(true, 0, 0)]);
    r.gadget.tap(7, 8, MS(1)).unwrap();
    assert_eq!(r.touches(), [(false, 0, 0), (true, 7, 8), (false, 7, 8)]);
}

#[test]
fn swipe_failed_final_release_is_owed_to_the_next_swipe() {
    let mut r = Rig::new("fswrel");
    // 4 steps: writes 1..=5 are down and moves, 6 is the release.
    fail_writes(&[6, 7]);
    assert!(r.gadget.swipe((0, 0), (400, 800), MS(64)).is_err());
    let t = r.touches();
    assert_eq!(t.len(), 5);
    assert!(t.iter().all(|&(tip, _, _)| tip));
    assert_eq!(t[4], (true, 400, 800));
    r.gadget.swipe((10, 10), (50, 50), MS(64)).unwrap();
    assert_eq!(
        r.touches(),
        [
            (false, 400, 800),
            (true, 10, 10),
            (true, 20, 20),
            (true, 30, 30),
            (true, 40, 40),
            (true, 50, 50),
            (false, 50, 50)
        ],
        "owed release, then the swipe unchanged"
    );
}

#[test]
fn real_open_failure_of_the_press_holds_nothing() {
    // Not injected: the node is missing, so the press cannot even open it.
    let mut r = Rig::new("fopen");
    fail_writes(&[]);
    let touch = r.gadget.touch.clone();
    let gone = r.dir.join("touch.gone");
    fs::rename(&touch, &gone).unwrap();
    assert!(
        r.gadget.tap(1, 1, MS(1)).is_err(),
        "press cannot open the node"
    );
    fs::rename(&gone, &touch).unwrap();
    assert!(r.touches().is_empty());
    r.gadget.tap(2, 3, MS(1)).unwrap();
    assert_eq!(r.touches(), [(true, 2, 3), (false, 2, 3)]);
}

#[test]
fn success_paths_write_nothing_extra_after_a_recovered_failure() {
    let mut r = Rig::new("fclean");
    fail_writes(&[2]);
    assert!(r.gadget.key(0, 0x04).is_err());
    r.keys();
    fail_writes(&[]);
    r.gadget.tap(9, 9, MS(1)).unwrap();
    assert_eq!(r.touches(), [(true, 9, 9), (false, 9, 9)]);
    check_swipe(&mut r, (0, 0), (40, 40), 64, 4);
    r.gadget.key(0, 0x04).unwrap();
    assert_eq!(r.keys(), [vec![0, 0, 0x04, 0, 0, 0, 0, 0], vec![0; 8]]);
    assert_eq!(r.gadget.type_text("a").unwrap(), 1);
    assert_eq!(r.keys(), [vec![0, 0, 0x04, 0, 0, 0, 0, 0], vec![0; 8]]);
}

#[test]
fn short_write_is_an_error_naming_both_lengths() {
    let mut r = Rig::new("short");
    // Fill the FIFO, then free one page: a report of two pages fits only in
    // part. The pipe buffer is page-granular, so the sizes follow the
    // kernel's page size (4 KiB, 16 KiB, ...), not a fixed constant.
    // SAFETY: sysconf has no preconditions.
    let page = usize::try_from(unsafe { libc::sysconf(libc::_SC_PAGESIZE) }).unwrap();
    let mut chunk = vec![0u8; page];
    loop {
        match std::io::Write::write(&mut r.key_rx, &chunk) {
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
            Err(e) => panic!("fill: {e}"),
        }
    }
    assert_eq!(r.key_rx.read(&mut chunk).unwrap(), page);
    let e = send_within(
        &r.gadget.keyboard,
        &vec![7u8; 2 * page],
        Duration::from_millis(200),
    )
    .unwrap_err()
    .to_string();
    assert!(e.contains("short write"), "{e}");
    assert!(e.contains(&format!("expected {}", 2 * page)), "{e}");
    assert!(e.contains(&format!("wrote {page}")), "{e}");
}

#[test]
fn type_text_error_carries_the_typed_count() {
    let mut r = Rig::new("count");
    // 'a' (writes 1, 2) and 'B' (3, 4) are typed; the press of 'c' fails.
    fail_writes(&[5]);
    let e = format!("{:#}", r.gadget.type_text("aBc").unwrap_err());
    assert!(e.contains("typed 2 of 3 characters"), "{e}");
    assert!(e.contains("injected failure"), "{e}");
    r.keys();
    // A failed release counts the character as not typed.
    fail_writes(&[2, 3]);
    let e = format!("{:#}", r.gadget.type_text("aBc").unwrap_err());
    assert!(e.contains("typed 0 of 3 characters"), "{e}");
}

/// A fake `/dev/hidg*` whose writes fail with EAGAIN `eagain` times while
/// its POLLOUT wait returns at once, like f_hid on a suspended UDC.
fn eagain_then_ok(
    eagain: usize,
    timeout: Duration,
) -> (Result<()>, usize, usize, Vec<Vec<u8>>, Duration) {
    let (mut attempts, mut waits, mut delivered) = (0, 0, Vec::new());
    let start = Instant::now();
    let r = write_report(
        Path::new("/dev/hidg-fake"),
        &[1, 2, 3, 4, 5],
        timeout,
        |buf| {
            attempts += 1;
            if attempts <= eagain {
                return Err(std::io::ErrorKind::WouldBlock.into());
            }
            delivered.push(buf.to_vec());
            Ok(buf.len())
        },
        |_| {
            waits += 1;
            Ok(())
        },
    );
    (r, attempts, waits, delivered, start.elapsed())
}

#[test]
fn transient_eagain_delivers_the_report_once() {
    let (r, attempts, waits, delivered, took) = eagain_then_ok(5, Duration::from_millis(500));
    r.unwrap();
    assert_eq!(attempts, 6);
    assert_eq!(waits, 5);
    assert_eq!(delivered, vec![vec![1, 2, 3, 4, 5]]);
    // 1 + 2 + 4 + 8 + 16 ms of backoff.
    assert!(took >= Duration::from_millis(31), "{took:?}");
    assert!(took < Duration::from_millis(400), "{took:?}");
}

#[test]
fn no_eagain_means_no_backoff() {
    let (r, attempts, waits, delivered, took) = eagain_then_ok(0, Duration::from_millis(500));
    r.unwrap();
    assert_eq!((attempts, waits), (1, 0));
    assert_eq!(delivered.len(), 1);
    assert!(took < Duration::from_millis(50), "{took:?}");
}

#[test]
fn endless_eagain_is_bounded_not_a_busy_spin() {
    let (r, attempts, _, delivered, took) = eagain_then_ok(usize::MAX, Duration::from_millis(200));
    let e = r.unwrap_err().to_string();
    assert!(e.contains("timed out after 200 ms"), "{e}");
    assert!(delivered.is_empty());
    // 1, 2, 4, 8, 16, then 20 ms each: about 15 attempts in 200 ms, where a
    // spin would make many thousands.
    assert!((5..50).contains(&attempts), "{attempts} attempts");
    assert!(took >= Duration::from_millis(200), "{took:?}");
    assert!(took < Duration::from_millis(400), "{took:?}");
}

#[test]
fn backoff_never_sleeps_past_the_deadline() {
    // A 3 ms deadline is shorter than the backoff steps after the first two.
    let (r, _, _, _, took) = eagain_then_ok(usize::MAX, Duration::from_millis(3));
    assert!(r.unwrap_err().to_string().contains("timed out"));
    assert!(took < Duration::from_millis(30), "{took:?}");
}
