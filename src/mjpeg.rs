//! Fix-ups for MJPEG frames coming out of UVC cameras.
//!
//! Most UVC cameras emit JPEG frames without a DHT (Define Huffman Table)
//! segment, relying on the decoder to supply the standard tables from
//! ITU-T T.81 Annex K.3. Not every decoder does, so we insert the standard
//! tables ourselves when they are missing.

const SOI: u8 = 0xD8;
const SOS: u8 = 0xDA;
const DHT: u8 = 0xC4;

// Tables from ITU-T T.81 Annex K.3 (identical to libjpeg's defaults).
const DC_LUMA_BITS: [u8; 16] = [0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0];
const DC_LUMA_VALS: [u8; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
const DC_CHROMA_BITS: [u8; 16] = [0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0];
const DC_CHROMA_VALS: [u8; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
const AC_LUMA_BITS: [u8; 16] = [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 0x7d];
const AC_LUMA_VALS: [u8; 162] = [
    0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21, 0x31, 0x41, 0x06, 0x13, 0x51, 0x61, 0x07,
    0x22, 0x71, 0x14, 0x32, 0x81, 0x91, 0xa1, 0x08, 0x23, 0x42, 0xb1, 0xc1, 0x15, 0x52, 0xd1, 0xf0,
    0x24, 0x33, 0x62, 0x72, 0x82, 0x09, 0x0a, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x25, 0x26, 0x27, 0x28,
    0x29, 0x2a, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49,
    0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69,
    0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89,
    0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7,
    0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5,
    0xc6, 0xc7, 0xc8, 0xc9, 0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe1, 0xe2,
    0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xf1, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8,
    0xf9, 0xfa,
];
const AC_CHROMA_BITS: [u8; 16] = [0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 0x77];
const AC_CHROMA_VALS: [u8; 162] = [
    0x00, 0x01, 0x02, 0x03, 0x11, 0x04, 0x05, 0x21, 0x31, 0x06, 0x12, 0x41, 0x51, 0x07, 0x61, 0x71,
    0x13, 0x22, 0x32, 0x81, 0x08, 0x14, 0x42, 0x91, 0xa1, 0xb1, 0xc1, 0x09, 0x23, 0x33, 0x52, 0xf0,
    0x15, 0x62, 0x72, 0xd1, 0x0a, 0x16, 0x24, 0x34, 0xe1, 0x25, 0xf1, 0x17, 0x18, 0x19, 0x1a, 0x26,
    0x27, 0x28, 0x29, 0x2a, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48,
    0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68,
    0x69, 0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87,
    0x88, 0x89, 0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5,
    0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3,
    0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda,
    0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8,
    0xf9, 0xfa,
];

/// Builds a single DHT segment (marker included) holding the four standard tables.
pub fn standard_dht_segment() -> Vec<u8> {
    let tables: [(u8, &[u8], &[u8]); 4] = [
        (0x00, &DC_LUMA_BITS, &DC_LUMA_VALS),
        (0x10, &AC_LUMA_BITS, &AC_LUMA_VALS),
        (0x01, &DC_CHROMA_BITS, &DC_CHROMA_VALS),
        (0x11, &AC_CHROMA_BITS, &AC_CHROMA_VALS),
    ];
    let payload_len: usize = 2 + tables
        .iter()
        .map(|(_, b, v)| 1 + b.len() + v.len())
        .sum::<usize>();
    let mut seg = Vec::with_capacity(payload_len + 2);
    seg.extend_from_slice(&[0xFF, DHT]);
    seg.extend_from_slice(&(payload_len as u16).to_be_bytes());
    for (class_id, bits, vals) in tables {
        seg.push(class_id);
        seg.extend_from_slice(bits);
        seg.extend_from_slice(vals);
    }
    seg
}

/// Returns the frame unchanged when it already carries a DHT segment, otherwise
/// returns a copy with the standard tables inserted right before the first SOS.
pub fn ensure_dht(frame: &[u8]) -> Vec<u8> {
    // `< 4` -> `<= 4` is an equivalent mutant: a 4-byte frame reaches the scan
    // loop with i = 2, `i + 4 > len` breaks at once, and the same bytes come back.
    if frame.len() < 4 || frame[0] != 0xFF || frame[1] != SOI {
        return frame.to_vec();
    }
    let mut i = 2;
    // Every pass that does not return advances `i` by at least one, so
    // `frame.len()` passes are more than a scan can use; the bound makes a
    // cursor that fails to advance end as a pass-through instead of a hang.
    for _ in 0..frame.len() {
        if i + 4 > frame.len() {
            break;
        }
        if frame[i] != 0xFF {
            // Not at a marker boundary: give up and hand the bytes back as-is.
            return frame.to_vec();
        }
        let marker = frame[i + 1];
        match marker {
            0xFF => {
                i += 1; // fill byte
                continue;
            }
            DHT => return frame.to_vec(),
            SOS => {
                let dht = standard_dht_segment();
                let mut out = Vec::with_capacity(frame.len() + dht.len());
                out.extend_from_slice(&frame[..i]);
                out.extend_from_slice(&dht);
                out.extend_from_slice(&frame[i..]);
                return out;
            }
            SOI | 0x01 | 0xD0..=0xD7 => {
                i += 2; // standalone markers carry no length
                continue;
            }
            // EOI ends the image and carries no length; 0xFF00 is byte
            // stuffing, never a marker. Reading a length after either would
            // walk into whatever follows and could splice tables there.
            0xD9 | 0x00 => return frame.to_vec(),
            _ => {
                let len = u16::from_be_bytes([frame[i + 2], frame[i + 3]]) as usize;
                i += 2 + len;
            }
        }
    }
    frame.to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_sizes_are_consistent() {
        assert_eq!(
            DC_LUMA_BITS.iter().map(|&b| b as usize).sum::<usize>(),
            DC_LUMA_VALS.len()
        );
        assert_eq!(
            DC_CHROMA_BITS.iter().map(|&b| b as usize).sum::<usize>(),
            DC_CHROMA_VALS.len()
        );
        assert_eq!(
            AC_LUMA_BITS.iter().map(|&b| b as usize).sum::<usize>(),
            AC_LUMA_VALS.len()
        );
        assert_eq!(
            AC_CHROMA_BITS.iter().map(|&b| b as usize).sum::<usize>(),
            AC_CHROMA_VALS.len()
        );
        // The well-known MJPEG DHT blob is 420 bytes including the marker.
        assert_eq!(standard_dht_segment().len(), 420);
    }

    /// Strips every DHT segment from a baseline JPEG.
    fn strip_dht(jpeg: &[u8]) -> Vec<u8> {
        let mut out = vec![0xFF, SOI];
        let mut i = 2;
        loop {
            let marker = jpeg[i + 1];
            if marker == SOS {
                out.extend_from_slice(&jpeg[i..]);
                return out;
            }
            let len = u16::from_be_bytes([jpeg[i + 2], jpeg[i + 3]]) as usize;
            if marker != DHT {
                out.extend_from_slice(&jpeg[i..i + 2 + len]);
            }
            i += 2 + len;
        }
    }

    #[test]
    fn reinserted_tables_decode_to_the_same_pixels() {
        // Encode a small gradient with the default (standard) tables.
        let (w, h) = (24u16, 16u16);
        let mut rgb = Vec::with_capacity(w as usize * h as usize * 3);
        for y in 0..h {
            for x in 0..w {
                rgb.extend_from_slice(&[(x * 10) as u8, (y * 15) as u8, 128]);
            }
        }
        let mut original = Vec::new();
        jpeg_encoder::Encoder::new(&mut original, 90)
            .encode(&rgb, w, h, jpeg_encoder::ColorType::Rgb)
            .unwrap();

        let stripped = strip_dht(&original);
        assert!(stripped.len() < original.len());
        assert_eq!(
            ensure_dht(&original),
            original,
            "frames with DHT must pass through untouched"
        );

        let fixed = ensure_dht(&stripped);
        assert!(fixed.len() > stripped.len());

        let decode = |bytes: &[u8]| {
            image::load_from_memory_with_format(bytes, image::ImageFormat::Jpeg)
                .expect("decodable jpeg")
                .to_rgb8()
                .into_raw()
        };
        assert_eq!(decode(&fixed), decode(&original));
    }

    fn encode(w: u16, h: u16) -> Vec<u8> {
        let mut rgb = Vec::new();
        for y in 0..h {
            for x in 0..w {
                rgb.extend_from_slice(&[(x * 7) as u8, (y * 9) as u8, 90]);
            }
        }
        let mut out = Vec::new();
        jpeg_encoder::Encoder::new(&mut out, 80)
            .encode(&rgb, w, h, jpeg_encoder::ColorType::Rgb)
            .unwrap();
        out
    }

    fn small_jpeg() -> Vec<u8> {
        let rgb: Vec<u8> = (0..16 * 16 * 3).map(|i| (i * 7) as u8).collect();
        let mut out = Vec::new();
        jpeg_encoder::Encoder::new(&mut out, 80)
            .encode(&rgb, 16, 16, jpeg_encoder::ColorType::Rgb)
            .unwrap();
        out
    }

    fn decodes(bytes: &[u8]) -> bool {
        image::load_from_memory_with_format(bytes, image::ImageFormat::Jpeg).is_ok()
    }

    fn count_dht(frame: &[u8]) -> usize {
        frame.windows(2).filter(|w| w == &[0xFF, DHT]).count()
    }

    #[test]
    fn standard_segment_layout() {
        let seg = standard_dht_segment();
        assert_eq!(&seg[..2], &[0xFF, DHT]);
        // Length field covers everything after the marker.
        assert_eq!(u16::from_be_bytes([seg[2], seg[3]]) as usize, seg.len() - 2);
        // Table class/id bytes in order: DC0, AC0, DC1, AC1.
        assert_eq!(seg[4], 0x00);
        assert_eq!(seg[4 + 1 + 16 + 12], 0x10);
    }

    #[test]
    fn empty_and_tiny_input_pass_through() {
        assert!(ensure_dht(&[]).is_empty());
        assert_eq!(ensure_dht(&[0xFF]), vec![0xFF]);
        assert_eq!(ensure_dht(&[0xFF, SOI]), vec![0xFF, SOI]);
        assert_eq!(ensure_dht(&[0xFF, SOI, 0xFF]), vec![0xFF, SOI, 0xFF]);
    }

    #[test]
    fn garbage_passes_through() {
        let junk = b"not a jpeg at all, just text".to_vec();
        assert_eq!(ensure_dht(&junk), junk);
        let no_soi = vec![0x00, 0x01, 0x02, 0x03, 0x04, 0x05];
        assert_eq!(ensure_dht(&no_soi), no_soi);
        // SOI followed by a non-marker byte.
        let bad = vec![0xFF, SOI, 0x12, 0x34, 0x56, 0x78];
        assert_eq!(ensure_dht(&bad), bad);
    }

    #[test]
    fn truncated_frames_never_panic() {
        let stripped = strip_dht(&encode(24, 16));
        let sos_at = stripped
            .windows(2)
            .position(|w| w == [0xFF, SOS])
            .expect("sos");
        for n in 0..stripped.len() {
            let cut = &stripped[..n];
            let out = ensure_dht(cut);
            if n < sos_at + 4 {
                // The scan header was never reached: nothing to insert before.
                assert_eq!(out, cut, "cut at {n}");
            } else {
                assert_eq!(out.len(), cut.len() + 420, "cut at {n}");
            }
        }
    }

    #[test]
    fn segment_length_pointing_past_the_end_passes_through() {
        // APP0 claiming 0xFFFF bytes.
        let frame = vec![0xFF, SOI, 0xFF, 0xE0, 0xFF, 0xFF, 0x00, 0x01, 0x02, 0x03];
        assert_eq!(ensure_dht(&frame), frame);
    }

    #[test]
    fn inserted_tables_sit_right_before_sos() {
        let stripped = strip_dht(&encode(16, 16));
        let sos_at = stripped.windows(2).position(|w| w == [0xFF, SOS]).unwrap();
        let fixed = ensure_dht(&stripped);
        let dht = standard_dht_segment();
        assert_eq!(&fixed[..sos_at], &stripped[..sos_at]);
        assert_eq!(&fixed[sos_at..sos_at + dht.len()], &dht[..]);
        assert_eq!(&fixed[sos_at + dht.len()..], &stripped[sos_at..]);
        assert_eq!(count_dht(&fixed), 1);
    }

    #[test]
    fn fixed_frame_is_a_valid_jpeg_and_idempotent() {
        let stripped = strip_dht(&encode(40, 24));
        let fixed = ensure_dht(&stripped);
        assert!(decodes(&fixed));
        assert_eq!(ensure_dht(&fixed), fixed);
    }

    /// Walks the marker segments up to SOS; returns (DHT count, offset of SOS).
    fn scan(jpeg: &[u8]) -> (usize, Option<usize>) {
        let (mut i, mut dht) = (2, 0);
        while i + 4 <= jpeg.len() {
            match jpeg[i + 1] {
                SOS => return (dht, Some(i)),
                m => {
                    if m == DHT {
                        dht += 1;
                    }
                    i += 2 + u16::from_be_bytes([jpeg[i + 2], jpeg[i + 3]]) as usize;
                }
            }
        }
        (dht, None)
    }

    #[test]
    fn frame_with_dht_is_unchanged() {
        let j = small_jpeg();
        assert!(scan(&j).0 >= 1);
        assert_eq!(ensure_dht(&j), j);
    }

    #[test]
    fn frame_without_dht_gets_one_before_sos_and_decodes() {
        let stripped = strip_dht(&small_jpeg());
        assert_eq!(scan(&stripped).0, 0);
        let fixed = ensure_dht(&stripped);
        let (n, sos) = scan(&fixed);
        assert_eq!(n, 1);
        let sos = sos.unwrap();
        assert_eq!(&fixed[sos - 420..sos], &standard_dht_segment()[..]);
        assert_eq!(fixed.len(), stripped.len() + 420);
        assert!(image::load_from_memory_with_format(&fixed, image::ImageFormat::Jpeg).is_ok());
        // Idempotent.
        assert_eq!(ensure_dht(&fixed), fixed);
    }

    #[test]
    fn fill_bytes_and_standalone_markers_are_skipped() {
        let mut frame = vec![0xFF, SOI, 0xFF, 0xFF, 0xFF, 0x01, 0xFF, 0xD0];
        frame.extend_from_slice(&[0xFF, SOS, 0x00, 0x02, 0xAA]);
        let out = ensure_dht(&frame);
        assert_eq!(out.len(), frame.len() + 420);
        assert_eq!(count_dht(&out), 1);
    }

    #[test]
    fn back_to_back_frames_are_fixed_independently() {
        let a = strip_dht(&encode(16, 16));
        let b = strip_dht(&encode(32, 8));
        let (fa, fb) = (ensure_dht(&a), ensure_dht(&b));
        assert!(decodes(&fa) && decodes(&fb));
        assert_eq!(ensure_dht(&a), fa);
        // Frames concatenated: only the first one is touched.
        let mut joined = a.clone();
        joined.extend_from_slice(&b);
        let out = ensure_dht(&joined);
        assert_eq!(count_dht(&out), 1);
        assert_eq!(&out[..fa.len()], &fa[..]);
    }

    #[test]
    fn frame_with_dht_is_untouched() {
        let original = encode(16, 16);
        assert_eq!(ensure_dht(&original), original);
        assert!(decodes(&original));
    }

    #[test]
    fn degenerate_inputs_pass_through_without_panic() {
        let cases: Vec<Vec<u8>> = vec![
            vec![],
            vec![0xFF],
            vec![0xFF, SOI],
            vec![0xFF, SOI, 0xFF],
            vec![0xFF, SOI, 0xFF, 0xE0],
            vec![0xFF, SOI, 0xFF, 0xE0, 0x00],
            // Length runs past the end.
            vec![0xFF, SOI, 0xFF, 0xE0, 0xFF, 0xFF, 1, 2, 3],
            // Length of zero / one.
            vec![0xFF, SOI, 0xFF, 0xE0, 0x00, 0x00, 0xFF, 0xE0, 0x00, 0x01],
            // Truncated SOS.
            vec![0xFF, SOI, 0xFF, SOS],
            // No SOS at all.
            vec![0xFF, SOI, 0xFF, 0xE0, 0x00, 0x04, 0, 0, 0xFF, 0xD9],
            // Not a JPEG.
            vec![0, 1, 2, 3, 4, 5],
        ];
        for c in &cases {
            assert_eq!(&ensure_dht(c), c, "{c:02x?}");
        }
    }

    #[test]
    fn fill_bytes_between_markers_are_skipped() {
        let mut f = vec![0xFF, SOI, 0xFF, 0xFF, 0xFF, 0xE0, 0x00, 0x04, 0, 0];
        f.extend_from_slice(&[0xFF, 0xFF, 0xFF, SOS, 0x00, 0x02, 0x12, 0x34]);
        let out = ensure_dht(&f);
        assert_eq!(out.len(), f.len() + 420);
        // Inserted at the last 0xFF, directly before the SOS code.
        assert_eq!(&out[out.len() - 6 - 420..][..2], &[0xFF, DHT]);
        assert_eq!(&out[out.len() - 6..], &f[f.len() - 6..]);
    }

    #[test]
    fn dht_inside_entropy_data_does_not_count() {
        let mut f = vec![0xFF, SOI, 0xFF, SOS, 0x00, 0x02];
        f.extend_from_slice(&[0x11, 0xFF, DHT, 0x00, 0x02, 0xFF, 0xD9]);
        let out = ensure_dht(&f);
        assert_eq!(out.len(), f.len() + 420);
        assert_eq!(&out[2..6], &[0xFF, DHT, 0x01, 0xA2]);
        assert_eq!(&out[2 + 420..], &f[2..]);
    }

    #[test]
    fn eoi_or_stuffed_zero_before_sos_is_not_read_as_a_segment() {
        // EOI followed by bytes that look like a length and an SOS.
        let eoi = [
            0xFF, SOI, 0xFF, 0xD9, 0x00, 0x02, 0xFF, SOS, 0x00, 0x02, 0x00,
        ];
        assert_eq!(ensure_dht(&eoi), eoi);
        // FF 00 (stuffing) in the header area, same trailing bytes.
        let stuffed = [
            0xFF, SOI, 0xFF, 0x00, 0x00, 0x02, 0xFF, SOS, 0x00, 0x02, 0x00,
        ];
        assert_eq!(ensure_dht(&stuffed), stuffed);
    }

    #[test]
    fn standalone_marker_after_a_segment_is_skipped_by_two() {
        // APP0 (length 4), then RST0 at offset 8, then SOS at offset 10.
        let f = [
            0xFF, SOI, 0xFF, 0xE0, 0x00, 0x04, 0x00, 0x00, 0xFF, 0xD0, 0xFF, SOS, 0x00, 0x02, 0xAA,
        ];
        let out = ensure_dht(&f);
        assert_eq!(out.len(), f.len() + 420);
        assert_eq!(&out[..10], &f[..10]);
        assert_eq!(&out[10..10 + 420], &standard_dht_segment()[..]);
        assert_eq!(&out[10 + 420..], &f[10..]);
    }

    #[test]
    fn half_matching_soi_passes_through() {
        // Only one of the two SOI bytes matches: not a JPEG, nothing inserted.
        let tail = [0xFF, SOS, 0x00, 0x02, 0x11, 0x22];
        for head in [[0x00, SOI], [0xFF, 0xD9]] {
            let mut f = head.to_vec();
            f.extend_from_slice(&tail);
            assert_eq!(ensure_dht(&f), f, "{head:02x?}");
        }
    }

    #[test]
    fn garbage_never_panics() {
        let mut x: u32 = 0x1234_5678;
        let mut next = move || {
            x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (x >> 24) as u8
        };
        let base = strip_dht(&small_jpeg());
        for round in 0..2000 {
            let len = (next() as usize) % 64;
            let mut buf: Vec<u8> = (0..len).map(|_| next()).collect();
            if round % 2 == 0 {
                buf.splice(0..0, [0xFF, SOI]);
            }
            let _ = ensure_dht(&buf);
            let mut f = base.clone();
            for _ in 0..3 {
                let k = next() as usize % f.len();
                f[k] = next();
            }
            f.truncate(next() as usize % (f.len() + 1));
            let _ = ensure_dht(&f);
        }
    }

    // The module does no multipart framing itself (web.rs does); the cases
    // below pin what a caller needs for it: the output length is exact (so a
    // Content-Length computed from it is right) and payload bytes that look
    // like boundaries or markers are never interpreted.

    #[test]
    fn zero_length_frame_is_empty_output() {
        assert!(ensure_dht(&[]).is_empty());
    }

    #[test]
    fn frame_without_soi_or_eoi_passes_through() {
        // SOI absent, even with an SOS inside.
        let no_soi = vec![0x00, 0x01, 0xFF, SOS, 0x00, 0x02, 0x12];
        assert_eq!(ensure_dht(&no_soi), no_soi);
        // SOI and SOS present, EOI missing: tables are still inserted.
        let no_eoi = vec![0xFF, SOI, 0xFF, SOS, 0x00, 0x02, 0x12, 0x34];
        let out = ensure_dht(&no_eoi);
        assert_eq!(out.len(), no_eoi.len() + 420);
        assert_eq!(out.last(), no_eoi.last());
    }

    #[test]
    fn multipart_boundary_inside_payload_is_preserved() {
        let boundary = b"\r\n--frame\r\nContent-Type: image/jpeg\r\n\r\n";
        let mut f = vec![0xFF, SOI, 0xFF, SOS, 0x00, 0x02];
        f.extend_from_slice(boundary);
        f.extend_from_slice(&[0xFF, 0xD9]);
        let out = ensure_dht(&f);
        assert_eq!(out.len(), f.len() + 420);
        assert_eq!(&out[2 + 420..], &f[2..], "payload bytes untouched");
        assert!(out.windows(boundary.len()).any(|w| w == boundary));
        // The same bytes in the header area are just a non-marker: pass through.
        let mut g = vec![0xFF, SOI];
        g.extend_from_slice(boundary);
        assert_eq!(ensure_dht(&g), g);
    }

    #[test]
    fn large_frame_grows_by_exactly_one_table_set() {
        let mut f = vec![0xFF, SOI, 0xFF, SOS, 0x00, 0x02];
        f.extend((0..8 * 1024 * 1024).map(|i: usize| (i % 251) as u8));
        f.extend_from_slice(&[0xFF, 0xD9]);
        let out = ensure_dht(&f);
        assert_eq!(out.len(), f.len() + 420);
        assert_eq!(&out[2 + 420..], &f[2..]);
        assert_eq!(ensure_dht(&out).len(), out.len());
    }

    #[test]
    fn output_length_is_exact_for_content_length() {
        let stripped = strip_dht(&small_jpeg());
        let fixed = ensure_dht(&stripped);
        assert_eq!(fixed.len(), stripped.len() + standard_dht_segment().len());
        let j = small_jpeg();
        assert_eq!(ensure_dht(&j).len(), j.len());
    }
}
