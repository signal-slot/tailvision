//! Host test: parses deploy/tailscale-firstboot.service as text.

fn unit() -> String {
    std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/deploy/tailscale-firstboot.service"
    ))
    .expect("read unit")
}

fn values(key: &str) -> Vec<String> {
    unit()
        .lines()
        .filter_map(|l| l.trim().strip_prefix(key))
        .flat_map(|v| v.split_whitespace().map(str::to_owned).collect::<Vec<_>>())
        .collect()
}

#[test]
fn no_ordering_cycle_with_cloud_init_target() {
    let wanted_by_multi_user = values("WantedBy=").iter().any(|u| u == "multi-user.target");
    let after = values("After=");
    let after_late = after
        .iter()
        .any(|u| u == "cloud-init.target" || u == "cloud-final.service");
    assert!(
        !(wanted_by_multi_user && after_late),
        "WantedBy=multi-user.target plus After=cloud-init.target/cloud-final.service is a cycle"
    );
}

#[test]
fn still_ordered_after_tailscaled_and_network() {
    let after = values("After=");
    for want in ["tailscaled.service", "network-online.target"] {
        assert!(after.iter().any(|u| u == want), "missing After={want}");
    }
}

#[test]
fn still_ordered_after_cloud_init_network_stage() {
    let after = values("After=");
    assert!(
        after
            .iter()
            .any(|u| u == "cloud-init-network.service" || u == "cloud-init.service"),
        "must run after the stage that applies network-config"
    );
}
