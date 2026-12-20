// SPDX-License-Identifier: MIT
//! The MCP `record` arguments (JSON) and the `GET /record.mp4` query string
//! must parse to the same options and fail with the same messages.
//!
//! Both paths end in `RecordParams::validate`, so every range or conflict error
//! is shared text. Errors from the transport's own decoding (a JSON type error,
//! a query value that is not a number) differ in wording by design; those cases
//! only check that both paths refuse the input.

#[path = "../src/record_params.rs"]
mod record_params;

use record_params::{RecordParams, RecordRequest};
use serde_json::json;

/// Parse and validate JSON arguments the way the MCP tool does.
fn via_json(v: serde_json::Value) -> Result<RecordRequest, String> {
    let p: RecordParams = serde_json::from_value(v).map_err(|e| e.to_string())?;
    p.validate()
}

/// Parse and validate a query string the way the HTTP handler does.
fn via_query(q: &str) -> Result<RecordRequest, String> {
    RecordParams::from_query(q)?.validate()
}

/// Same input on both paths must give the same request.
fn same(v: serde_json::Value, q: &str) -> RecordRequest {
    let a = via_json(v).expect("json path");
    let b = via_query(q).expect("query path");
    assert_eq!(a, b, "query {q:?}");
    a
}

/// Same input on both paths must give the same error text.
fn same_err(v: serde_json::Value, q: &str) -> String {
    let a = via_json(v).expect_err("json path should fail");
    let b = via_query(q).expect_err("query path should fail");
    assert_eq!(a, b, "query {q:?}");
    a
}

#[test]
fn defaults_match() {
    let r = same(json!({}), "");
    assert_eq!(r.seconds, 10);
    assert_eq!(r.fps, None);
    assert!(!r.crop && !r.reuse_detection);
    assert_eq!((r.screen, r.region), (None, None));
    assert!(r.analyse);
    assert_eq!(r.stills, 3);
}

#[test]
fn each_option_matches() {
    assert_eq!(same(json!({"seconds": 1}), "seconds=1").seconds, 1);
    assert_eq!(same(json!({"seconds": 60}), "seconds=60").seconds, 60);
    assert_eq!(same(json!({"fps": 60}), "fps=60").fps, Some(60.0));
    assert_eq!(same(json!({"fps": 29.97}), "fps=29.97").fps, Some(29.97));
    assert!(same(json!({"crop": true}), "crop=true").crop);
    assert!(!same(json!({"crop": false}), "crop=false").crop);
    assert!(same(json!({"reuse_detection": true}), "reuse_detection=true").reuse_detection);
    assert_eq!(same(json!({"screen": 2}), "screen=2").screen, Some(2));
    let r = same(
        json!({"region": [10, 20.5, 300, 400]}),
        "region=10,20.5,300,400",
    );
    assert_eq!(r.region, Some([10.0, 20.5, 300.0, 400.0]));
    assert!(!same(json!({"analyse": false}), "analyse=false").analyse);
    assert_eq!(same(json!({"stills": 0}), "stills=0").stills, 0);
}

#[test]
fn all_options_together() {
    let r = same(
        json!({"seconds": 20, "fps": 90, "crop": true, "reuse_detection": true,
               "region": [1, 2, 30, 40], "analyse": false, "stills": 5}),
        "seconds=20&fps=90&crop=true&reuse_detection=true&region=1,2,30,40&analyse=false&stills=5",
    );
    assert_eq!(r.seconds, 20);
    assert_eq!(r.fps, Some(90.0));
    assert!(r.crop && r.reuse_detection && !r.analyse);
    assert_eq!(r.stills, 5);
}

#[test]
fn query_spellings_equal_json() {
    // 1/0, on/off, yes/no and the `reuse` alias are query-only spellings.
    let want = same(
        json!({"crop": true, "reuse_detection": true}),
        "crop=true&reuse_detection=true",
    );
    for q in [
        "crop=1&reuse=1",
        "crop=on&reuse_detection=yes",
        "crop=true&reuse=true",
    ] {
        assert_eq!(via_query(q).unwrap(), want, "{q}");
    }
    let off = via_json(json!({"crop": false, "reuse_detection": false})).unwrap();
    assert_eq!(via_query("crop=0&reuse=off").unwrap(), off);
    // Region separators: spaces (as %20 or +) read like commas.
    let reg = via_json(json!({"region": [1, 2, 3, 4]})).unwrap();
    for q in [
        "region=1,2,3,4",
        "region=1%202%203%204",
        "region=1+2+3+4",
        "region=1,2,3,4,",
    ] {
        assert_eq!(via_query(q).unwrap(), reg, "{q}");
    }
    // An empty region means none.
    assert_eq!(via_query("region=").unwrap(), via_json(json!({})).unwrap());
}

#[test]
fn seconds_limits_same_error() {
    for s in [0u32, 61, 100, 4_000_000_000] {
        let e = same_err(json!({"seconds": s}), &format!("seconds={s}"));
        assert!(e.contains("1..60"), "{e}");
        assert!(e.contains(&s.to_string()), "{e}");
    }
    for s in [1u32, 2, 59, 60] {
        same(json!({"seconds": s}), &format!("seconds={s}"));
    }
}

#[test]
fn fps_limits_same_error() {
    for (v, q) in [
        (json!({"fps": 0}), "fps=0"),
        (json!({"fps": -5}), "fps=-5"),
        (json!({"fps": 240.5}), "fps=240.5"),
        (json!({"fps": 1000}), "fps=1000"),
    ] {
        let e = same_err(v, q);
        assert!(e.starts_with("fps must be above 0"), "{e}");
    }
    same(json!({"fps": 240}), "fps=240");
    same(json!({"fps": 0.5}), "fps=0.5");
}

#[test]
fn stills_limits_same_error() {
    let e = same_err(json!({"stills": 13}), "stills=13");
    assert!(e.contains("0..12"), "{e}");
    same(json!({"stills": 12}), "stills=12");
}

#[test]
fn screen_and_region_conflicts_same_error() {
    let e = same_err(json!({"screen": 0}), "screen=0");
    assert!(e.contains("counts from 1"), "{e}");
    let e = same_err(
        json!({"screen": 1, "region": [0, 0, 10, 10]}),
        "screen=1&region=0,0,10,10",
    );
    assert!(e.contains("conflict"), "{e}");
    let e = same_err(json!({"region": [10, 0, 5, 10]}), "region=10,0,5,10");
    assert!(e.contains("x1 > x0"), "{e}");
    let e = same_err(json!({"region": [0, 10, 5, 10]}), "region=0,10,5,10");
    assert!(e.contains("y1 > y0"), "{e}");
    let e = same_err(json!({"region": [-1, 0, 5, 10]}), "region=-1,0,5,10");
    assert!(e.contains("non-negative"), "{e}");
}

#[test]
fn first_error_wins_in_the_same_order() {
    // seconds is checked before fps, fps before region, region before stills.
    let e = same_err(
        json!({"seconds": 99, "fps": -1, "stills": 50}),
        "seconds=99&fps=-1&stills=50",
    );
    assert!(e.contains("seconds"), "{e}");
    let e = same_err(json!({"fps": -1, "stills": 50}), "fps=-1&stills=50");
    assert!(e.starts_with("fps"), "{e}");
}

#[test]
fn non_numeric_values_refused_on_both_paths() {
    for (v, q) in [
        (json!({"seconds": "abc"}), "seconds=abc"),
        (json!({"seconds": -3}), "seconds=-3"),
        (json!({"seconds": 2.5}), "seconds=2.5"),
        (json!({"fps": "fast"}), "fps=fast"),
        (json!({"stills": "many"}), "stills=many"),
        (json!({"screen": "left"}), "screen=left"),
        (json!({"crop": "maybe"}), "crop=maybe"),
        (json!({"seconds": null, "fps": [1]}), "fps=1&fps=2&fps=x"),
    ] {
        assert!(via_json(v.clone()).is_err(), "json {v}");
        assert!(via_query(q).is_err(), "query {q}");
    }
}

#[test]
fn malformed_region_refused_on_both_paths() {
    for (v, q) in [
        (json!({"region": [1, 2, 3]}), "region=1,2,3"),
        (json!({"region": [1, 2, 3, 4, 5]}), "region=1,2,3,4,5"),
        (json!({"region": ["a", "b", "c", "d"]}), "region=a,b,c,d"),
        (json!({"region": "1,2,3,4"}), "region=1,2,,x"),
    ] {
        assert!(via_json(v.clone()).is_err(), "json {v}");
        assert!(via_query(q).is_err(), "query {q}");
    }
    // The query path names the problem.
    let e = RecordParams::from_query("region=1,2,3").unwrap_err();
    assert!(e.contains("four numbers") && e.contains("got 3"), "{e}");
    let e = RecordParams::from_query("region=1,2,x,4").unwrap_err();
    assert!(e.contains("\"x\" is not a number"), "{e}");
}

#[test]
fn unknown_keys() {
    // Serde ignores unknown keys on both paths (no deny_unknown_fields), so a
    // typo is silently dropped rather than failing; pin that they agree.
    let a = via_json(json!({"seconds": 5, "secs": 9, "bogus": true})).unwrap();
    let b = via_query("seconds=5&secs=9&bogus=true").unwrap();
    assert_eq!(a, b);
    assert_eq!(a.seconds, 5);
}
