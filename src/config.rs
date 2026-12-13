//! Persisted settings (currently just the access key) in the state directory.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Config {
    /// Bearer token for /mcp and /shot.jpg, and Basic-auth password for the setup page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mcp_key: Option<String>,
    /// Fixed focus / exposure / white balance for the CSI camera, from the
    /// setup page's "Calibrate" or the calibrate_camera tool. None = automatic.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera_lock: Option<crate::libcamera::CameraLock>,
    /// Barrel distortion of a wide-angle CSI module as calibrate_camera
    /// measured it. None = the built-in estimate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lens_lambda: Option<f32>,
}

pub struct Store {
    path: PathBuf,
}

impl Store {
    pub fn new(state_dir: &Path) -> Self {
        Self {
            path: state_dir.join("config.json"),
        }
    }

    pub fn load(&self) -> Result<Config> {
        match std::fs::read(&self.path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .with_context(|| format!("parse {}", self.path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
            Err(e) => Err(e).with_context(|| format!("read {}", self.path.display())),
        }
    }

    pub fn save(&self, config: &Config) -> Result<()> {
        use std::io::Write;
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir).with_context(|| format!("create {}", dir.display()))?;
        }
        let tmp = self.path.with_extension("json.tmp");
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&tmp)
            .with_context(|| format!("write {}", tmp.display()))?;
        // `mode` only applies when the file is created; a stale temp file
        // left by a crash may be more permissive.
        f.set_permissions(std::fs::Permissions::from_mode(0o600))?;
        f.write_all(&serde_json::to_vec_pretty(config)?)?;
        f.sync_all()?;
        std::fs::rename(&tmp, &self.path)
            .with_context(|| format!("rename to {}", self.path.display()))
    }
}

/// 48 hex characters from the kernel's RNG.
pub fn generate_key() -> Result<String> {
    let mut buf = [0u8; 24];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| std::io::Read::read_exact(&mut f, &mut buf))
        .context("read /dev/urandom")?;
    Ok(buf.iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A fresh, unique directory under the system temp dir, removed on drop.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static N: AtomicUsize = AtomicUsize::new(0);
            let n = N.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir()
                .join(format!("tailvision-config-test-{}-{n}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            Self(dir)
        }
        fn file(&self) -> PathBuf {
            self.0.join("config.json")
        }
        fn write(&self, content: &[u8]) {
            std::fs::create_dir_all(&self.0).unwrap();
            std::fs::write(self.file(), content).unwrap();
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn default_is_all_none() {
        let c = Config::default();
        assert!(c.mcp_key.is_none() && c.camera_lock.is_none() && c.lens_lambda.is_none());
    }

    #[test]
    fn store_path_is_config_json_in_state_dir() {
        let s = Store::new(Path::new("/var/lib/tailvision"));
        assert_eq!(s.path, Path::new("/var/lib/tailvision/config.json"));
    }

    #[test]
    fn missing_file_and_missing_dir_give_defaults() {
        let d = TempDir::new();
        assert!(Store::new(&d.0).load().unwrap().mcp_key.is_none());
        std::fs::create_dir_all(&d.0).unwrap();
        assert!(Store::new(&d.0).load().unwrap().mcp_key.is_none());
    }

    #[test]
    fn empty_object_gives_defaults() {
        let d = TempDir::new();
        d.write(b"{}");
        let c = Store::new(&d.0).load().unwrap();
        assert!(c.mcp_key.is_none() && c.camera_lock.is_none() && c.lens_lambda.is_none());
    }

    #[test]
    fn empty_file_is_a_parse_error() {
        let d = TempDir::new();
        d.write(b"");
        let e = Store::new(&d.0).load().unwrap_err();
        assert!(format!("{e:#}").contains("parse"), "{e:#}");
    }

    #[test]
    fn malformed_input_is_an_error_not_defaults() {
        for bad in [
            &b"not json"[..],
            b"{",
            b"null",
            br#"{"mcp_key": 5}"#,
            br#"{"lens_lambda": "x"}"#,
            br#"{"camera_lock": 3}"#,
            br#"{"camera_lock": {"shutter_us": -1}}"#,
            &[0xff, 0xfe, 0x00],
        ] {
            let d = TempDir::new();
            d.write(bad);
            assert!(Store::new(&d.0).load().is_err(), "{:?}", bad);
        }
    }

    #[test]
    fn whitespace_and_trailing_newline_are_fine() {
        let d = TempDir::new();
        d.write(b"\n  {\n\t\"mcp_key\" : \"abc\" \n}\n\n");
        assert_eq!(
            Store::new(&d.0).load().unwrap().mcp_key.as_deref(),
            Some("abc")
        );
    }

    #[test]
    fn unknown_keys_are_ignored() {
        let d = TempDir::new();
        d.write(br#"{"mcp_key":"k","future":{"a":[1,2]},"lens_lambda":0.25}"#);
        let c = Store::new(&d.0).load().unwrap();
        assert_eq!(c.mcp_key.as_deref(), Some("k"));
        assert_eq!(c.lens_lambda, Some(0.25));
    }

    #[test]
    fn null_values_mean_none() {
        let d = TempDir::new();
        d.write(br#"{"mcp_key":null,"camera_lock":null,"lens_lambda":null}"#);
        let c = Store::new(&d.0).load().unwrap();
        assert!(c.mcp_key.is_none() && c.camera_lock.is_none() && c.lens_lambda.is_none());
    }

    #[test]
    fn camera_lock_partial_fields() {
        let d = TempDir::new();
        d.write(br#"{"camera_lock":{"shutter_us":8000,"awb_gains":[1.5,2.0]}}"#);
        let lock = Store::new(&d.0).load().unwrap().camera_lock.unwrap();
        assert_eq!(lock.shutter_us, Some(8000));
        assert_eq!(lock.awb_gains, Some((1.5, 2.0)));
        assert_eq!(lock.lens_position, None);
        assert_eq!(lock.gain, None);
    }

    #[test]
    fn roundtrip_full() {
        let d = TempDir::new();
        let store = Store::new(&d.0);
        let key = generate_key().unwrap();
        let cfg = Config {
            mcp_key: Some(key.clone()),
            camera_lock: Some(crate::libcamera::CameraLock {
                lens_position: Some(2.5),
                shutter_us: Some(10_000),
                gain: Some(1.25),
                awb_gains: Some((1.5, 1.75)),
            }),
            lens_lambda: Some(-0.125),
        };
        store.save(&cfg).unwrap();
        let back = store.load().unwrap();
        assert_eq!(back.mcp_key.as_deref(), Some(key.as_str()));
        assert_eq!(back.camera_lock, cfg.camera_lock);
        assert_eq!(back.lens_lambda, Some(-0.125));
    }

    #[test]
    fn save_creates_missing_dirs_and_leaves_no_tmp() {
        let d = TempDir::new();
        let nested = d.0.join("a/b");
        let store = Store::new(&nested);
        store.save(&Config::default()).unwrap();
        assert!(nested.join("config.json").is_file());
        assert!(!nested.join("config.json.tmp").exists());
    }

    #[test]
    fn save_omits_none_fields_and_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let d = TempDir::new();
        let store = Store::new(&d.0);
        store.save(&Config::default()).unwrap();
        let text = std::fs::read_to_string(d.file()).unwrap();
        assert_eq!(text.trim(), "{}");
        let mode = std::fs::metadata(d.file()).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn save_overwrites_and_clears() {
        let d = TempDir::new();
        let store = Store::new(&d.0);
        store
            .save(&Config {
                mcp_key: Some("one".into()),
                lens_lambda: Some(1.0),
                ..Default::default()
            })
            .unwrap();
        store
            .save(&Config {
                mcp_key: Some("two".into()),
                ..Default::default()
            })
            .unwrap();
        let c = store.load().unwrap();
        assert_eq!(c.mcp_key.as_deref(), Some("two"));
        assert!(c.lens_lambda.is_none());
    }

    #[cfg(unix)]
    #[test]
    fn save_tightens_permissive_existing_files() {
        use std::os::unix::fs::PermissionsExt;
        let d = TempDir::new();
        d.write(b"{}");
        let tmp = d.0.join("config.json.tmp");
        std::fs::write(&tmp, "stale").unwrap();
        for p in [d.file(), tmp] {
            std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o644)).unwrap();
        }
        Store::new(&d.0).save(&Config::default()).unwrap();
        let mode = std::fs::metadata(d.file()).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn save_replaces_a_stale_tmp_file() {
        let d = TempDir::new();
        d.write(b"{}");
        std::fs::write(
            d.0.join("config.json.tmp"),
            "garbage that is much longer than the real file".repeat(10),
        )
        .unwrap();
        let store = Store::new(&d.0);
        store
            .save(&Config {
                mcp_key: Some("k".into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(store.load().unwrap().mcp_key.as_deref(), Some("k"));
    }

    #[test]
    fn load_of_a_directory_is_a_read_error() {
        let d = TempDir::new();
        std::fs::create_dir_all(d.file()).unwrap();
        let e = Store::new(&d.0).load().unwrap_err();
        assert!(format!("{e:#}").contains("read"), "{e:#}");
    }

    #[test]
    fn save_fails_when_state_dir_is_a_file() {
        let d = TempDir::new();
        d.write(b"{}");
        assert!(Store::new(&d.file()).save(&Config::default()).is_err());
    }

    #[test]
    fn generate_key_is_48_lowercase_hex_and_unique() {
        let a = generate_key().unwrap();
        let b = generate_key().unwrap();
        assert_eq!(a.len(), 48);
        assert!(
            a.bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
        );
        assert_ne!(a, b);
    }
}
