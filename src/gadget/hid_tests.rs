//! Host tests for the HID descriptors, the reports built for them and the
//! key maps. A small report-descriptor parser turns each descriptor into its
//! input fields; the bytes the gadget sends are decoded with that layout.

use super::*;
use crate::touch::to_digitizer;

#[derive(Debug, Clone, PartialEq)]
struct Field {
    offset: u32,
    size: u32,
    count: u32,
    page: u32,
    usages: Vec<u32>,
    /// (min, max) of Usage Minimum/Maximum, when given as a range.
    usage_range: Option<(u32, u32)>,
    lmin: i32,
    lmax: i32,
    constant: bool,
}

#[derive(Default)]
struct Parsed {
    inputs: Vec<Field>,
    outputs: Vec<Field>,
    /// Collection (type, usage page, usage) in order of opening.
    collections: Vec<(u8, u32, u32)>,
    ends: usize,
}

fn signed(data: &[u8]) -> i32 {
    match data.len() {
        0 => 0,
        1 => data[0] as i8 as i32,
        2 => i16::from_le_bytes([data[0], data[1]]) as i32,
        4 => i32::from_le_bytes([data[0], data[1], data[2], data[3]]),
        n => panic!("bad item size {n}"),
    }
}

fn unsigned(data: &[u8]) -> u32 {
    data.iter().rev().fold(0, |a, b| (a << 8) | *b as u32)
}

fn parse(desc: &[u8]) -> Parsed {
    let (mut page, mut lmin, mut lmax, mut size, mut count) = (0u32, 0i32, 0i32, 0u32, 0u32);
    let mut usages: Vec<u32> = vec![];
    let (mut umin, mut umax) = (None, None);
    let (mut in_off, mut out_off) = (0u32, 0u32);
    let mut p = Parsed::default();
    let mut i = 0;
    while i < desc.len() {
        let b = desc[i];
        assert_ne!(b, 0xFE, "long items unsupported");
        let n = [0, 1, 2, 4][(b & 3) as usize];
        let data = &desc[i + 1..i + 1 + n];
        i += 1 + n;
        let tag = b >> 4;
        match (b >> 2) & 3 {
            0 => {
                match tag {
                    0x8 | 0x9 => {
                        let f = Field {
                            offset: if tag == 0x8 { in_off } else { out_off },
                            size,
                            count,
                            page,
                            usages: usages.clone(),
                            usage_range: umin.zip(umax),
                            lmin,
                            lmax,
                            constant: unsigned(data) & 1 != 0,
                        };
                        if tag == 0x8 {
                            in_off += size * count;
                            p.inputs.push(f);
                        } else {
                            out_off += size * count;
                            p.outputs.push(f);
                        }
                    }
                    0xA => p.collections.push((
                        unsigned(data) as u8,
                        page,
                        *usages.last().unwrap_or(&0),
                    )),
                    0xC => p.ends += 1,
                    t => panic!("unexpected main item {t:#x}"),
                }
                // Local items reset after every main item.
                usages.clear();
                umin = None;
                umax = None;
            }
            1 => match tag {
                0x0 => page = unsigned(data),
                0x1 => lmin = signed(data),
                0x2 => lmax = signed(data),
                0x7 => size = unsigned(data),
                0x9 => count = unsigned(data),
                t => panic!("unexpected global item {t:#x}"),
            },
            2 => match tag {
                0x0 => usages.push(unsigned(data)),
                0x1 => umin = Some(unsigned(data)),
                0x2 => umax = Some(unsigned(data)),
                t => panic!("unexpected local item {t:#x}"),
            },
            _ => panic!("reserved item"),
        }
    }
    assert_eq!(p.collections.len(), p.ends, "unbalanced collections");
    p
}

fn bits(p: &Parsed) -> u32 {
    p.inputs.iter().map(|f| f.size * f.count).sum()
}

fn get(report: &[u8], offset: u32, size: u32) -> u32 {
    (0..size).fold(0, |a, k| {
        let bit = offset + k;
        a | (((report[(bit / 8) as usize] >> (bit % 8)) as u32 & 1) << k)
    })
}

#[test]
fn touch_descriptor_layout() {
    let p = parse(TOUCH_REPORT_DESC);
    assert_eq!(
        p.collections,
        vec![(0x01, 0x0D, 0x04), (0x02, 0x0D, 0x22)],
        "Touch Screen (Application) > Finger (Logical)"
    );
    let max = TOUCH_MAX as i32;
    let f = |offset, size, page, usage: u32, lmin, lmax, constant| Field {
        offset,
        size,
        count: 1,
        page,
        usages: if usage == 0 { vec![] } else { vec![usage] },
        usage_range: None,
        lmin,
        lmax,
        constant,
    };
    assert_eq!(p.inputs.len(), 4);
    assert_eq!(p.inputs[0], f(0, 1, 0x0D, 0x42, 0, 1, false)); // tip switch
    let pad = Field {
        count: 7,
        ..f(1, 1, 0x0D, 0, 0, 1, true)
    };
    assert_eq!(p.inputs[1], pad);
    assert_eq!(p.inputs[2], f(8, 16, 0x01, 0x30, 0, max, false)); // X
    assert_eq!(p.inputs[3], f(24, 16, 0x01, 0x31, 0, max, false)); // Y
    assert!(p.outputs.is_empty());
    assert_eq!(bits(&p), TOUCH_REPORT_LEN as u32 * 8);
    assert_eq!(TOUCH_MAX, 32767);
}

#[test]
fn keyboard_descriptor_layout() {
    let p = parse(KEYBOARD_REPORT_DESC);
    assert_eq!(p.collections, vec![(0x01, 0x01, 0x06)]);
    assert_eq!(p.inputs.len(), 3);
    let m = &p.inputs[0];
    assert_eq!(
        (m.offset, m.size, m.count, m.page, m.usage_range),
        (0, 1, 8, 0x07, Some((0xE0, 0xE7)))
    );
    assert_eq!((m.lmin, m.lmax, m.constant), (0, 1, false));
    let r = &p.inputs[1];
    assert_eq!((r.offset, r.size, r.count, r.constant), (8, 8, 1, true));
    let k = &p.inputs[2];
    assert_eq!(
        (k.offset, k.size, k.count, k.page, k.usage_range),
        (16, 8, 6, 0x07, Some((0, 0x65)))
    );
    assert_eq!((k.lmin, k.lmax, k.constant), (0, 0x65, false));
    assert_eq!(bits(&p), KEYBOARD_REPORT_LEN as u32 * 8);

    assert_eq!(p.outputs.len(), 2);
    let l = &p.outputs[0];
    assert_eq!(
        (l.offset, l.size, l.count, l.page, l.usage_range, l.constant),
        (0, 1, 5, 0x08, Some((1, 5)), false)
    );
    let pad = &p.outputs[1];
    assert_eq!(
        (pad.offset, pad.size, pad.count, pad.constant),
        (5, 3, 1, true)
    );
}

fn decode_touch(r: &[u8; TOUCH_REPORT_LEN]) -> (bool, u16, u16) {
    let p = parse(TOUCH_REPORT_DESC);
    let [tip, _, x, y] = [&p.inputs[0], &p.inputs[1], &p.inputs[2], &p.inputs[3]];
    (
        get(r, tip.offset, tip.size) == 1,
        get(r, x.offset, x.size) as u16,
        get(r, y.offset, y.size) as u16,
    )
}

#[test]
fn touch_reports_round_trip() {
    let max = TOUCH_MAX;
    let points = [
        to_digitizer(0.0, 0.0),
        to_digitizer(1.0, 1.0),
        to_digitizer(0.5, 0.5),
        to_digitizer(-3.0, 7.0),
        to_digitizer(f32::NAN, f32::NAN),
        to_digitizer(f32::INFINITY, f32::NEG_INFINITY),
        (0, max),
        (1, max - 1),
    ];
    assert_eq!(points[0], (0, 0));
    assert_eq!(points[1], (max, max));
    assert_eq!(points[2], (16384, 16384));
    assert_eq!(points[3], (0, max));
    assert_eq!(points[4], (0, 0));
    assert_eq!(points[5], (max, 0));
    for (x, y) in points {
        for down in [true, false] {
            let r = touch_report_bytes(down, x, y);
            assert_eq!(decode_touch(&r), (down, x, y));
            // The 7 pad bits are zero.
            assert_eq!(r[0] & 0xFE, 0);
        }
    }
}

#[test]
fn touch_reports_clamp_above_the_logical_max() {
    for v in [TOUCH_MAX + 1, 40000, u16::MAX] {
        assert_eq!(
            decode_touch(&touch_report_bytes(true, v, v)),
            (true, TOUCH_MAX, TOUCH_MAX)
        );
    }
    assert_eq!(
        decode_touch(&touch_report_bytes(true, TOUCH_MAX, 0)),
        (true, TOUCH_MAX, 0)
    );
    // Every value inside the range survives, so clamping never bites early.
    for v in (0..=TOUCH_MAX).step_by(7).chain([TOUCH_MAX]) {
        assert_eq!(
            decode_touch(&touch_report_bytes(false, v, v)),
            (false, v, v)
        );
    }
}

#[test]
fn key_reports_follow_the_layout() {
    let p = parse(KEYBOARD_REPORT_DESC);
    let (m, rsv, k) = (&p.inputs[0], &p.inputs[1], &p.inputs[2]);

    let r = key_report_bytes(MOD_CTRL | MOD_SHIFT, &[0x04]);
    assert_eq!(get(&r, m.offset, 8), 0x03);
    assert_eq!(get(&r, rsv.offset, rsv.size), 0);
    assert_eq!(r, [0x03, 0, 0x04, 0, 0, 0, 0, 0]);

    assert_eq!(key_report_bytes(0, &[]), [0; KEYBOARD_REPORT_LEN]);
    for m in [MOD_CTRL, MOD_SHIFT, MOD_ALT, MOD_GUI, 0x10, 0x80] {
        assert_eq!(key_report_bytes(m, &[])[0], m);
    }

    let six = [4, 5, 6, 7, 8, 9];
    let r = key_report_bytes(0, &six);
    for (i, want) in six.iter().enumerate() {
        assert_eq!(get(&r, k.offset + 8 * i as u32, 8), *want as u32);
    }
    // A 7th key is dropped, not wrapped into the reserved/modifier bytes.
    let r = key_report_bytes(MOD_ALT, &[4, 5, 6, 7, 8, 9, 10, 11]);
    assert_eq!(r, [MOD_ALT, 0, 4, 5, 6, 7, 8, 9]);
    assert_eq!(r.len() as u32 * 8, bits(&p));
}

/// Independent US-layout table: (unshifted, shifted) per usage, from the
/// HID usage tables (keyboard page 0x07).
fn us_layout(ch: char) -> Option<(u8, u8)> {
    const SHIFTED_DIGITS: &str = "!@#$%^&*()";
    const PUNCT: &[(char, char, u8)] = &[
        ('-', '_', 0x2D),
        ('=', '+', 0x2E),
        ('[', '{', 0x2F),
        (']', '}', 0x30),
        ('\\', '|', 0x31),
        (';', ':', 0x33),
        ('\'', '"', 0x34),
        ('`', '~', 0x35),
        (',', '<', 0x36),
        ('.', '>', 0x37),
        ('/', '?', 0x38),
    ];
    match ch {
        'a'..='z' => Some((0, 4 + ch as u8 - b'a')),
        'A'..='Z' => Some((MOD_SHIFT, 4 + ch as u8 - b'A')),
        '1'..='9' => Some((0, 0x1E + ch as u8 - b'1')),
        '0' => Some((0, 0x27)),
        ' ' => Some((0, 0x2C)),
        '\n' => Some((0, 0x28)),
        '\t' => Some((0, 0x2B)),
        _ => {
            if let Some(i) = SHIFTED_DIGITS.find(ch) {
                // ")" is the shifted 0, which sits after 9 in usage order.
                return Some((MOD_SHIFT, if i == 9 { 0x27 } else { 0x1E + i as u8 }));
            }
            PUNCT.iter().find_map(|&(a, b, u)| {
                if ch == a {
                    Some((0, u))
                } else if ch == b {
                    Some((MOD_SHIFT, u))
                } else {
                    None
                }
            })
        }
    }
}

#[test]
fn ascii_matches_the_us_layout() {
    for c in (0x20u8..=0x7E).map(char::from).chain(['\n', '\t']) {
        let want = us_layout(c).unwrap_or_else(|| panic!("table lacks {c:?}"));
        assert_eq!(ascii_to_usage(c), Some(want), "char {c:?}");
        // Shift exactly for uppercase and the shifted symbols.
        let shifted = c.is_ascii_uppercase() || "!@#$%^&*()_+{}|:\"~<>?".contains(c);
        assert_eq!(want.0 == MOD_SHIFT, shifted, "char {c:?}");
        assert!(want.1 != 0 && want.1 <= 0x65);
    }
}

#[test]
fn ascii_rejects_everything_else() {
    for b in (0u8..0x20).chain([0x7F]) {
        if b == b'\n' || b == b'\t' {
            continue;
        }
        assert_eq!(ascii_to_usage(b as char), None, "control {b:#x}");
    }
    for c in ['あ', 'é', '€', '\u{80}', '\u{FF}', '\u{1F600}', '\r'] {
        assert_eq!(ascii_to_usage(c), None, "{c:?}");
    }
}

#[test]
fn ascii_usages_are_distinct_per_shift_state() {
    let mut seen = std::collections::HashSet::new();
    for c in (0x20u8..=0x7E).map(char::from).chain(['\n', '\t']) {
        assert!(
            seen.insert(ascii_to_usage(c).unwrap()),
            "duplicate for {c:?}"
        );
    }
    assert_eq!(seen.len(), 95 + 2);
}

#[test]
fn documented_key_names_map() {
    // README.md "press_key" list plus the doc comment's.
    let names: &[(&str, u8)] = &[
        ("enter", 0x28),
        ("esc", 0x29),
        ("tab", 0x2B),
        ("backspace", 0x2A),
        ("space", 0x2C),
        ("up", 0x52),
        ("down", 0x51),
        ("left", 0x50),
        ("right", 0x4F),
        ("home", 0x4A),
        ("end", 0x4D),
        ("pageup", 0x4B),
        ("pagedown", 0x4E),
        ("delete", 0x4C),
        // aliases and extras in the code
        ("return", 0x28),
        ("escape", 0x29),
        ("del", 0x4C),
        ("capslock", 0x39),
        ("printscreen", 0x46),
        ("insert", 0x49),
    ];
    for (n, code) in names {
        assert_eq!(key_name_to_usage(n), Some((0, *code)), "{n}");
        assert_eq!(
            key_name_to_usage(&n.to_uppercase()),
            Some((0, *code)),
            "{n}"
        );
        assert_eq!(
            key_name_to_usage(&format!("  {n}\t")),
            Some((0, *code)),
            "{n}"
        );
    }
    for k in 1..=12u8 {
        let want = Some((0, 0x39 + k)); // F1 = 0x3A
        assert_eq!(key_name_to_usage(&format!("f{k}")), want);
        assert_eq!(key_name_to_usage(&format!("F{k}")), want);
    }
    for bad in [
        "f0", "f13", "f-1", "f256", "", " ", "ent", "enterr", "ab", "あ",
    ] {
        assert_eq!(key_name_to_usage(bad), None, "{bad:?}");
    }
}

#[test]
fn single_character_keys() {
    // README: "`key` (a character, or ...)" with modifiers given separately.
    // Single characters are lowercased, so "A" is a plain 'a' and the caller
    // asks for shift through `modifiers`; this is pinned, not a fault.
    assert_eq!(key_name_to_usage("a"), Some((0, 0x04)));
    assert_eq!(key_name_to_usage("A"), Some((0, 0x04)));
    assert_eq!(key_name_to_usage("5"), Some((0, 0x22)));
    // Symbols keep their implied shift.
    assert_eq!(key_name_to_usage("!"), Some((MOD_SHIFT, 0x1E)));
    assert_eq!(key_name_to_usage("/"), Some((0, 0x38)));
    for c in (0x21u8..=0x7E).map(char::from) {
        let want = ascii_to_usage(c.to_ascii_lowercase());
        assert_eq!(key_name_to_usage(&c.to_string()), want, "{c:?}");
    }
}

#[test]
fn modifier_names_and_combinations() {
    for (n, m) in [
        ("ctrl", MOD_CTRL),
        ("control", MOD_CTRL),
        ("shift", MOD_SHIFT),
        ("alt", MOD_ALT),
        ("option", MOD_ALT),
        ("gui", MOD_GUI),
        ("meta", MOD_GUI),
        ("super", MOD_GUI),
        ("win", MOD_GUI),
        ("cmd", MOD_GUI),
    ] {
        assert_eq!(parse_modifiers(n).unwrap(), m, "{n}");
        assert_eq!(parse_modifiers(&n.to_uppercase()).unwrap(), m, "{n}");
    }
    assert_eq!(MOD_CTRL | MOD_SHIFT | MOD_ALT | MOD_GUI, 0x0F);
    assert_eq!(parse_modifiers("ctrl+shift").unwrap(), 0x03);
    assert_eq!(parse_modifiers(" Ctrl + Shift ").unwrap(), 0x03);
    assert_eq!(parse_modifiers("ctrl+alt+shift+gui").unwrap(), 0x0F);
    assert_eq!(parse_modifiers("ctrl+ctrl").unwrap(), MOD_CTRL);
    assert_eq!(parse_modifiers("").unwrap(), 0);
    assert_eq!(parse_modifiers("   ").unwrap(), 0);
    assert_eq!(parse_modifiers("+").unwrap(), 0);
    assert_eq!(parse_modifiers("ctrl++shift").unwrap(), 0x03);
    for bad in ["hyper", "ctrl+hyper", "ctrl shift", "ctrl,shift", "ctr1"] {
        assert!(parse_modifiers(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn every_emitted_usage_fits_the_keyboard_logical_max() {
    let kmax = parse(KEYBOARD_REPORT_DESC).inputs[2].lmax as u8;
    assert_eq!(kmax, 0x65);
    let mut usages: Vec<u8> = (0u8..=0x7F)
        .filter_map(|b| ascii_to_usage(b as char))
        .map(|(_, u)| u)
        .collect();
    for n in [
        "enter",
        "return",
        "esc",
        "escape",
        "backspace",
        "tab",
        "space",
        "capslock",
        "printscreen",
        "insert",
        "home",
        "pageup",
        "delete",
        "del",
        "end",
        "pagedown",
        "right",
        "left",
        "down",
        "up",
    ] {
        usages.push(key_name_to_usage(n).unwrap().1);
    }
    usages.extend((1..=12).map(|k| key_name_to_usage(&format!("f{k}")).unwrap().1));
    assert!(usages.len() > 100);
    for u in usages {
        assert!((1..=kmax).contains(&u), "usage {u:#x}");
    }
}
