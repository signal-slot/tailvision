// SPDX-License-Identifier: MIT
//! Offline check of the USB console (ttyGS0) login that
//! deploy/build-image-lichee.sh puts into the LicheeRV Nano image's
//! /etc/inittab. The script is only parsed: its `acm_line` assignment is
//! evaluated by bash, nothing is run, and no network, root or device is used.

#[path = "support/paths.rs"]
mod paths;

use std::process::Command;

fn script() -> String {
    std::fs::read_to_string(paths::repo_root().join("deploy/build-image-lichee.sh")).unwrap()
}

/// The acm inittab line the image ends up with, or None without bash.
fn acm_line() -> Option<String> {
    let ok = Command::new("bash")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !ok {
        eprintln!("skipped: bash is not installed");
        return None;
    }
    let assign: Vec<String> = script()
        .lines()
        .filter(|l| l.starts_with("acm_line="))
        .map(str::to_string)
        .collect();
    assert_eq!(
        assign.len(),
        1,
        "exactly one acm_line assignment: {assign:?}"
    );
    let out = Command::new("bash")
        .arg("-c")
        .arg(format!("{}\nprintf '%s' \"$acm_line\"", assign[0]))
        .output()
        .unwrap();
    assert!(out.status.success());
    Some(String::from_utf8(out.stdout).unwrap())
}

#[test]
fn one_acm_line_that_waits_for_the_port_and_runs_getty_on_it() {
    let Some(line) = acm_line() else { return };
    assert!(line.starts_with("acm::respawn:"), "{line}");
    assert_eq!(line.matches("acm::").count(), 1, "{line}");
    // The wait comes first, as a script of its own (see the length test).
    assert!(
        line.contains(
            "\"/etc/ttyGS0_wait.sh; test -e /boot/usb-console && exec /sbin/getty -L ttyGS0 "
        ),
        "{line}"
    );
    let wait =
        std::fs::read_to_string(paths::repo_root().join("deploy/lichee/ttyGS0_wait.sh")).unwrap();
    assert!(wait.starts_with("#!/bin/sh\n"), "{wait}");
    let cmds: Vec<&str> = wait
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();
    // Without /boot/usb-console the port is tailvision's setup console: the
    // getty must keep off it.
    assert_eq!(
        cmds,
        ["while [ ! -e /dev/ttyGS0 ] || [ ! -e /boot/usb-console ]; do sleep 5; done"],
        "the wait script only waits"
    );
    assert!(
        script().matches("awk -v l=\"$acm_line\"").count() == 1,
        "the line replaces the stock acm entry"
    );
}

/// sysvinit (the board's init) drops an inittab line whose command is longer
/// than 127 characters: a 149-character one left tailvision-01 without its
/// USB login on 2026-12-27.
#[test]
fn the_command_of_the_acm_line_fits_sysvinit() {
    let Some(line) = acm_line() else { return };
    let process = line
        .splitn(4, ':')
        .nth(3)
        .expect("id:runlevels:action:process");
    assert!(
        process.len() <= 127,
        "{} characters: {process}",
        process.len()
    );
}

#[test]
#[ignore = "deploy/build-image-lichee.sh only points getty -l at /etc/ttyGS0_handler.sh; \
nothing in deploy/ or lichee/ writes that file (it is Sipeed's stock one), so the image \
cannot be shown to end in login"]
fn console_handler_ends_in_login() {
    let Some(line) = acm_line() else { return };
    let handler = line
        .split(" -l ")
        .nth(1)
        .map(|s| s.trim_end_matches('"').trim())
        .expect("getty has no -l login program");
    if handler == "/bin/login" || handler == "login" {
        return;
    }
    // Otherwise the image has to install the handler itself, ending in login.
    let s = script();
    let writes_handler = s
        .lines()
        .any(|l| l.contains(handler) && !l.trim_start().starts_with("acm_line="));
    assert!(
        writes_handler,
        "the image does not write {handler}, so its last command is unknown"
    );
    let ends_in_login = s
        .lines()
        .any(|l| l.contains("exec /bin/login") || l.contains("exec login"));
    assert!(ends_in_login, "no `exec /bin/login` for {handler}");
}
