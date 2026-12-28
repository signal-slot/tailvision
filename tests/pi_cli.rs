//! Command-line checks of the built binary: the options a Pi deployment relies
//! on, the boot-file defaults, unknown-option handling and the service unit's
//! flags. Nothing is started: no server, no root, no network, no device.

use std::process::{Command, Output};

#[path = "support/paths.rs"]
mod paths;

fn run(args: &[&str]) -> Output {
    Command::new(paths::tailvision_bin())
        .args(args)
        .output()
        .expect("run tailvision")
}

fn help() -> String {
    let out = run(&["--help"]);
    assert!(out.status.success(), "--help failed: {out:?}");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn help_lists_pi_options() {
    let h = help();
    for opt in [
        "--bind",
        "--device",
        "--state-dir",
        "--wifi-iface",
        "--hotspot-after",
        "--hotspot-retry",
        "--hotspot-password",
        "--hotspot-password-file",
        "--wifi-country",
        "--wifi-country-file",
        "--status-file",
        "--hotspot",
        "--no-hotspot",
        "--led",
        "--no-led",
        "--camera",
        "--csi-settle-ms",
        "--csi-still",
        "--csi-args",
        "--csi-hang-limit-s",
        "--lens-lambda",
        "--no-gadget",
        "--usb-ethernet",
        "--usb-ethernet-file",
        "--usb-console",
        "--usb-console-file",
        "--no-usb-setup",
    ] {
        assert!(
            h.lines().any(|l| l.contains(&format!("{opt} "))
                || l.trim_end().ends_with(opt)
                || l.contains(&format!("{opt},"))),
            "{opt} missing from --help:\n{h}"
        );
    }
}

#[test]
fn boot_file_defaults_name_the_files() {
    let h = help();
    for name in [
        "hotspot-password",
        "wifi-country",
        "tailvision-status.txt",
        "usb-ethernet",
        "usb-console",
    ] {
        let ok = ["/boot/firmware/", "/boot/"]
            .iter()
            .any(|p| h.contains(&format!("[default: {p}{name}]")));
        assert!(ok, "no boot default for {name} in --help:\n{h}");
    }
}

#[test]
fn unknown_option_fails_with_usage() {
    let out = run(&["--no-such-option"]);
    assert!(!out.status.success());
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("unexpected argument"), "{err}");
    assert!(err.contains("Usage:"), "{err}");
}

#[test]
fn version_runs_if_defined() {
    let out = run(&["--version"]);
    if out.status.success() {
        let s = String::from_utf8_lossy(&out.stdout);
        assert!(s.starts_with("tailvision"), "{s}");
    } else {
        // Not defined: clap rejects it like any unknown option.
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains("unexpected argument"), "{err}");
    }
}

#[test]
fn service_unit_flags_exist() {
    let unit =
        std::fs::read_to_string(paths::repo("deploy/tailvision.service")).expect("read unit");
    let h = help();
    for line in unit.lines().filter(|l| l.starts_with("ExecStart=")) {
        for tok in line.split_whitespace().filter(|t| t.starts_with("--")) {
            let flag = tok.split('=').next().unwrap();
            assert!(h.contains(flag), "unit passes {flag}, not in --help");
        }
    }
    assert!(unit.contains("ExecStart="), "no ExecStart in unit");
}
