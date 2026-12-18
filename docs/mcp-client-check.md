# MCP client check

Date: 2026-12-18
Commit: `b1dd22d` (main, "case: cite the 38 mm Zero cable (PCN 48) ...")
rustc: 1.100.1 (20ddd0171 2026-11-25)

**NOTHING ran on a board.** Everything here is host-only, on loopback
(127.0.0.1), against the release binary built on the writing machine. No
camera, no screen, no radio, no USB gadget and no root was used. No device of
the farm was used.

Every finding gives the exact client version and the commands to reproduce
it. Scripts and client installs live in `$TMPDIR` or `$CONNECTED_DEPS_DIR`,
never in the repository.

## Setup

The shared way to start the server, the same as `Server::start` in
`tests/http_surface.rs`. It works on any Linux host; no camera, `wlan0`,
gadget or root is needed.

```sh
cargo build --release                      # host target
export TMPDIR=${TMPDIR:-/tmp}
D=$(mktemp -d "$TMPDIR/tv.XXXX")
PORT=18544                                 # any free port
target/release/tailvision --bind 127.0.0.1:$PORT --state-dir $D/state \
  --no-hotspot --no-led --no-gadget --status-file '' \
  --hotspot-password-file $D/hotspot-password \
  --wifi-country-file $D/wifi-country \
  --wifi-iface tvtest-nonexistent0 \
  --device $D/no-video-device >$D/out.log 2>&1 &
PID=$!
# wait until the port listens (up to 20 s)
for i in $(seq 100); do (exec 3<>/dev/tcp/127.0.0.1/$PORT) 2>/dev/null && break; sleep 0.2; done
KEY=$(python3 -c 'import json,sys;print(json.load(open(sys.argv[1]))["mcp_key"])' $D/state/config.json)
```

The MCP endpoint is `/mcp` (rmcp `StreamableHttpService` with
`LocalSessionManager`, mounted with `nest_service("/mcp", ...)` in
`src/web.rs`). The URL is `http://127.0.0.1:$PORT/mcp`.

**Access key.** A loopback peer is always the "other" client class
(`classify` in `src/web.rs`: only the hotspot and the tailnet are trusted), so
`/mcp` (and every `*.jpg`) needs `Authorization: Bearer $KEY`. `$KEY` is the
`mcp_key` field of `$D/state/config.json`, created at first start. Any other
path from loopback answers 403. Every client check therefore also exercises
the access-key path; give the SDK clients that header.

**The 8 tools** (the `#[tool(name = ...)]` fns in `src/main.rs`):
`tap`, `swipe`, `type_text`, `press_key`, `take_screenshot`, `capture_debug`,
`calibrate_camera`, `list_formats`.

**Checking the setup** (run on the writing machine, results as printed):

```sh
INIT='{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"curl","version":"0"}}}'
H=(-H 'Content-Type: application/json' -H 'Accept: application/json, text/event-stream')

# without the key -> 401
curl -sS -o /dev/null -w '%{http_code}\n' "${H[@]}" -d "$INIT" http://127.0.0.1:$PORT/mcp
# 401

# with the key -> 200 and an mcp-session-id header
curl -sS -i "${H[@]}" -H "Authorization: Bearer $KEY" -d "$INIT" http://127.0.0.1:$PORT/mcp
# HTTP/1.1 200 OK
# content-type: text/event-stream
# mcp-session-id: e1d6831d-1180-49af-a4fa-7d46bfbbe60f   (differs on every run)
# ... data: {"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-03-26",
#     "capabilities":{"tools":{}},"serverInfo":{"name":"tailvision","version":"0.1.0",...
```

**Stop and clean up.**

```sh
kill -TERM $PID; wait $PID; echo exit=$?    # exit=0, in about 4 ms when idle
rm -rf $D
```

Each later section starts its own server this way (own `$D`, own `$PORT`) so
the sections do not disturb each other.

## 1. Python SDK (streamable HTTP)

TODO(section 1): filled by the item for this section.

## 2. TypeScript SDK / MCP Inspector CLI: sessions and reconnect

TODO(section 2): filled by the item for this section.

## 3. Tool calls without camera or gadget; access key

TODO(section 3): filled by the item for this section.

## 4. Concurrent clients, client dropped mid-call, SIGTERM

TODO(section 4): filled by the item for this section.

## Handoffs

### From section 1

TODO(section 1): filled by the item for this section.

### From section 2

TODO(section 2): filled by the item for this section.

### From section 3

TODO(section 3): filled by the item for this section.

### From section 4

TODO(section 4): filled by the item for this section.

## Summary

TODO(section summary): filled by the item for this section.
