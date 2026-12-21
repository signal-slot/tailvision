// SPDX-License-Identifier: MIT
//! `GET /record.mp4` query handling: defaults, limits, regions, booleans, fps
//! clamping and unknown keys. No camera needed.
//!
//! These test `src/record_params.rs` (`from_query` + `validate` + `clamp_fps`),
//! the shared parser meant for both the MCP tool and the route. At the time of
//! writing `src/main.rs` still has its own private `RecordParams::from_query`
//! (not yet wired to this module), so the route itself is only checked by the
//! source-level case at the bottom.

#[path = "../src/record_params.rs"]
mod record_params;

use record_params::{RecordParams, RecordRequest, clamp_fps};

fn req(q: &str) -> Result<RecordRequest, String> {
    RecordParams::from_query(q)?.validate()
}

#[test]
fn default_seconds_and_options() {
    for q in ["", "unrelated=1"] {
        let r = req(q).unwrap_or_else(|e| panic!("{q:?}: {e}"));
        assert_eq!(r.seconds, 10, "{q:?}");
        assert_eq!(r.fps, None);
        assert!(!r.crop && !r.reuse_detection && r.analyse);
        assert_eq!((r.screen, r.region), (None, None));
    }
}

#[test]
#[ignore = "bug: record_params.rs rejects an empty value (seconds=, crop=) with 'cannot parse integer from empty string'; the current route and /screen.jpg treat it as absent"]
fn empty_values_mean_default() {
    for q in ["seconds=", "crop=&fps=", "region=&screen="] {
        let r = req(q).unwrap_or_else(|e| panic!("{q:?}: {e}"));
        assert_eq!(r.seconds, 10, "{q:?}");
    }
}

#[test]
fn seconds_inside_range_accepted() {
    for s in [1, 2, 10, 59, 60] {
        assert_eq!(req(&format!("seconds={s}")).unwrap().seconds, s);
    }
}

#[test]
fn seconds_outside_range_rejected_with_clear_message() {
    for s in ["0", "61", "600", "4294967295"] {
        let e = req(&format!("seconds={s}")).unwrap_err();
        assert!(e.contains("seconds must be 1..60"), "{s}: {e}");
        assert!(e.contains(s), "message names the value: {e}");
    }
}

#[test]
fn seconds_not_a_whole_number_rejected() {
    for s in ["abc", "-3", "2.5", "1e1", "10s", "0x10", "99999999999"] {
        let e = req(&format!("seconds={s}")).unwrap_err();
        assert!(e.contains("bad query value"), "{s}: {e}");
    }
}

#[test]
fn am62p_region_parses() {
    let r = req("region=1080,280,1600,790").unwrap();
    assert_eq!(r.region, Some([1080.0, 280.0, 1600.0, 790.0]));
    // Spaces and a percent-encoded comma are the same list; decimals are fine.
    for q in [
        "region=1080%2C280%2C1600%2C790",
        "region=1080+280+1600+790",
        "region=1080.0,280.5,1600,790",
    ] {
        assert!(req(q).unwrap().region.is_some(), "{q}");
    }
    assert_eq!(req("region=").unwrap().region, None);
}

#[test]
fn malformed_regions_rejected_with_clear_message() {
    for (q, want) in [
        ("region=1,2,3", "four numbers"),
        ("region=1,2,3,4,5", "four numbers"),
        ("region=a,b,c,d", "is not a number"),
        ("region=1,2,x,4", "\"x\" is not a number"),
        ("region=-1,0,10,10", "non-negative"),
        ("region=0,0,nan,10", "non-negative"),
        ("region=0,0,inf,10", "non-negative"),
        ("region=100,100,50,200", "x1 > x0"),
        ("region=100,100,200,100", "y1 > y0"),
        ("region=10,10,10,20", "x1 > x0"),
    ] {
        let e = req(q).unwrap_err();
        assert!(e.contains(want), "{q}: {e}");
    }
}

#[test]
fn screen_and_region_conflict_and_screen_zero() {
    let e = req("screen=2&region=1,2,3,4").unwrap_err();
    assert!(e.contains("conflict"), "{e}");
    assert_eq!(req("screen=2").unwrap().screen, Some(2));
    assert!(req("screen=0").unwrap_err().contains("counts from 1"));
    assert!(req("screen=x").is_err());
}

#[test]
fn crop_and_other_flags() {
    for (v, want) in [
        ("1", true),
        ("true", true),
        ("on", true),
        ("yes", true),
        ("0", false),
        ("false", false),
        ("off", false),
        ("no", false),
    ] {
        assert_eq!(req(&format!("crop={v}")).unwrap().crop, want, "crop={v}");
        assert_eq!(req(&format!("analyse={v}")).unwrap().analyse, want);
        assert_eq!(
            req(&format!("reuse_detection={v}"))
                .unwrap()
                .reuse_detection,
            want
        );
        assert_eq!(req(&format!("reuse={v}")).unwrap().reuse_detection, want);
    }
    for bad in ["maybe", "2", "TRUE", "-1"] {
        assert!(req(&format!("crop={bad}")).is_err(), "crop={bad}");
    }
    // reuse_detection wins over the alias.
    assert!(!req("reuse_detection=0&reuse=1").unwrap().reuse_detection);
}

#[test]
fn fps_validation() {
    assert_eq!(req("fps=60").unwrap().fps, Some(60.0));
    assert_eq!(req("fps=240").unwrap().fps, Some(240.0));
    for bad in ["0", "-5", "241", "1000", "nan", "inf"] {
        let e = req(&format!("fps={bad}")).unwrap_err();
        assert!(
            e.contains("fps must be above 0 and at most 240"),
            "{bad}: {e}"
        );
    }
    assert!(req("fps=fast").is_err());
}

#[test]
fn fps_above_mode_maximum_is_clamped_and_reported() {
    let modes = [15.0, 30.0, 60.0, 120.0];
    // Above the fastest mode: clamped, with a note saying what was used.
    let c = clamp_fps(Some(240.0), &modes).unwrap();
    assert_eq!(c.fps, 120.0);
    let note = c.note.expect("clamping is reported");
    assert!(note.contains("240") && note.contains("120"), "{note}");
    // Not asked: the fastest, no note.
    let c = clamp_fps(None, &modes).unwrap();
    assert_eq!((c.fps, c.note), (120.0, None));
    // Exact mode: no note.
    assert_eq!(clamp_fps(Some(30.0), &modes).unwrap().note, None);
    // Between modes: never faster than asked.
    let c = clamp_fps(Some(45.0), &modes).unwrap();
    assert_eq!(c.fps, 30.0);
    assert!(c.note.is_some());
    // Below the slowest: the slowest, reported.
    let c = clamp_fps(Some(5.0), &modes).unwrap();
    assert_eq!(c.fps, 15.0);
    assert!(c.note.is_some());
    // No modes: nothing to pick.
    assert!(clamp_fps(Some(30.0), &[]).is_none());
}

#[test]
fn stills_limits() {
    assert_eq!(req("stills=0").unwrap().stills, 0);
    assert_eq!(req("stills=12").unwrap().stills, 12);
    assert!(
        req("stills=13")
            .unwrap_err()
            .contains("stills must be 0..12")
    );
}

#[test]
fn unknown_parameters_are_ignored() {
    // No deny_unknown_fields: a typo is silently dropped (documented here so a
    // change to reject them is a deliberate one). Misspelt `secs` therefore
    // records the default 10 s.
    let r = req("secs=5&bogus=1&seconds=7").unwrap();
    assert_eq!(r.seconds, 7);
    assert_eq!(req("secs=5").unwrap().seconds, 10);
    // `full_exposure` and `min_area_ratio` are main.rs's route options, but
    // the shared parser does not know them yet.
    assert_eq!(
        req("full_exposure=0&min_area_ratio=0.2").unwrap(),
        req("").unwrap()
    );
}

#[test]
fn first_error_is_the_range_error() {
    let e = req("seconds=0&fps=-1&region=1,2").unwrap_err();
    // region is parsed before validate, so its error comes first.
    assert!(e.contains("four numbers"), "{e}");
    let e = req("seconds=0&fps=-1").unwrap_err();
    assert!(e.contains("seconds"), "{e}");
}

#[test]
#[ignore = "bug: src/main.rs HttpError turns every query error (seconds=61, region=1,2) into 500 Internal Server Error; a bad request should be 400"]
fn route_answers_bad_query_with_400() {
    let main = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/main.rs"))
        .expect("read src/main.rs");
    let at = main.find("impl IntoResponse for HttpError").unwrap();
    let body = &main[at..main[at..].find("\n}\n").map_or(main.len(), |n| at + n)];
    assert!(
        body.contains("BAD_REQUEST"),
        "HttpError has no 400 path:\n{body}"
    );
}

#[test]
#[ignore = "bug: src/main.rs record_mp4 uses its own RecordParams::from_query, which does not check region order/negatives, stills, screen=0 or accept alias rules of record_params.rs; wire the shared parser (record-wire)"]
fn route_uses_the_shared_parser() {
    let main = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/main.rs"))
        .expect("read src/main.rs");
    assert!(
        main.contains("mod record_params"),
        "main.rs does not use record_params"
    );
}
