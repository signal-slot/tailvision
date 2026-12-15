# nmcli fixtures

Captured read-only from `pi4-elegance` (Raspberry Pi 4, Debian GNU/Linux 13 trixie,
13.2), NetworkManager active, `nmcli tool, version 1.52.1`. Only `nmcli` queries were
run (no sudo, no connect/rescan/radio/hostname/service change). Interface: `wlan0`.
No tailvision binary was run on any board.

| file | command |
|---|---|
| version.txt | `nmcli --version` |
| dev_status.txt | `nmcli -t -f DEVICE,TYPE,STATE,CONNECTION dev status` |
| dev_show_ip4.txt | `nmcli -t -f IP4.ADDRESS dev show wlan0` |
| con_show_name_type.txt | `nmcli -t -f NAME,TYPE con show` |
| con_show_name.txt | `nmcli -t -f NAME con show` |
| wifi_list.txt | `nmcli -t -f SSID,SIGNAL,SECURITY dev wifi list ifname wlan0 --rescan no` |

## Scrubbing
- SSID / profile name the real SSID -> `SSID-A` (duplicates stay duplicates).
- IPv4 a private /24 address -> `192.0.2.42/24`.
- Docker bridge ids `br-<12 hex>` -> `br-aaaaaaaaaaaa`, `br-bbbbbbbbbbbb`;
  veth names -> `vethXXXXXXX`.
- Everything else (line/field counts, empty fields, states such as
  `connected (externally)`, `unmanaged`, `disconnected`) is as printed.

## Not covered by the real capture
The Pi 4's output contained no `\:` or `\\` escapes, no hidden/empty SSID, no BSSID
column, and only one IP4.ADDRESS line. Those cases need hand-written fixtures.
