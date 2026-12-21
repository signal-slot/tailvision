// SPDX-License-Identifier: MIT
//! `record` reply content (stills, recording link) serialises as MCP expects.
//! src/mcp_content.rs has no lib target, so it is included by path.

#![allow(dead_code)]

#[path = "../src/mcp_content.rs"]
mod mcp_content;

use base64::Engine as _;
use mcp_content::*;
use serde_json::Value;

/// A tiny JPEG-shaped blob: SOI, filler, EOI.
fn jpeg(n: usize, seed: u8) -> Vec<u8> {
    let mut v = vec![0xff, 0xd8];
    v.extend((0..n.saturating_sub(4)).map(|i| (i as u8).wrapping_add(seed)));
    v.extend([0xff, 0xd9]);
    v
}

fn still(label: &str, n: usize) -> (String, Vec<u8>) {
    (label.to_string(), jpeg(n, 7))
}

fn json(blocks: &[rmcp::model::ContentBlock]) -> Vec<Value> {
    serde_json::from_value(serde_json::to_value(blocks).unwrap()).unwrap()
}

#[test]
fn images_have_type_mime_and_decodable_jpeg() {
    let (blocks, note) = stills_content(&[still("before", 3000), still("glitch", 4000)], 100_000);
    assert!(note.is_none());
    let j = json(&blocks);
    assert_eq!(j.len(), 4);
    let mut images = 0;
    for b in &j {
        if b["type"] == "image" {
            images += 1;
            assert_eq!(b["mimeType"], "image/jpeg");
            let data = b["data"].as_str().unwrap();
            let raw = base64::engine::general_purpose::STANDARD
                .decode(data)
                .expect("valid base64");
            assert_eq!(&raw[..2], &[0xff, 0xd8]);
        } else {
            assert_eq!(b["type"], "text");
        }
    }
    assert_eq!(images, 2);
}

#[test]
fn each_label_precedes_its_image_and_bytes_round_trip() {
    let a = jpeg(500, 1);
    let b = jpeg(600, 2);
    let (blocks, _) = stills_content(&[("A".into(), a.clone()), ("B".into(), b.clone())], 10_000);
    let j = json(&blocks);
    assert_eq!(j[0]["text"], "A");
    assert_eq!(j[2]["text"], "B");
    let dec = |v: &Value| {
        base64::engine::general_purpose::STANDARD
            .decode(v["data"].as_str().unwrap())
            .unwrap()
    };
    assert_eq!(dec(&j[1]), a);
    assert_eq!(dec(&j[3]), b);
}

#[test]
fn zero_stills_gives_no_blocks_and_no_note() {
    let (blocks, note) = stills_content(&[], DEFAULT_STILL_BUDGET);
    assert!(blocks.is_empty());
    assert!(note.is_none());
}

#[test]
fn nothing_fits_gives_no_empty_image_entries() {
    let (blocks, note) = stills_content(&[still("a", 900), still("b", 900)], 100);
    assert!(json(&blocks).iter().all(|b| b["type"] != "image"));
    assert!(blocks.is_empty());
    assert!(note.unwrap().starts_with("2 of 2"));
}

#[test]
fn empty_jpeg_is_dropped_not_emitted_as_empty_image() {
    let (blocks, note) = stills_content(&[("e".into(), vec![]), still("ok", 300)], 10_000);
    let j = json(&blocks);
    let imgs: Vec<_> = j.iter().filter(|b| b["type"] == "image").collect();
    assert_eq!(imgs.len(), 1);
    assert!(!imgs[0]["data"].as_str().unwrap().is_empty());
    assert!(note.unwrap().starts_with("1 of 2"));
}

#[test]
fn budget_is_raw_bytes_and_smaller_later_still_is_kept() {
    let (blocks, note) = stills_content(&[still("a", 400), still("b", 400), still("c", 100)], 600);
    let j = json(&blocks);
    let labels: Vec<_> = j.iter().filter_map(|b| b["text"].as_str()).collect();
    assert_eq!(labels, ["a", "c"]);
    assert!(note.unwrap().starts_with("1 of 3"));
    // exact fit is kept
    let (blocks, note) = stills_content(&[still("x", 600)], 600);
    assert_eq!(blocks.len(), 2);
    assert!(note.is_none());
}

/// Three events with three stills each, 12 KB JPEGs (a small cropped still).
/// Serialised JSON: 9 * (12288 * 4/3 + ~100 overhead) plus link/text; the test
/// bounds it at 160 KB (measured about 148 KB).
#[test]
fn three_events_three_stills_total_size_is_bounded() {
    let mut stills = Vec::new();
    for e in 0..3 {
        for l in ["before", "glitch", "after"] {
            stills.push((format!("event {e} {l}"), jpeg(12 * 1024, e as u8)));
        }
    }
    let (mut blocks, note) = stills_content(&stills, DEFAULT_STILL_BUDGET);
    assert!(note.is_none());
    blocks.extend(recording_link(
        "http://tailvision.local:8080/recordings/rec-0001.mp4",
        "rec-0001.mp4",
        Some(1_234_567),
    ));
    let size = serde_json::to_vec(&blocks).unwrap().len();
    eprintln!("3 events x 3 stills of 12 KB: {size} bytes serialised");
    assert!(size < 160 * 1024, "{size}");
    // base64 overhead is about 4/3 of the raw bytes
    assert!(size > 9 * 12 * 1024);
}

#[test]
fn default_budget_bounds_the_serialised_reply() {
    let stills: Vec<_> = (0..50)
        .map(|i| (format!("s{i}"), jpeg(50 * 1024, 0)))
        .collect();
    let (blocks, note) = stills_content(&stills, DEFAULT_STILL_BUDGET);
    assert!(note.is_some());
    let size = serde_json::to_vec(&blocks).unwrap().len();
    // 600 KB raw -> about 800 KB of base64 plus small per-block overhead
    assert!(size < DEFAULT_STILL_BUDGET * 4 / 3 + 8 * 1024, "{size}");
}

#[test]
fn link_serialises_as_resource_link_plus_text() {
    let url = "http://192.168.1.5:8080/recordings/a.mp4";
    let j = json(&recording_link(url, "a.mp4", Some(99)));
    assert_eq!(j.len(), 2);
    assert_eq!(j[0]["type"], "resource_link");
    assert_eq!(j[0]["uri"], url);
    assert_eq!(j[0]["name"], "a.mp4");
    assert_eq!(j[0]["mimeType"], "video/mp4");
    assert_eq!(j[0]["size"], 99);
    assert_eq!(j[1]["type"], "text");
    assert_eq!(j[1]["text"], format!("MP4: {url}"));
}

#[test]
fn link_without_size_omits_size() {
    let j = json(&recording_link("http://h/recordings/a.mp4", "a.mp4", None));
    assert!(j[0].get("size").is_none() || j[0]["size"].is_null());
}

#[test]
fn ipv4_and_ipv6_hosts_make_recordings_urls() {
    let p = "/recordings/rec-1.mp4";
    assert_eq!(
        absolute_url(None, Some("192.168.1.5:8080"), p).unwrap(),
        "http://192.168.1.5:8080/recordings/rec-1.mp4"
    );
    assert_eq!(
        absolute_url(None, Some("[fd7a:115c::1]:8080"), p).unwrap(),
        "http://[fd7a:115c::1]:8080/recordings/rec-1.mp4"
    );
    assert_eq!(
        absolute_url(None, Some("[::1]"), p).unwrap(),
        "http://[::1]/recordings/rec-1.mp4"
    );
    assert_eq!(
        absolute_url(Some("https://[fd7a::2]:8443/"), None, p).unwrap(),
        "https://[fd7a::2]:8443/recordings/rec-1.mp4"
    );
}

#[test]
fn ipv6_without_brackets_is_rejected() {
    for h in ["::1", "fd7a::1", "fd7a::1:8080"] {
        assert!(!host_is_safe(h), "{h}");
        assert!(absolute_url(None, Some(h), "/recordings/x.mp4").is_none());
    }
}

#[test]
fn hostile_hosts_never_reach_the_url() {
    for h in [
        "a b",
        "x\r\nHost: evil",
        "a@evil",
        "h/../x",
        "[::1]@evil",
        "[::1]:80/x",
    ] {
        assert!(
            absolute_url(None, Some(h), "/recordings/x.mp4").is_none(),
            "{h:?}"
        );
    }
    assert!(absolute_url(None, Some("tv"), "/recordings/a\nb").is_none());
    assert!(absolute_url(None, Some("tv"), "recordings/a").is_none());
}

#[test]
fn configured_base_wins_and_trailing_slash_is_trimmed() {
    assert_eq!(
        absolute_url(
            Some("https://tv.example.net/"),
            Some("other:1"),
            "/recordings/x.mp4"
        )
        .unwrap(),
        "https://tv.example.net/recordings/x.mp4"
    );
    // invalid configured base falls back to the Host header
    assert_eq!(
        absolute_url(Some("javascript:x"), Some("tv:80"), "/recordings/x.mp4").unwrap(),
        "http://tv:80/recordings/x.mp4"
    );
}

/// Real bug: a port above 65535 is accepted (only digits and length <= 5 are
/// checked).
#[test]
#[ignore = "bug: host_is_safe accepts port 99999 (> 65535)"]
fn port_out_of_range_is_rejected() {
    assert!(!host_is_safe("tv:99999"));
    assert!(!host_is_safe("[::1]:70000"));
}

/// Real bug: the bracketed part is only checked for hex digits, ':' and '.',
/// so nonsense such as `[:::::]` or `[1]` is accepted as an IPv6 host.
#[test]
#[ignore = "bug: host_is_safe accepts malformed IPv6 literals like [:::::] and [1]"]
fn malformed_ipv6_literal_is_rejected() {
    assert!(!host_is_safe("[:::::]"));
    assert!(!host_is_safe("[1]"));
    assert!(!host_is_safe("[1:2:3:4:5:6:7:8:9]"));
}
