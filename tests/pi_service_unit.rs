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
