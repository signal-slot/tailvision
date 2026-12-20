// SPDX-License-Identifier: MIT
//! fuzz/fuzz_targets/wpa_parse.rs: wpa_supplicant conf, status and scan
//! parsing, and the render_conf round trip.
//!
//! The tests below are the bugs the wpa_parse run (and the audit before it)
//! confirmed, A to E, all fixed now (fix-wpa-panics, fix-wpa-validation).
//! Minimised inputs and stacks are in the comments.

use super::support::seeds;
use crate::netmgr::wpa::{
    decode_cli, decode_conf_ssid, hostapd_conf, network_block, parse_conf, parse_scan_results,
    render_conf, state_of, status_field,
};

pub fn run(data: &[u8]) {
    let text = String::from_utf8_lossy(data);
    let text = text.as_ref();
    let pick = data.first().copied().unwrap_or(0) % 6;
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
}

// quality() and security() are private to wpa.rs and src/ has no hook for
// them: they are reached through parse_scan_results.

/// Config: parse, render, parse again.
pub fn conf(text: &str) {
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

/// Seeds that reproduce a bug below; they are run by their own ignored test.
const KNOWN_BUG_SEEDS: [&str; 0] = [];

#[test]
fn seeds_pass() {
    for (name, data) in seeds("wpa_parse") {
        if KNOWN_BUG_SEEDS.contains(&name.as_str()) {
            eprintln!("seed {name}: known bug, see the ignored tests");
            continue;
        }
        eprintln!("seed {name}");
        run(&data);
    }
}

// (A) fuzz wpa_parse: decode_conf_ssid char boundary.
// Input: "network={\n\tssid=a\u{e9}b\n}\n" (seed audit_a_nonascii_hex_ssid)
// Stack: panicked at src/netmgr/wpa.rs:167 (the &v[i..i + 2] slice):
//   byte index 2 is not a char boundary; it is inside 'é' (bytes 1..3) of "aéb"
//   decode_conf_ssid (wpa.rs:157) <- parse_conf (wpa.rs:127)
#[test]
fn reg_wpa_decode_conf_ssid_char_boundary() {
    let (_, nets) = parse_conf("network={\n\tssid=a\u{e9}b\n}\n");
    assert!(nets.is_empty(), "{nets:?}");
    assert_eq!(decode_conf_ssid("a\u{e9}b"), None);
}

// (B) fuzz wpa_parse: quality() overflow.
// Input: "a\tb\t2147483647\t[WPA2-PSK]\tx\n" (seed scan_dbm_max)
// Stack (debug): attempt to add with overflow (dbm + 100), wpa.rs:393,
//   quality <- parse_scan_results (wpa.rs:424). In release 2 * (dbm + 100)
//   wraps and the signal is 0 instead of 100. The fuzz run also hit the
//   multiply (wpa.rs:393:5, "attempt to multiply with overflow") with a dBm
//   of 2147474837, e.g. "a\tb\t1073741824\t[ESS]\tx\n".
#[test]
fn reg_wpa_quality_overflow() {
    let aps = parse_scan_results("a\tb\t2147483647\t[WPA2-PSK]\tx\n");
    assert_eq!(aps[0].signal, 100);
    let aps = parse_scan_results("a\tb\t-2147483648\t[WPA2-PSK]\tx\n");
    assert_eq!(aps[0].signal, 0);
    let aps = parse_scan_results("a\tb\t1073741824\t[ESS]\tx\n");
    assert_eq!(aps[0].signal, 100);
}

// (C) audit: hostapd_conf wrote `wpa_passphrase={psk}` raw, so the psk
// "pw\nwpa_key_mgmt=NONE" injected a line, and the psk had no length check.
// hostapd_conf is pub now and returns an error for such a psk.
#[test]
fn reg_wpa_hostapd_psk_newline() {
    let psk = "pw\nwpa_key_mgmt=NONE";
    assert!(hostapd_conf("wlan0", "tailvision-setup", psk).is_err());
    assert!(hostapd_conf("wlan0", "tailvision-setup", "password1\nwpa=0").is_err());
    assert!(hostapd_conf("wlan0", "tailvision-setup", "1234567").is_err());
    assert!(hostapd_conf("wlan0", "tailvision-setup", &"z".repeat(64)).is_err());
    assert!(hostapd_conf("wlan0", &"A".repeat(33), "password1").is_err());
    let h = hostapd_conf("wlan0", "tailvision-setup", "password1").unwrap();
    let pass: Vec<&str> = h
        .lines()
        .filter(|l| l.starts_with("wpa_passphrase="))
        .collect();
    assert_eq!(pass, ["wpa_passphrase=password1"], "{h}");
    run(b"tailvision-setup\npw\nwpa_key_mgmt=NONE");
}

// (D) audit: network_block took SSIDs of more than 32 bytes and an empty one.
// Input: 33 x 'A' + "\npassword1" (seed block_long_ssid), Ok(block).
#[test]
fn reg_wpa_network_block_ssid_len() {
    let long = "A".repeat(33);
    assert!(network_block(&long, "password1").is_err(), "33-byte SSID");
    assert!(network_block("", "password1").is_err(), "empty SSID");
    assert!(network_block(&"A".repeat(32), "password1").is_ok());
}

// (E) audit: an unterminated final network block was dropped, so the next
// write_conf erased that network.
// Input: "network={\n ssid=\"keep\"\n psk=\"password1\"\n" (seed conf_unterminated)
// parse_conf returns no networks (wpa.rs:116-150, the block is never closed).
#[test]
fn reg_wpa_parse_conf_unterminated_block() {
    let (_, nets) = parse_conf("network={\n ssid=\"keep\"\n psk=\"password1\"\n");
    assert_eq!(nets.len(), 1, "{nets:?}");
    assert_eq!(nets[0].ssid, "keep");
}

// (E) audit: a nested `network={` leaked text after the first `}` into globals.
// Input: "network={\n ssid=\"a\"\n network={\n}\n ssid=\"b\"\n}\n" (seed conf_nested)
// The fuzz harness' "exactly one network={ per block" check caught this
// (fuzz_targets/wpa_parse.rs:55, 45-byte input, 13 of the run's crash
// files); the block's text then holds two `network={` lines.
// parse_conf gives globals ["ssid=\"b\"", "}"], which render_conf writes into
// the global section of wpa_supplicant.conf. Now the nested `network={`
// ends the unterminated outer block, and the lines after the inner `}` up
// to the outer one are read as one more block.
#[test]
fn reg_wpa_parse_conf_nested_block() {
    let input = "network={\n ssid=\"a\"\n network={\n}\n ssid=\"b\"\n}\n";
    let (globals, nets) = parse_conf(input);
    assert!(globals.is_empty(), "{globals:?}");
    let ssids: Vec<&str> = nets.iter().map(|n| n.ssid.as_str()).collect();
    assert_eq!(ssids, ["a", "b"]);
    run(input.as_bytes());
}

// fuzz wpa_parse (fix-wpa-validation smoke run): `network={` in the middle of
// a line inside a block. Input (base64)
// bmV0d29yaz17CiBzc2lkPSJhIgogbmV0d29ybmV0d29yaz17CnJva3dAAC19CiBza0QALX0KIHNzaWQ9ImIiCn0i
// The harness counted the substring, not block openings, and failed
// (fuzz_targets/wpa_parse.rs:55, left 2, right 1); parse_conf never took
// `networnetwork={` for a block, so this was the check, not the parser.
#[test]
fn reg_wpa_network_text_mid_line() {
    let input = "network={\n ssid=\"a\"\n networnetwork={\nrokw@\0-}\n skD\0-}\n ssid=\"b\"\n}\"";
    let (globals, nets) = parse_conf(input);
    assert!(globals.is_empty(), "{globals:?}");
    assert_eq!(nets.len(), 1, "{nets:?}");
    assert_eq!(nets[0].ssid, "a");
    run(input.as_bytes());
}
