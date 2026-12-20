// SPDX-License-Identifier: MIT
//! config.json as config::Store::load reads it: the bytes are written to
//! <temp dir>/tailvision-fuzz-config-<pid>/config.json and loaded. A
//! config that loads must save and load again.
#![no_main]

use std::path::PathBuf;
use std::sync::OnceLock;

use libfuzzer_sys::fuzz_target;
use tailvision_fuzz::api::Store;

fn state_dir() -> &'static PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let d = std::env::temp_dir().join(format!("tailvision-fuzz-config-{}", std::process::id()));
        std::fs::create_dir_all(&d).expect("create the state dir");
        d
    })
}

fuzz_target!(|data: &[u8]| {
    let dir = state_dir();
    std::fs::write(dir.join("config.json"), data).expect("write config.json");
    let store = Store::new(dir);
    let Ok(cfg) = store.load() else { return };
    assert!(cfg.lens_lambda.is_none_or(f32::is_finite));
    assert!(cfg
        .camera_lock
        .as_ref()
        .and_then(|l| l.lens_position)
        .is_none_or(f32::is_finite));
    store.save(&cfg).expect("save a loaded config");
    let again = store.load().expect("load a saved config");
    assert_eq!(
        serde_json::to_value(&cfg).unwrap(),
        serde_json::to_value(&again).unwrap()
    );
});
