// SPDX-License-Identifier: MIT
//! fuzz/fuzz_targets/config_load.rs: config.json through Store::load, and
//! a config that loads saves and loads again unchanged.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::support::seeds;
use crate::config::Store;

/// A fresh state dir under the temp dir, removed on drop.
struct Dir(PathBuf);

impl Dir {
    fn new() -> Self {
        static N: AtomicUsize = AtomicUsize::new(0);
        let d = std::env::temp_dir().join(format!(
            "tailvision-fuzzreg-config-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&d).unwrap();
        Dir(d)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn run(data: &[u8]) {
    let dir = Dir::new();
    std::fs::write(dir.0.join("config.json"), data).unwrap();
    let store = Store::new(&dir.0);
    let Ok(cfg) = store.load() else { return };
    store.save(&cfg).expect("save a loaded config");
    let again = store.load().expect("load a saved config");
    assert_eq!(
        serde_json::to_value(&cfg).unwrap(),
        serde_json::to_value(&again).unwrap()
    );
}

#[test]
fn seeds_pass() {
    for (name, data) in seeds("config_load") {
        eprintln!("seed {name}");
        run(&data);
    }
}

/// Found by the config_load run at c24e56c (crash-09a360...): a finite-looking
/// literal that overflows f32 (-919e99) is read as -inf, so `load` accepts it.
/// `save` writes it as `null` and the saved file no longer loads
/// (`invalid type: null, expected f32`). Stack: fuzz_targets/config_load.rs:34
/// `load a saved config` expect() panic, via Store::save -> Store::load.
/// Minimised input: {"camera_lock":{"awb_gains":[1,-1e99]}}
#[test]
fn overflowing_awb_gain_does_not_poison_saved_config() {
    run(br#"{"camera_lock":{"awb_gains":[1,-1e99]}}"#);
}

#[test]
fn overflowing_gain_and_lens_position_are_dropped() {
    for json in [
        &br#"{"camera_lock":{"gain":1e39,"shutter_us":100}}"#[..],
        br#"{"camera_lock":{"lens_position":-1e39}}"#,
        br#"{"camera_lock":{"gain":2.0,"awb_gains":[1.5,1e39]}}"#,
    ] {
        run(json);
        let dir = Dir::new();
        std::fs::write(dir.0.join("config.json"), json).unwrap();
        let cfg = Store::new(&dir.0).load().unwrap();
        let l = cfg.camera_lock.unwrap();
        assert!(l.gain.is_none_or(f32::is_finite));
        assert!(l.lens_position.is_none());
        assert!(
            l.awb_gains
                .is_none_or(|(r, b)| r.is_finite() && b.is_finite())
        );
    }
}

/// Worst seed shapes: huge numbers, NaN-like strings, deep nesting.
#[test]
fn edge_shapes_do_not_panic() {
    let deep = format!("{}1{}", "[".repeat(10_000), "]".repeat(10_000));
    let deep_obj = format!("{}1{}", r#"{"a":"#.repeat(500), "}".repeat(500));
    let cases: Vec<Vec<u8>> = vec![
        br#"{"lens_lambda":1e999}"#.to_vec(),
        br#"{"lens_lambda":-1e999}"#.to_vec(),
        br#"{"lens_lambda":"NaN"}"#.to_vec(),
        br#"{"lens_lambda":1e-999}"#.to_vec(),
        br#"{"lens_lambda":340282350000000000000000000000000000000}"#.to_vec(),
        br#"{"mcp_key":"   "}"#.to_vec(),
        br#"{"camera_lock":{"shutter_us":4294967296}}"#.to_vec(),
        br#"{"camera_lock":{"shutter_us":-1,"gain":"NaN"}}"#.to_vec(),
        format!(r#"{{"x":{deep}}}"#).into_bytes(),
        deep_obj.into_bytes(),
        vec![0xff, 0xfe, 0x00],
        Vec::new(),
    ];
    for c in cases {
        let dir = Dir::new();
        std::fs::write(dir.0.join("config.json"), &c).unwrap();
        if let Ok(cfg) = Store::new(&dir.0).load() {
            assert!(cfg.lens_lambda.is_none_or(f32::is_finite));
        }
    }
}
