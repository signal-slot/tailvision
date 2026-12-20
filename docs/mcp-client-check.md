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

Client: `@modelcontextprotocol/sdk` **1.32.3** (`Client` +
`StreamableHTTPClientTransport`), `ajv` 8.20.0, `ajv-formats` 3.0.1, node
**v26.15.1** (linux-x64 tarball from nodejs.org, unpacked into
`$CONNECTED_DEPS_DIR/node`; the image had no node or npm), npm registry
reachable. MCP Inspector CLI `@modelcontextprotocol/inspector` 2.20.0 (latest
at run time, via `npx -y`). Server: release binary of `main` at `85d7f99`,
reporting `tailvision` 0.1.0. Host only, loopback, no device.

Reproduce (the script starts its own server exactly as Setup, picks its own
port, restarts it once for (d), and prints the lines quoted below):

```sh
export PATH=$CONNECTED_DEPS_DIR/node/node-v26.15.1-linux-x64/bin:$PATH
mkdir -p $TMPDIR/tvts && cd $TMPDIR/tvts && npm init -y >/dev/null
npm install @modelcontextprotocol/sdk ajv ajv-formats && npm ls
# save the script below as check.mjs
node check.mjs "$PWD_OF_REPO/target/release/tailvision"
```

### Results (SDK 1.32.3)

**(a) initialize and versions.** SDK `LATEST_PROTOCOL_VERSION` = `2025-11-25`;
`SUPPORTED_PROTOCOL_VERSIONS` = 2025-11-25, 2025-06-18, 2025-03-26,
2024-11-05, 2024-10-07. The SDK negotiated `2025-11-25`, `serverInfo`
`tailvision` 0.1.0, capabilities `{"tools":{}}`. Raw `initialize` through
`fetch` (HTTP 200 each): 2025-11-25, 2025-06-18, 2025-03-26 and 2024-11-05 are
echoed back; 2024-10-07, `1999-01-01` and `garbage` get the server's latest,
`2025-11-25` (what the spec says a server does with an unsupported version;
the client then decides). No error, no hang.

**(b) tools/list.** Exactly the 8 tools of `tests/http_surface.rs` `TOOLS`.
All 8 `inputSchema` compile with Ajv (2020-12 dialect when `$schema` says so;
`list_formats` has no `$schema`, compiled with Ajv draft-07/default). Seven
declare `https://json-schema.org/draft/2020-12/schema`. Note: the schemas use
non-standard `format` values (`uint8`, `uint32`, `uint64`, `int32`, `float`;
schemars output). Ajv in strict mode rejects/warns on them (`unknown format
"uint32" ignored`); I compiled with `strict:false, validateFormats:false`.
Harmless for clients that ignore unknown formats, but a strict-format
validator would refuse the schema.

**(c) session ids** (HTTP statuses of raw requests with the Bearer key):

| case | result |
|---|---|
| `transport.sessionId` after initialize | set (UUID) |
| 2nd SDK request | reuses the same id, 8 tools |
| `tools/list` with unknown id `deadbeef-...` | 404 `Session not found` |
| garbage id (`xx!!`) | 404 `Session not found` |
| non-initialize POST without `Mcp-Session-Id` | 400 `Session ID is required` |
| `transport.terminateSession()` (DELETE) | `sessionId` cleared |
| POST on the deleted id | 404 `Session not found` |
| DELETE of an already deleted id / unknown id | 202 (idempotent, spec does not fix it) |
| DELETE without id | 400 |
| SDK call after terminate | `StreamableHTTPError ... 400 Session ID is required` (the SDK dropped its id) |

**(d) reconnect.**
- `client.close()` then a new `Client`+transport and a new initialize: new
  session id, 8 tools. Note `close()` does not DELETE; the old session stays
  alive on the server (it still answered when resumed), so abandoned sessions
  are only freed by `terminateSession()` or a restart.
- Resume (new transport with `sessionId` option, `client.connect` then skips
  initialize): works for a live id (8 tools); for a DELETEd id it fails at the
  first request with `StreamableHTTPError: ... 404 Not Found: Session not
  found`, as the spec requires.
- Restart of the server (SIGTERM, start again with the same state dir and key):
  a call while down fails with `TypeError: fetch failed`; the first call after
  the restart with the old id fails with `StreamableHTTPError ... 404 Session
  not found` (sessions are in memory only, so all are lost on restart); a new
  `Client` with a new initialize works (8 tools). Clear errors, recovery works.

**(e) GET /mcp SSE stream.** Raw `GET` with a valid session id and
`Accept: text/event-stream` answers 200 `text/event-stream`; without a session
id 400. The server does not answer 405, so the SDK's standalone stream works;
no SDK errors were seen.

**Inspector CLI** (without the key the CLI refuses to start an interactive
OAuth flow on a non-TTY and prints `auth_required`; with it it works):

```sh
npx -y @modelcontextprotocol/inspector --cli http://127.0.0.1:$PORT/mcp \
  --transport http --header "Authorization: Bearer $KEY" --method tools/list
# prints the JSON with the 8 tools (503 lines); exit of the server by SIGTERM: exit=0
```

Script `check.mjs`:

```js
// usage: node check.mjs /path/to/tailvision   (spawns its own server, restarts it for (d))
import { spawn } from 'node:child_process';
import { mkdtempSync, readFileSync } from 'node:fs';
import { Client } from '@modelcontextprotocol/sdk/client/index.js';
import { StreamableHTTPClientTransport } from '@modelcontextprotocol/sdk/client/streamableHttp.js';
import { LATEST_PROTOCOL_VERSION, SUPPORTED_PROTOCOL_VERSIONS } from '@modelcontextprotocol/sdk/types.js';
import Ajv2020 from 'ajv/dist/2020.js';
import Ajv from 'ajv';

const BIN = process.argv[2], PORT = 18600 + Math.floor(Math.random() * 300);
const D = mkdtempSync((process.env.TMPDIR || '/tmp') + '/tvts.');
const URL_ = `http://127.0.0.1:${PORT}/mcp`;
const sleep = ms => new Promise(r => setTimeout(r, ms));
let srv;
async function start() {
  srv = spawn(BIN, ['--bind', `127.0.0.1:${PORT}`, '--state-dir', D + '/state', '--no-hotspot', '--no-led', '--no-gadget',
    '--status-file', '', '--hotspot-password-file', D + '/hp', '--wifi-country-file', D + '/wc',
    '--wifi-iface', 'tvtest-nonexistent0', '--device', D + '/novideo'], { stdio: 'ignore' });
  for (let i = 0; i < 100; i++) { try { await fetch(`http://127.0.0.1:${PORT}/`); return; } catch { await sleep(200); } }
  throw new Error('server did not start');
}
async function stop() { srv.kill('SIGTERM'); await new Promise(r => srv.once('exit', r)); }
await start();
const KEY = JSON.parse(readFileSync(D + '/state/config.json')).mcp_key;
const AUTH = { Authorization: 'Bearer ' + KEY };
const out = (k, v) => console.log(k.padEnd(34), typeof v === 'string' ? v : JSON.stringify(v));
const mk = (opts = {}) => new StreamableHTTPClientTransport(new URL(URL_), { requestInit: { headers: AUTH }, ...opts });
const raw = (body, headers = {}, method = 'POST') => fetch(URL_, { method, headers: { 'Content-Type': 'application/json',
  Accept: 'application/json, text/event-stream', ...AUTH, ...headers }, body: body && JSON.stringify(body) });
const initBody = v => ({ jsonrpc: '2.0', id: 1, method: 'initialize', params: { protocolVersion: v, capabilities: {}, clientInfo: { name: 'raw', version: '0' } } });
const sse = async r => { const t = await r.text(); const m = t.match(/^data: (\{.*\})$/m); return m ? JSON.parse(m[1]) : t.slice(0, 200); };
out('SDK latest/supported', [LATEST_PROTOCOL_VERSION, SUPPORTED_PROTOCOL_VERSIONS]);

// (a) initialize
let c = new Client({ name: 'ts-check', version: '1' }); let t = mk();
await c.connect(t);
out('a sdk negotiated', { v: t.protocolVersion, server: c.getServerVersion(), caps: c.getServerCapabilities() });
for (const v of [...SUPPORTED_PROTOCOL_VERSIONS, '1999-01-01', 'garbage']) {
  const r = await raw(initBody(v)); const j = await sse(r);
  out(`a raw init ${v}`, { status: r.status, reply: j.result?.protocolVersion ?? j.error ?? j });
}
// (b) tools
const { tools } = await c.listTools();
const names = tools.map(x => x.name).sort();
out('b tools', names);
const want = ['calibrate_camera', 'capture_debug', 'list_formats', 'press_key', 'swipe', 'take_screenshot', 'tap', 'type_text'];
out('b equals TOOLS', JSON.stringify(names) === JSON.stringify(want));
for (const x of tools) {
  const A = x.inputSchema.$schema?.includes('2020-12') ? Ajv2020 : Ajv; // declared $schema picks the dialect
  try { new A({ strict: false, validateFormats: false }).compile(x.inputSchema); out('b ajv ' + x.name, 'ok ' + (x.inputSchema.$schema ?? 'no $schema')); }
  catch (e) { out('b ajv ' + x.name, 'FAIL ' + e.message); }
}
// (c) sessions
const sid = t.sessionId; out('c sessionId after init', sid);
out('c 2nd request (reuse)', (await c.listTools()).tools.length + ' tools, same id: ' + (t.sessionId === sid));
const probe = async (label, headers, body) => { const r = await raw(body, headers); out(label, { status: r.status, body: (await r.text()).slice(0, 120) }); };
const ping = { jsonrpc: '2.0', id: 9, method: 'tools/list' };
await probe('c unknown session id', { 'Mcp-Session-Id': 'deadbeef-0000-0000-0000-000000000000' }, ping);
await probe('c garbage session id', { 'Mcp-Session-Id': 'x'.repeat(5) + 'é' .repeat(0) + '!!' }, ping);
await probe('c no session id (non-init)', {}, ping);
await probe('c valid id via raw', { 'Mcp-Session-Id': sid }, ping);
await t.terminateSession();
out('c after terminateSession', { sessionId: t.sessionId });
await probe('c request on deleted id', { 'Mcp-Session-Id': sid }, ping);
const dr = await raw(null, { 'Mcp-Session-Id': sid }, 'DELETE'); out('c DELETE again', dr.status);
const dr2 = await raw(null, { 'Mcp-Session-Id': 'nope' }, 'DELETE'); out('c DELETE unknown', dr2.status);
const dr3 = await raw(null, {}, 'DELETE'); out('c DELETE no id', dr3.status);
try { await c.listTools(); out('c sdk call after terminate', 'unexpected success'); } catch (e) { out('c sdk call after terminate', e.constructor.name + ': ' + e.message.slice(0, 150)); }
await c.close().catch(() => {});

// (d) reconnect
c = new Client({ name: 'ts-check', version: '1' }); t = mk(); await c.connect(t); const id1 = t.sessionId;
await c.close();
c = new Client({ name: 'ts-check', version: '1' }); t = mk(); await c.connect(t);
out('d new client after close', { newId: t.sessionId !== id1, tools: (await c.listTools()).tools.length });
const id2 = t.sessionId;
// resume with old session id (no initialize): SDK client.connect(transport with sessionId) skips initialize
const c2 = new Client({ name: 'ts-resume', version: '1' }); const t2 = mk({ sessionId: id2 });
try { await c2.connect(t2); out('d resume (live id)', { sessionId: t2.sessionId, tools: (await c2.listTools()).tools.length }); }
catch (e) { out('d resume (live id)', 'ERR ' + e.message.slice(0, 200)); }
const c3 = new Client({ name: 'ts-resume', version: '1' }); const t3 = mk({ sessionId: id1 });
try { await c3.connect(t3); out('d resume (closed id)', { tools: (await c3.listTools()).tools.length }); }
catch (e) { out('d resume (closed id)', 'ERR ' + e.constructor.name + ': ' + e.message.slice(0, 200)); }
const c4 = new Client({ name: 'ts-resume', version: '1' }); const t4 = mk({ sessionId: sid });
try { await c4.connect(t4); out('d resume (DELETEd id)', { tools: (await c4.listTools()).tools.length }); }
catch (e) { out('d resume (DELETEd id)', 'ERR ' + e.constructor.name + ': ' + e.message.slice(0, 200)); }
// (e) GET stream
const g = await raw(null, { 'Mcp-Session-Id': id2, Accept: 'text/event-stream' }, 'GET');
out('e raw GET /mcp', { status: g.status, ct: g.headers.get('content-type') }); g.body?.cancel();
const g2 = await raw(null, { Accept: 'text/event-stream' }, 'GET'); out('e GET without session id', g2.status);
// restart server
await stop(); out('d server stopped', 'sigterm ok');
try { await c.listTools(); out('d call while down', 'unexpected success'); } catch (e) { out('d call while down', e.constructor.name + ': ' + e.message.slice(0, 150)); }
await start();
try { await c.listTools(); out('d call after restart (old sid)', 'unexpected success'); } catch (e) { out('d call after restart (old sid)', e.constructor.name + ': ' + e.message.slice(0, 200)); }
await c.close().catch(() => {});
c = new Client({ name: 'ts-check', version: '1' }); t = mk(); await c.connect(t);
out('d recovered after new init', { tools: (await c.listTools()).tools.length, sid: t.sessionId });
await c.close(); await stop();
```

## 3. Tool calls without camera or gadget; access key

TODO(section 3): filled by the item for this section.

## 4. Concurrent clients, client dropped mid-call, SIGTERM

TODO(section 4): filled by the item for this section.

## Handoffs

### From section 1

TODO(section 1): filled by the item for this section.

### From section 2

No fault found.

### From section 3

TODO(section 3): filled by the item for this section.

### From section 4

TODO(section 4): filled by the item for this section.

## Summary

TODO(section summary): filled by the item for this section.
