//! The setup page (`web/index.html`) against a locked unit, in headless
//! Chromium over a scripted fake `navigator.serial` (plan #625, item
//! page-lock). The driver is `tests/setup_usb_page/driver.py`; how to get
//! Playwright and Chromium is in `docs/setup-usb-page-check.md` §2.
//!
//! Needs Python with Playwright and a Chromium for it: from
//! `$TV_PLAYWRIGHT_PYTHON`, else `$CONNECTED_DEPS_DIR/playwright/venv/bin/python`.
//! Without them the test says so and passes, unless `TV_REQUIRE_BROWSER=1`.

use std::path::PathBuf;
use std::process::Command;

fn python() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("TV_PLAYWRIGHT_PYTHON") {
        return Some(p.into());
    }
    let deps = std::env::var_os("CONNECTED_DEPS_DIR")?;
    let p = PathBuf::from(deps).join("playwright/venv/bin/python");
    p.exists().then_some(p)
}

#[test]
fn page_handles_locked_wrong_code_right_code_and_setup_code() {
    let Some(py) = python() else {
        assert!(
            std::env::var_os("TV_REQUIRE_BROWSER").is_none(),
            "no Playwright python (set TV_PLAYWRIGHT_PYTHON)"
        );
        eprintln!("SKIPPED: no Playwright python in this image");
        return;
    };
    let root = env!("CARGO_MANIFEST_DIR");
    let mut cmd = Command::new(py);
    cmd.args(["-I", &format!("{root}/tests/setup_usb_page/driver.py")])
        .arg(format!("{root}/web/index.html"));
    if let (None, Some(d)) = (
        std::env::var_os("PLAYWRIGHT_BROWSERS_PATH"),
        std::env::var_os("CONNECTED_DEPS_DIR"),
    ) {
        cmd.env(
            "PLAYWRIGHT_BROWSERS_PATH",
            PathBuf::from(d).join("playwright/browsers"),
        );
    }
    let out = cmd.output().expect("run the driver");
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    eprintln!("{text}");
    assert!(out.status.success(), "page cases failed:\n{text}");
}
