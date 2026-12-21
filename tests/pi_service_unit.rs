//! Host test: parses deploy/tailvision.service as text.

fn read_write_paths() -> Vec<String> {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/deploy/tailvision.service"
    ))
    .expect("read unit");
    text.lines()
        .filter_map(|l| l.trim().strip_prefix("ReadWritePaths="))
        .flat_map(|v| v.split_whitespace().map(str::to_owned).collect::<Vec<_>>())
        .collect()
}

#[test]
fn read_write_paths_include_rfkill_state() {
    assert!(
        read_write_paths()
            .iter()
            .any(|p| p == "-/var/lib/systemd/rfkill")
    );
}

#[test]
fn read_write_paths_keep_existing_entries() {
    let p = read_write_paths();
    for want in [
        "-/boot/firmware",
        "-/etc/NetworkManager/dnsmasq-shared.d",
        "-/run/wpa_supplicant",
    ] {
        assert!(p.iter().any(|x| x == want), "missing {want}: {p:?}");
    }
}

fn unit_text() -> String {
    std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/deploy/tailvision.service"
    ))
    .expect("read unit")
}

/// docs/pi-image-check.md handoff fault 6 / docs/pi-image-qemu-boot.md fault 2:
/// modprobe-gadget.conf blacklists dwc2 on purpose and modules-load.d loads only
/// libcomposite, so gadget::load_udc's own `modprobe dwc2` needs CAP_SYS_MODULE
/// in the bounding set, and no directive may block module loading.
#[test]
fn service_may_load_dwc2_when_the_blacklist_leaves_it_to_tailvision() {
    let blacklist = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/deploy/modprobe-gadget.conf"
    ))
    .expect("read modprobe-gadget.conf");
    if !blacklist.lines().any(|l| l.trim() == "blacklist dwc2") {
        return;
    }
    let unit = unit_text();
    let caps: Vec<&str> = unit
        .lines()
        .filter_map(|l| l.trim().strip_prefix("CapabilityBoundingSet="))
        .flat_map(str::split_whitespace)
        .collect();
    assert!(
        caps.contains(&"CAP_SYS_MODULE"),
        "gadget::load_udc runs `modprobe dwc2`, which needs CAP_SYS_MODULE; bounding set is {caps:?}"
    );
    assert!(
        !unit.lines().any(|l| {
            let l = l.trim().replace(' ', "");
            l == "ProtectKernelModules=yes" || l == "ProtectKernelModules=true"
        }),
        "ProtectKernelModules would block `modprobe dwc2`"
    );
}
