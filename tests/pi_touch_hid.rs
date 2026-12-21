// SPDX-License-Identifier: MIT
//! Host checks of the HID touch and keyboard descriptors and the touch report
//! layout. The crate has no lib.rs, so src/gadget.rs is read as text: the byte
//! arrays are parsed out of it and walked as HID short items. Nothing runs on
//! a board.

mod touch {
    use std::collections::HashMap;

    const GADGET_RS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src/gadget.rs");

    fn source() -> String {
        std::fs::read_to_string(GADGET_RS).expect("read src/gadget.rs")
    }

    /// Source text with `//` comments removed.
    fn strip_comments(s: &str) -> String {
        s.lines()
            .map(|l| l.split("//").next().unwrap_or(""))
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn parse_num(t: &str) -> u64 {
        let t = t.trim();
        if let Some(h) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
            u64::from_str_radix(h, 16).unwrap_or_else(|_| panic!("bad hex literal {t:?}"))
        } else {
            t.parse().unwrap_or_else(|_| panic!("bad literal {t:?}"))
        }
    }

    /// Bytes of `const NAME: &[u8] = &[ ... ];`.
    fn byte_array(name: &str) -> Vec<u8> {
        let src = strip_comments(&source());
        let head = format!("const {name}: &[u8] = &[");
        let start = src
            .find(&head)
            .unwrap_or_else(|| panic!("{name} not found"))
            + head.len();
        let end = start + src[start..].find("];").expect("array end");
        src[start..end]
            .split(',')
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(|t| u8::try_from(parse_num(t)).expect("byte literal"))
            .collect()
    }

    /// Value of `const NAME: ty = N;` (optionally `pub`).
    fn const_num(name: &str) -> u64 {
        let src = strip_comments(&source());
        let key = format!("const {name}:");
        let at = src.find(&key).unwrap_or_else(|| panic!("{name} not found"));
        let rest = &src[at..];
        let eq = rest.find('=').expect("=");
        let semi = rest.find(';').expect(";");
        parse_num(&rest[eq + 1..semi])
    }

    #[derive(Debug, Clone)]
    struct Field {
        kind: u8, // 8 input, 9 output, 11 feature
        flags: u32,
        offset: u32, // bit offset within its kind's report
        size: u32,
        count: u32,
        usage_page: u32,
        usages: Vec<u32>,
        logical_max: i64,
    }

    struct Walk {
        fields: Vec<Field>,
        collections: i32,
        max_depth: i32,
        input_bits: u32,
        report_ids: Vec<u32>,
    }

    fn signed(v: u32, size: usize) -> i64 {
        match size {
            1 => v as u8 as i8 as i64,
            2 => v as u16 as i16 as i64,
            _ => v as i32 as i64,
        }
    }

    /// Walks short items; panics on a malformed one.
    fn walk(d: &[u8]) -> Walk {
        let mut w = Walk {
            fields: vec![],
            collections: 0,
            max_depth: 0,
            input_bits: 0,
            report_ids: vec![],
        };
        let (mut page, mut lmax, mut size, mut count) = (0u32, 0i64, 0u32, 0u32);
        let mut usages: Vec<u32> = vec![];
        let mut bits: HashMap<u8, u32> = HashMap::new();
        let mut i = 0;
        while i < d.len() {
            let b = d[i];
            assert_ne!(b, 0xFE, "long item at byte {i}");
            let n = match b & 3 {
                3 => 4,
                n => n as usize,
            };
            assert!(i + 1 + n <= d.len(), "item at byte {i} runs past the end");
            let data = d[i + 1..i + 1 + n]
                .iter()
                .enumerate()
                .fold(0u32, |a, (k, &x)| a | (x as u32) << (8 * k));
            let (ty, tag) = ((b >> 2) & 3, b >> 4);
            match (ty, tag) {
                (1, 0) => page = data,
                (1, 2) => lmax = if n == 1 { data as i64 } else { signed(data, n) },
                (1, 7) => size = data,
                (1, 8) => w.report_ids.push(data),
                (1, 9) => count = data,
                (2, 0) => usages.push(data),
                (0, 8 | 9 | 11) => {
                    let off = bits.entry(tag).or_default();
                    w.fields.push(Field {
                        kind: tag,
                        flags: data,
                        offset: *off,
                        size,
                        count,
                        usage_page: page,
                        usages: std::mem::take(&mut usages),
                        logical_max: lmax,
                    });
                    *off += size * count;
                    if tag == 8 {
                        w.input_bits += size * count;
                    }
                }
                (0, 10) => {
                    w.collections += 1;
                    w.max_depth = w.max_depth.max(w.collections);
                    usages.clear();
                }
                (0, 12) => {
                    w.collections -= 1;
                    assert!(w.collections >= 0, "End Collection without Collection");
                    usages.clear();
                }
                _ => {}
            }
            i += 1 + n;
        }
        w
    }

    /// Report ID prefix bytes: none are used by either descriptor.
    fn id_bits(w: &Walk) -> u32 {
        if w.report_ids.is_empty() { 0 } else { 8 }
    }

    #[test]
    fn touch_descriptor_is_well_formed_and_balanced() {
        let d = byte_array("TOUCH_REPORT_DESC");
        assert!(d.len() > 10);
        let w = walk(&d);
        assert_eq!(w.collections, 0, "Collection / End Collection unbalanced");
        assert_eq!(w.max_depth, 2);
        assert_eq!(d.iter().filter(|&&b| b == 0xA1).count(), 2);
        assert_eq!(d.iter().filter(|&&b| b == 0xC0).count(), 2);
        assert_eq!(*d.last().unwrap(), 0xC0);
    }

    #[test]
    fn touch_descriptor_input_bits_match_report_len() {
        let w = walk(&byte_array("TOUCH_REPORT_DESC"));
        let len = const_num("TOUCH_REPORT_LEN") as u32;
        assert_eq!(len, 5);
        assert_eq!(w.input_bits + id_bits(&w), len * 8);
        assert!(w.report_ids.is_empty(), "file uses Report IDs; update test");
    }

    #[test]
    fn touch_descriptor_declares_digitizer_touch_screen_with_xy() {
        let d = byte_array("TOUCH_REPORT_DESC");
        // Usage Page (Digitizers), Usage (Touch Screen), Collection (Application)
        assert_eq!(&d[..6], &[0x05, 0x0D, 0x09, 0x04, 0xA1, 0x01]);
        let w = walk(&d);
        let tip = &w.fields[0];
        assert_eq!((tip.usage_page, tip.usages.as_slice()), (0x0D, &[0x42][..]));
        assert_eq!((tip.size, tip.count, tip.offset), (1, 1, 0));
        let x = w.fields.iter().find(|f| f.usages == [0x30]).expect("X");
        let y = w.fields.iter().find(|f| f.usages == [0x31]).expect("Y");
        assert_eq!(x.usage_page, 0x01, "X is Generic Desktop");
        assert_eq!(y.usage_page, 0x01, "Y is Generic Desktop");
        // Data, Variable, Absolute
        assert_eq!((x.flags, y.flags), (0x02, 0x02));
        // No "In Range" (0x32): it would make Linux treat it as a touchpad.
        assert!(w.fields.iter().all(|f| !f.usages.contains(&0x32)));
    }

    #[test]
    fn touch_descriptor_xy_logical_max_equals_touch_max() {
        let max = const_num("TOUCH_MAX") as i64;
        assert_eq!(max, 32767);
        let w = walk(&byte_array("TOUCH_REPORT_DESC"));
        for u in [0x30, 0x31] {
            let f = w.fields.iter().find(|f| f.usages == [u]).unwrap();
            assert_eq!(f.logical_max, max, "usage {u:#x}");
            assert_eq!((f.size, f.count), (16, 1));
        }
    }

    #[test]
    fn touch_report_layout_matches_descriptor_order() {
        let w = walk(&byte_array("TOUCH_REPORT_DESC"));
        let at = |u: u32| w.fields.iter().find(|f| f.usages == [u]).unwrap().offset;
        // Tip switch is bit 0 of byte 0; X is bytes 1..3; Y is bytes 3..5.
        assert_eq!(at(0x42), 0);
        assert_eq!(at(0x30), 8);
        assert_eq!(at(0x31), 24);

        let src = strip_comments(&source());
        let at_fn = src
            .find("fn touch_report_bytes(")
            .or_else(|| src.find("fn touch_report("))
            .expect("fn touch_report_bytes( or fn touch_report(");
        let rest = &src[at_fn..];
        // The fn ends at its closing brace, at module level or inside an impl.
        let end = ["\n}", "\n    }"]
            .iter()
            .filter_map(|e| rest.find(e))
            .min()
            .expect("end of fn");
        let body = &rest[..end];
        let flat: String = body.split_whitespace().collect();
        // little-endian, clamped to TOUCH_MAX
        let x_enc = flat.find("x.min(TOUCH_MAX).to_le_bytes()");
        let y_enc = flat.find("y.min(TOUCH_MAX).to_le_bytes()");
        assert!(x_enc.is_some(), "X not clamped and LE-encoded: {body}");
        assert!(y_enc.is_some(), "Y not clamped and LE-encoded: {body}");
        // Returned array: [down flag, x lo, x hi, y lo, y hi]
        let tail = &flat[x_enc.unwrap().max(y_enc.unwrap())..];
        let ret_at = [
            "[u8::from(down),",
            "[ifdown{1}else{0},",
            "[ifdown{0b1}else{0b0},",
        ]
        .iter()
        .filter_map(|h| tail.find(h).map(|i| (i, h.len())))
        .min()
        .unwrap_or_else(|| panic!("down flag is not the first byte: {body}"));
        let ret = &tail[ret_at.0 + ret_at.1..];
        assert!(
            ret.starts_with("xl,xh,yl,yh]"),
            "expected [flag, xl, xh, yl, yh]: {body}"
        );
        // touch_report sends exactly these bytes
        assert!(
            src.split_whitespace()
                .collect::<String>()
                .contains("&touch_report_bytes(down,x,y)"),
            "touch_report does not send touch_report_bytes"
        );
        assert_eq!(
            5,
            const_num("TOUCH_REPORT_LEN"),
            "report array length vs TOUCH_REPORT_LEN"
        );
    }

    #[test]
    fn keyboard_descriptor_is_well_formed_and_balanced() {
        let d = byte_array("KEYBOARD_REPORT_DESC");
        let w = walk(&d);
        assert_eq!(w.collections, 0);
        assert_eq!(w.max_depth, 1);
        assert_eq!(&d[..6], &[0x05, 0x01, 0x09, 0x06, 0xA1, 0x01]);
        assert_eq!(*d.last().unwrap(), 0xC0);
    }

    #[test]
    fn keyboard_descriptor_input_bits_match_report_len() {
        let w = walk(&byte_array("KEYBOARD_REPORT_DESC"));
        let len = const_num("KEYBOARD_REPORT_LEN") as u32;
        assert_eq!(len, 8);
        assert_eq!(w.input_bits + id_bits(&w), len * 8);
        // modifiers (8 x 1), reserved byte, six key codes
        let inputs: Vec<_> = w.fields.iter().filter(|f| f.kind == 8).collect();
        let shape: Vec<_> = inputs.iter().map(|f| (f.size, f.count)).collect();
        assert_eq!(shape, [(1, 8), (8, 1), (8, 6)]);
        // LED output report: 5 bits + 3 padding
        let out: u32 = w
            .fields
            .iter()
            .filter(|f| f.kind == 9)
            .map(|f| f.size * f.count)
            .sum();
        assert_eq!(out, 8);
    }
}
