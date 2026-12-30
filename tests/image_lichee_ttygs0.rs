// SPDX-License-Identifier: MIT
//! Offline check that the USB console (ttyGS0, --usb-console) session ends in
//! login: both deploy scripts wire the same acm:: inittab line, both install
//! deploy/lichee/ttyGS0_handler.sh as /etc/ttyGS0_handler.sh, and that
//! handler's last effective command is `exec /bin/login`, never a shell.
//! The scripts are only read as text; nothing runs, and no board is used.

#[path = "support/paths.rs"]
mod paths;

fn read(rel: &str) -> String {
    std::fs::read_to_string(paths::repo_root().join(rel)).unwrap()
}

/// The acm line of build-image-lichee.sh (single-quoted assignment).
fn image_line() -> String {
    let s = read("deploy/build-image-lichee.sh");
    let l = s
        .lines()
        .find(|l| l.starts_with("acm_line='"))
        .expect("acm_line assignment");
    l.trim_start_matches("acm_line='")
        .trim_end_matches('\'')
        .to_string()
}

/// The acm line install-lichee.sh sets with sed, unescaped.
fn install_line() -> String {
    let s = read("deploy/install-lichee.sh");
    let l = s
        .lines()
        .find(|l| l.contains("sed -i \"s#^acm::respawn:.*#"))
        .expect("sed line for the acm entry");
    let body = l.split("#^acm::respawn:.*#").nth(1).unwrap();
    // The sed edits the file passed to upgrade_inittab ("$1").
    let body = body.trim_end().trim_end_matches("#\" \"$1\"");
    body.replace("\\\"", "\"").replace("\\&", "&")
}

#[test]
fn acm_line_is_the_same_in_both_scripts() {
    assert_eq!(image_line(), install_line());
    assert!(
        image_line().contains("-l /etc/ttyGS0_handler.sh"),
        "{}",
        image_line()
    );
}

#[test]
fn both_scripts_install_the_handler() {
    let img = read("deploy/build-image-lichee.sh");
    assert!(
        img.lines().any(|l| l.starts_with("put ")
            && l.contains("deploy/lichee/ttyGS0_handler.sh")
            && l.contains("/etc/ttyGS0_handler.sh 755")),
        "image does not put the handler"
    );
    let ins = read("deploy/install-lichee.sh");
    assert!(
        ins.contains("$SCP \"$dir/deploy/lichee/ttyGS0_handler.sh\""),
        "install does not copy the handler"
    );
    assert!(
        ins.lines().any(|l| l
            .trim_start()
            .starts_with("install -m 755 ttyGS0_handler.sh \"$R/etc/ttyGS0_handler.sh\"")),
        "install does not place the handler"
    );
}

#[test]
fn both_scripts_install_the_wait_script_the_line_runs() {
    assert!(
        image_line().contains("\"/etc/ttyGS0_wait.sh; "),
        "{}",
        image_line()
    );
    let img = read("deploy/build-image-lichee.sh");
    assert!(
        img.lines().any(|l| l.starts_with("put ")
            && l.contains("deploy/lichee/ttyGS0_wait.sh")
            && l.contains("/etc/ttyGS0_wait.sh 755")),
        "image does not put the wait script"
    );
    let ins = read("deploy/install-lichee.sh");
    assert!(
        ins.contains("\"$dir/deploy/lichee/ttyGS0_wait.sh\""),
        "install does not copy the wait script"
    );
    assert!(
        ins.lines().any(|l| l
            .trim_start()
            .starts_with("install -m 755 ttyGS0_wait.sh \"$R/etc/ttyGS0_wait.sh\"")),
        "install does not place the wait script"
    );
    // A unit whose line is the old, too long one gets the new line.
    // (upgrade_inittab: it leaves a file that already has the new line alone.)
    assert!(ins.contains(
        "! grep \"^acm::respawn:\" \"$1\" | grep -q \"test -e /boot/usb-console\" || return 1"
    ));
    assert!(ins.contains("upgrade_inittab /etc/inittab"));
}

#[test]
fn handler_ends_in_exec_login_and_never_a_bare_shell() {
    let h = read("deploy/lichee/ttyGS0_handler.sh");
    let cmds: Vec<&str> = h
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();
    let last = cmds.last().expect("handler has commands");
    assert!(
        *last == "exec /bin/login" || last.starts_with("exec /bin/login "),
        "last command: {last}"
    );
    for c in &cmds {
        assert!(
            !c.contains("exec /bin/sh")
                && !c.contains("exec sh")
                && !c.starts_with("sh ")
                && *c != "/bin/sh",
            "shell in handler: {c}"
        );
    }
    assert!(h.starts_with("#!/bin/sh\n"));
}
