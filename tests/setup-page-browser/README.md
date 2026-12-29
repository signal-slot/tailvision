# Setup page in headless Chromium

Drives `web/index.html` (the WebSerial setup page) in headless Chromium with a
fake `navigator.serial` (`fake_serial.js`). `drive.py` bridges it over a pty to
the real setup console (`console.sh`, with fake `nmcli`, `hostname`, `wpa_cli`,
`tailscale`, ... in `fakes/` first on PATH), plus scripted rogue units for the
error cases. Results and the case list: `docs/setup-usb-page-check.md`.

This is **not** part of `cargo test` or the project gate: cargo does not look
here (no `.rs` files) and nothing in `cargo test` needs Chromium. Run it by hand.

## Install (once)

```bash
mkdir -p "$CONNECTED_DEPS_DIR/playwright" && cd "$CONNECTED_DEPS_DIR/playwright"
python3 -m venv venv && ./venv/bin/pip install --quiet playwright
PLAYWRIGHT_BROWSERS_PATH="$CONNECTED_DEPS_DIR/playwright/browsers" ./venv/bin/playwright install chromium
# If chrome-headless-shell lacks libraries (ldd ... | grep 'not found'):
sudo -n apt-get install -y libxcomposite1 libxdamage1 libxfixes3 libxrandr2 libasound2t64 \
  libatk1.0-0t64 libatk-bridge2.0-0t64 libatspi2.0-0t64 libgbm1 libxcb-shm0 libxcursor1
```

## Run

```bash
cd <repo>
# the unit-test binary of the tailvision bin target (it holds the ignored
# setup_console::tests::serve_on_external_pty that console.sh starts):
TV_TEST_BIN=$(cargo test --bin tailvision --no-run --message-format=json 2>/dev/null \
  | python3 -c 'import sys,json
for l in sys.stdin:
    m=json.loads(l)
    if m.get("reason")=="compiler-artifact" and m.get("executable") and m["target"]["kind"]==["bin"]: print(m["executable"])')
export TV_TEST_BIN PLAYWRIGHT_BROWSERS_PATH="$CONNECTED_DEPS_DIR/playwright/browsers"
"$CONNECTED_DEPS_DIR/playwright/venv/bin/python" -I tests/setup-page-browser/drive.py .          # all cases
"$CONNECTED_DEPS_DIR/playwright/venv/bin/python" -I tests/setup-page-browser/drive.py . rogue_f9 # one group
```

`drive.py <repo> [filter]` serves `<repo>/web/index.html`; a filter runs only
the case groups whose function name contains it. `$TMPDIR` must be set. Case
B13 needs `sudo -n unshare -n` (an empty network namespace).

If the page's inline script is edited, the CSP `script-src` hash must be
updated (`tests/web_page_csp.rs`).
