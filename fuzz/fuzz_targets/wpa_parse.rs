// SPDX-License-Identifier: MIT
//! wpa_supplicant.conf, `wpa_cli status` and `wpa_cli scan_results` parsing
//! (src/netmgr/wpa.rs) on arbitrary text (the first byte picks the parser that
//! runs first; all parsers are fed every input), and render_conf(parse_conf(x))
//! parsing back to the same networks.
#![no_main]

use libfuzzer_sys::fuzz_target;
use tailvision_fuzz::api::{
    decode_cli, decode_conf_ssid, hostapd_conf, network_block, parse_conf, parse_scan_results,
    render_conf, state_of, status_field,
};

fuzz_target!(|data: &[u8]| {
    let text = String::from_utf8_lossy(data);
    let text = text.as_ref();
    let pick = data.first().copied().unwrap_or(0) % 6;

    // The parser picked by the first byte runs first, so a crash in it is
    // reached by the shortest input; then all of them run.
    match pick {
        0 => conf(text),
        1 => cli(text),
        2 => status(text),
        3 => scan(text),
        4 => block(text),
        _ => {
            let _ = decode_conf_ssid(text);
        }
    }
    conf(text);
    cli(text);
    status(text);
    scan(text);
    block(text);
    hostapd(text);
});

// quality() and security() are private to wpa.rs and src/ has no hook for
// them: they are reached through parse_scan_results.

/// Config: parse, render, parse again.
fn conf(text: &str) {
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
    for n in &networks {
        // One block opening, as parse_conf reads one: a line that starts
        // with `network={` (inside a value, as in `x=network={`, it is text).
        let opens = n.text.lines().filter(|l| l.trim().starts_with("network={"));
        assert_eq!(opens.count(), 1, "{n:?}");
        assert!(n.text.ends_with("}\n"), "{n:?}");
    }
    let _ = decode_conf_ssid(text);
}

fn cli(text: &str) {
    let _ = decode_cli(text);
    for line in text.lines().take(4) {
        let _ = decode_cli(line);
        let _ = decode_conf_ssid(line);
    }
}

/// `wpa_cli status` output.
fn status(text: &str) {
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
}

/// `wpa_cli scan_results` output; `signal` is quality(dbm), 0..=100.
fn scan(text: &str) {
    let aps = parse_scan_results(text);
    for w in aps.windows(2) {
        assert!(w[0].signal >= w[1].signal, "scan results not sorted");
    }
    for ap in &aps {
        assert!(ap.signal <= 100, "{ap:?}");
        assert!(!ap.security.contains('\n'), "{ap:?}");
    }
    let mut ssids: Vec<&str> = aps.iter().map(|a| a.ssid.as_str()).collect();
    ssids.sort_unstable();
    let n = ssids.len();
    ssids.dedup();
    assert_eq!(n, ssids.len(), "duplicate SSIDs in scan results");
}

/// A new network block from "ssid\npsk".
fn block(text: &str) {
    let (ssid, psk) = text.split_once('\n').unwrap_or((text, ""));
    if let Ok(block) = network_block(ssid, psk) {
        let lines = |l: &str| block.lines().filter(|b| b.trim() == l).count();
        assert_eq!(lines("network={"), 1, "{block:?}");
        assert_eq!(lines("}"), 1, "{block:?}");
        let (_, nets) = parse_conf(&block);
        assert_eq!(nets.len(), 1, "{block:?}");
        assert_eq!(nets[0].ssid, ssid, "{block:?}");
        // The SSID survives a write_conf-style render and parse.
        let r = render_conf(&[], &nets);
        let (_, again) = parse_conf(&r);
        assert_eq!(again, nets, "{r:?}");
    }
}

/// hostapd.conf from "ssid\npsk\niface": an Ok config has one setting per
/// line, the defaults once each, and the PSK only as its one key line.
fn hostapd(text: &str) {
    let mut parts = text.splitn(3, '\n');
    let ssid = parts.next().unwrap_or("");
    let psk = parts.next().unwrap_or("");
    let iface = parts.next().filter(|i| !i.is_empty()).unwrap_or("wlan0");
    for (s, p) in [(ssid, psk), (ssid, ""), ("tailvision-setup", ssid)] {
        let Ok(h) = hostapd_conf(iface, s, p) else {
            continue;
        };
        assert!(h.ends_with('\n'), "{h:?}");
        for l in h.lines() {
            assert!(l.contains('=') && !l.chars().any(char::is_control), "{h:?}");
        }
        let count = |k: &str| h.lines().filter(|l| l.starts_with(k)).count();
        for k in ["interface=", "ssid2=", "channel=", "wpa=", "wpa_key_mgmt="] {
            assert!(count(k) <= 1, "{k} {h:?}");
        }
        assert_eq!(count("interface="), 1, "{h:?}");
        let keys = count("wpa_passphrase=") + count("wpa_psk=");
        assert_eq!(keys, usize::from(!p.is_empty()), "{h:?}");
        assert_eq!(count("wpa="), keys, "{h:?}");
    }
}
