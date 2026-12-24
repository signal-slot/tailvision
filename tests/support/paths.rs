// SPDX-License-Identifier: MIT
//! Where integration tests find the binaries and the checkout.
//!
//! `env!("CARGO_BIN_EXE_*")` and `env!("CARGO_MANIFEST_DIR")` are host paths
//! baked in at compile time, so a test executable copied to a board cannot
//! find either. Three variables override them at run time; each counts only
//! when set and non-empty:
//!
//! - `TAILVISION_BIN`: the tailvision server binary (same name as
//!   deploy/lichee/S96tailvision and fuzz/src/lib.rs use).
//! - `TAILVISION_FAKE_CVI_STILL`: the `fake_cvi_still` test binary.
//! - `TAILVISION_TEST_ROOT`: the checkout root (deploy/, README files,
//!   tests/fixtures, fuzz/seeds).
//!
//! tools/native-test-run sets them for a board run; on a host they are unset
//! and the compile-time paths apply, so behaviour is unchanged.
//!
//! Include with `#[path = "support/paths.rs"] mod paths;`.
#![allow(dead_code)]

use std::ffi::OsString;
use std::path::PathBuf;

/// `value` when it is set and non-empty, else `fallback`.
fn pick(value: Option<OsString>, fallback: &str) -> PathBuf {
    match value {
        Some(v) if !v.is_empty() => PathBuf::from(v),
        _ => PathBuf::from(fallback),
    }
}

fn from_env(name: &str, fallback: &str) -> PathBuf {
    pick(std::env::var_os(name), fallback)
}

/// The checkout root: `$TAILVISION_TEST_ROOT`, else the manifest dir.
pub fn repo_root() -> PathBuf {
    from_env("TAILVISION_TEST_ROOT", env!("CARGO_MANIFEST_DIR"))
}

/// A path inside the checkout.
pub fn repo(rel: &str) -> PathBuf {
    repo_root().join(rel)
}

/// The server binary: `$TAILVISION_BIN`, else the one cargo built.
pub fn tailvision_bin() -> PathBuf {
    from_env("TAILVISION_BIN", env!("CARGO_BIN_EXE_tailvision"))
}

/// The fake cvi-still: `$TAILVISION_FAKE_CVI_STILL`, else the cargo build.
pub fn fake_cvi_still_bin() -> PathBuf {
    from_env(
        "TAILVISION_FAKE_CVI_STILL",
        env!("CARGO_BIN_EXE_fake_cvi_still"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn override_wins_when_non_empty() {
        assert_eq!(pick(Some("/x/bin".into()), "/b"), PathBuf::from("/x/bin"));
    }

    #[test]
    fn unset_or_empty_falls_back() {
        assert_eq!(pick(None, "/b"), PathBuf::from("/b"));
        assert_eq!(pick(Some(OsString::new()), "/b"), PathBuf::from("/b"));
    }

    #[test]
    fn repo_joins_under_the_root() {
        // Only the join is checked; the root itself depends on the env.
        assert_eq!(repo("a/b"), repo_root().join("a/b"));
    }
}
