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
