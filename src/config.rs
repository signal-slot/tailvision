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

/// config.json holds a key, a camera lock and one number: far below this.
const MAX_CONFIG_BYTES: u64 = 64 * 1024;

/// Bound on |lens_lambda|. calibrate_camera (lens.rs `measure`) searches
/// -0.30..=0.10 and the built-in estimate is -0.0365, so 1.0 leaves a wide
/// margin while rejecting inf (1e300 as f32) and values that make
/// `1 + lambda * r^2` degenerate.
const MAX_LENS_LAMBDA: f32 = 1.0;

impl Config {
    /// Drops values that cannot be real: a blank key (would be an empty
    /// bearer secret) and a non-finite or out-of-range lens_lambda.
    fn sanitize(&mut self) {
        if self.mcp_key.as_deref().is_some_and(|k| k.trim().is_empty()) {
            self.mcp_key = None;
        }
        if self
            .lens_lambda
            .is_some_and(|l| !l.is_finite() || l.abs() > MAX_LENS_LAMBDA)
        {
            self.lens_lambda = None;
        }
        // An f32 that overflowed on parse (1e39 -> inf) saves as null and
        // then fails to load; drop each non-finite lock field to None.
        if let Some(lock) = self.camera_lock.as_mut() {
            if lock.lens_position.is_some_and(|v| !v.is_finite()) {
                lock.lens_position = None;
            }
            if lock.gain.is_some_and(|v| !v.is_finite()) {
                lock.gain = None;
            }
            if lock
                .awb_gains
                .is_some_and(|(r, b)| !r.is_finite() || !b.is_finite())
            {
                lock.awb_gains = None;
            }
        }
    }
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
        use std::io::Read;
        let file = match std::fs::File::open(&self.path) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Config::default()),
            Err(e) => return Err(e).with_context(|| format!("read {}", self.path.display())),
        };
        let mut bytes = Vec::new();
        file.take(MAX_CONFIG_BYTES + 1)
            .read_to_end(&mut bytes)
            .with_context(|| format!("read {}", self.path.display()))?;
        // Treated like an unparsable file.
        if bytes.len() as u64 > MAX_CONFIG_BYTES {
            anyhow::bail!(
                "parse {}: larger than {MAX_CONFIG_BYTES} bytes",
                self.path.display()
            );
        }
        let mut config: Config = serde_json::from_slice(&bytes)
            .with_context(|| format!("parse {}", self.path.display()))?;
        config.sanitize();
        Ok(config)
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

/// The values `--camera` accepts. Anything else used to fall through to the
/// V4L2 backend silently; `check_camera` is what `main` should call to reject
/// it with a clear error. Valid on both boards (Pi: rpicam-still, LicheeRV
/// Nano: cvi-still; the still program is chosen by `--csi-still`, not here).
pub const CAMERA_CHOICES: [&str; 3] = ["auto", "csi", "uvc"];

/// Validate a `--camera` value, returning it unchanged.
// Not called from main.rs yet (outside this item's file scope): see the report.
#[allow(dead_code)]
pub fn check_camera(value: &str) -> Result<&str> {
    if CAMERA_CHOICES.contains(&value) {
        Ok(value)
    } else {
        anyhow::bail!(
            "unknown --camera value {value:?}: expected one of {}",
            CAMERA_CHOICES.join(", ")
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn check_camera_accepts_the_three_documented_values() {
        for v in ["auto", "csi", "uvc"] {
            assert_eq!(check_camera(v).unwrap(), v);
        }
    }

    #[test]
    fn check_camera_rejects_unknown_values_with_a_clear_error() {
        for v in ["foo", "", "CSI", "Auto", "csi ", "v4l2"] {
            let e = check_camera(v).unwrap_err().to_string();
            assert!(
                e.contains("--camera") && e.contains("auto, csi, uvc"),
                "{e}"
            );
        }
    }

    #[test]
    fn camera_choices_match_the_cli_help() {
        // Keep the help text in main.rs and the validator in step.
        let help = <crate::Cli as clap::CommandFactory>::command()
            .render_long_help()
            .to_string();
        for v in CAMERA_CHOICES {
            assert!(help.contains(v), "--help does not mention {v}");
        }
    }

    fn parse(args: &[&str]) -> Result<crate::Cli, clap::Error> {
        use clap::Parser;
        crate::Cli::try_parse_from(std::iter::once("tailvision").chain(args.iter().copied()))
    }

    #[test]
    fn csi_args_equals_form_takes_a_dash_value() {
        let c = parse(&["--csi-args=--hflip --vflip"]).unwrap();
        assert_eq!(c.csi_args, "--hflip --vflip");
    }

    #[test]
    fn csi_args_separate_form_with_a_dash_value_is_rejected() {
        // Deliberate clap behaviour (the value looks like a flag), not a bug:
        // the `=` form is the documented way. Pin it so a change is noticed.
        let e = parse(&["--csi-args", "--hflip"]).unwrap_err();
        assert_eq!(e.kind(), clap::error::ErrorKind::UnknownArgument);
    }

    #[test]
    fn csi_args_separate_form_works_for_a_plain_value() {
        assert_eq!(parse(&["--csi-args", "x"]).unwrap().csi_args, "x");
    }

    #[test]
    fn camera_flag_defaults_to_auto_and_passes_the_validator() {
        let c = parse(&[]).unwrap();
        assert_eq!(c.camera, "auto");
        assert!(check_camera(&c.camera).is_ok());
        for v in CAMERA_CHOICES {
            let c = parse(&["--camera", v]).unwrap();
            assert!(check_camera(&c.camera).is_ok());
        }
    }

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
    fn blank_mcp_key_loads_as_none() {
        for k in ["", " ", r" \t\n "] {
            let d = TempDir::new();
            d.write(format!(r#"{{"mcp_key":"{k}"}}"#).as_bytes());
            assert!(Store::new(&d.0).load().unwrap().mcp_key.is_none(), "{k:?}");
        }
    }

    #[test]
    fn lens_lambda_out_of_range_is_dropped() {
        for v in ["1e300", "-1e300", "1.5", "-1.5", "3.5e38", "-1e39"] {
            let d = TempDir::new();
            d.write(format!(r#"{{"mcp_key":"k","lens_lambda":{v}}}"#).as_bytes());
            let c = Store::new(&d.0).load().unwrap();
            assert!(c.lens_lambda.is_none(), "{v}");
            assert_eq!(c.mcp_key.as_deref(), Some("k"));
        }
    }

    #[test]
    fn lens_lambda_in_range_is_kept() {
        for (v, want) in [
            ("-0.0365", -0.0365f32),
            ("0", 0.0),
            ("0.1", 0.1),
            ("-1.0", -1.0),
        ] {
            let d = TempDir::new();
            d.write(format!(r#"{{"lens_lambda":{v}}}"#).as_bytes());
            assert_eq!(Store::new(&d.0).load().unwrap().lens_lambda, Some(want));
        }
    }

    #[test]
    fn oversized_file_is_a_parse_error() {
        let d = TempDir::new();
        let mut big = br#"{"mcp_key":"k","pad":""#.to_vec();
        big.resize(MAX_CONFIG_BYTES as usize + 10, b'a');
        big.extend_from_slice(br#""}"#);
        d.write(&big);
        let e = Store::new(&d.0).load().unwrap_err();
        assert!(format!("{e:#}").contains("parse"), "{e:#}");
    }

    #[test]
    fn file_just_under_the_cap_loads() {
        let d = TempDir::new();
        let mut f = br#"{"mcp_key":"k","pad":""#.to_vec();
        f.resize(MAX_CONFIG_BYTES as usize - 2, b'a');
        f.extend_from_slice(br#""}"#);
        assert_eq!(f.len() as u64, MAX_CONFIG_BYTES);
        d.write(&f);
        assert_eq!(
            Store::new(&d.0).load().unwrap().mcp_key.as_deref(),
            Some("k")
        );
    }

    #[test]
    fn file_one_byte_over_the_cap_is_rejected_even_when_the_prefix_is_valid() {
        // Valid JSON padded with trailing whitespace: only the size check can
        // reject it (a read truncated at the cap would still parse).
        let d = TempDir::new();
        let mut f = br#"{"mcp_key":"k"}"#.to_vec();
        f.resize(65_537, b' '); // the documented 64 KiB cap, spelled out
        d.write(&f);
        let e = Store::new(&d.0).load().unwrap_err();
        assert!(format!("{e:#}").contains("larger than"), "{e:#}");
    }

    #[test]
    fn the_cap_is_64_kib() {
        // Pins the constant itself: the other cap tests are written in terms of it.
        assert_eq!(MAX_CONFIG_BYTES, 65_536);
    }

    #[test]
    fn open_errors_other_than_not_found_are_read_errors() {
        // state_dir is a regular file, so opening <file>/config.json fails with
        // ENOTDIR, which must not be mistaken for "no config yet".
        let d = TempDir::new();
        std::fs::create_dir_all(&d.0).unwrap();
        let f = d.0.join("plain");
        std::fs::write(&f, b"x").unwrap();
        let e = Store::new(&f).load().unwrap_err();
        assert!(format!("{e:#}").contains("read "), "{e:#}");
    }

    #[test]
    fn non_finite_awb_gain_in_either_channel_is_dropped() {
        // 1e39 overflows f32 to inf on parse.
        for gains in ["[1e39,2.0]", "[1.5,1e39]", "[1e39,1e39]"] {
            let d = TempDir::new();
            d.write(format!(r#"{{"camera_lock":{{"awb_gains":{gains}}}}}"#).as_bytes());
            let c = Store::new(&d.0).load().unwrap();
            assert_eq!(c.camera_lock.unwrap().awb_gains, None, "{gains}");
        }
        let d = TempDir::new();
        d.write(br#"{"camera_lock":{"awb_gains":[1.5,2.0]}}"#);
        let c = Store::new(&d.0).load().unwrap();
        assert_eq!(c.camera_lock.unwrap().awb_gains, Some((1.5, 2.0)));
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
