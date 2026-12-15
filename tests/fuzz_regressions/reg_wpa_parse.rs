// SPDX-License-Identifier: MIT
//! fuzz/fuzz_targets/wpa_parse.rs: wpa_supplicant conf, status and scan
//! parsing, and the render_conf round trip.

use super::support::seeds;
use crate::netmgr::wpa::{
    decode_cli, decode_conf_ssid, network_block, parse_conf, parse_scan_results, render_conf,
    state_of, status_field,
};

pub fn run(data: &[u8]) {
    let text = String::from_utf8_lossy(data);
    let text = text.as_ref();

    let (globals, networks) = parse_conf(text);
    let rendered = render_conf(&globals, &networks);
    let (globals2, networks2) = parse_conf(&rendered);
    assert_eq!(networks, networks2, "networks changed through render_conf");
    assert!(
        globals2.len() >= globals.len(),
        "globals lost through render_conf"
    );
    let tail = &globals2[globals2.len() - globals.len()..];
    assert_eq!(globals, tail, "globals changed through render_conf");

    let _ = decode_conf_ssid(text);
    let _ = decode_cli(text);

    for key in ["wpa_state", "ssid", "ip_address", "bssid", ""] {
        let _ = status_field(text, key);
    }
    if let Some(first) = text.lines().next() {
        let _ = status_field(text, first);
    }
    for has_ip in [false, true] {
        let s = state_of(text, has_ip);
        assert!(["connected", "disconnected", "connecting"].contains(&s));
    }

    let aps = parse_scan_results(text);
    for w in aps.windows(2) {
        assert!(w[0].signal >= w[1].signal, "scan results not sorted");
    }
    for ap in &aps {
        assert!(ap.signal <= 100);
    }

    let (ssid, psk) = text.split_once('\n').unwrap_or((text, ""));
    if let Ok(block) = network_block(ssid, psk) {
        let (_, nets) = parse_conf(&block);
        assert_eq!(nets.len(), 1, "{block:?}");
        assert_eq!(nets[0].ssid, ssid, "{block:?}");
    }
}

#[test]
fn seeds_pass() {
    for (name, data) in seeds("wpa_parse") {
        eprintln!("seed {name}");
        run(&data);
    }
}
