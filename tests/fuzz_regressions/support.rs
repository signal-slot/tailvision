// SPDX-License-Identifier: MIT
//! Shared helpers: the seed corpus of a target, and the real binary on
//! loopback through the fuzz crate's own child-process helper.

use std::path::{Path, PathBuf};

#[path = "../../fuzz/src/child.rs"]
pub mod child;

pub use child::Server;

/// The tailvision binary cargo built for this test.
pub const BIN: &str = env!("CARGO_BIN_EXE_tailvision");

/// The files of fuzz/seeds/<target>/, sorted by name: (name, bytes).
pub fn seeds(target: &str) -> Vec<(String, Vec<u8>)> {
    let dir: PathBuf = [env!("CARGO_MANIFEST_DIR"), "fuzz", "seeds", target]
        .iter()
        .collect();
    let mut out: Vec<(String, Vec<u8>)> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("read {}: {e}", dir.display()))
        .map(|e| e.expect("seed entry").path())
        .filter(|p| p.is_file())
        .map(|p| {
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            let data = std::fs::read(&p).unwrap();
            (name, data)
        })
        .collect();
    out.sort();
    assert!(!out.is_empty(), "no seeds in {}", dir.display());
    out
}

/// A server for one test; `tag` keeps the state dirs of tests apart.
pub fn server(tag: &str) -> Server {
    Server::start(Path::new(BIN), tag)
}
