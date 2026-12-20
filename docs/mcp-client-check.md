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

Client: official Python SDK `mcp` **2.4.0** (`pip install mcp`, venv in
`$TMPDIR/venv`; pulls `httpx2` 2.18.1, `httpcore2` 2.18.1, `anyio` 4.16.0),
Python 3.12.3, over streamable HTTP (`mcp.client.streamable_http.streamable_http_client`
+ `ClientSession`, `Authorization: Bearer $KEY` through the `httpx2` client).
Server: the release binary of commit `d9e3bcd` (rmcp 3.9.0, `Cargo.lock`),
started as in Setup (`Srv` in `common.py` below does it, one server per
scenario, own port and own `--state-dir`). Host: Linux 6.8, x86-64, open-file
limit 1048576. All times and sizes are measured; RSS is `VmRSS` and fds are
the entries of `/proc/PID/fd`, read from the server's `/proc`.

**No slow call exists.** Without a camera every tool answers at once:
`list_formats` 5 ms, `take_screenshot` 2 ms, `calibrate_camera` 2 ms
(timed once, first call on a fresh session). So "a call in flight"
below means a client that calls in a tight loop (a call is on the wire at
almost every moment), plus open SSE streams; there is no way to hold a tool
call open for seconds on a host.

### 4.1 (a) Many concurrent clients (`sa.py`)

Each client: initialize, `tools/list`, `list_formats`, `take_screenshot`,
then DELETE. All `asyncio.gather`-ed; one warm-up client first. The two tool
calls fail without a camera (JSON-RPC error -32603 on this build, see the
notes), which is counted as expected.

| clients | ok / failed | initialize p50 / max | tools/list p50 / max | whole session p50 / max | wall |
|---|---|---|---|---|---|
| 10 | 10 / 0 | 0.110 s / 0.178 s | 0.037 s / 0.038 s | 0.176 s / 0.245 s | 0.26 s |
| 50 | 50 / 0 | 0.510 s / 0.893 s | 0.191 s / 0.196 s | 0.834 s / 1.219 s | 1.29 s |

(Latency grows about linearly with the client count: the Python clients
share one core with the test script, so these numbers include client time.)

| moment | RSS | fds | threads |
|---|---|---|---|
| start (after 1 warm-up client) | 9668 kB | 10 | 10 |
| right after the 10 clients closed | 12616 kB | 10 | 10 |
| +3 s | 12616 kB | 10 | 10 |
| right after the 50 clients closed | 21572 kB | 21 (sockets still closing) | 10 |
| +3 s | 21316 kB | 10 | 10 |
| +10 s | 21444 kB | 10 | 9 |

Result: no failure, no stuck session. **fds and threads return to the start
value** once the clients close. **RSS does not return** (about +12 MB after
60 sessions, roughly 190 kB per concurrent session peak); it stays flat
afterwards, so it is the allocator's high-water mark rather than a growing
leak (see 4.2 for sessions that are not closed). SIGTERM after this run:
exit 0 in 10 ms.

### 4.2 (b) Client dropped mid-call (`sb.py`)

* **SIGKILL of a client process** (`victim.py`: an SDK client calling
  `list_formats`/`take_screenshot` in a loop, so a call and the standalone
  SSE GET are open) after 1 s, three times. A new SDK client was served
  within 0.054 / 0.065 / 0.186 s (initialize + tools/list + DELETE each).
* **Raw TCP closed in the middle of an SSE response**: POST `initialize`
  (the reply is an SSE stream), read the first bytes (`HTTP/1.1 200 OK`),
  close. Three times: a new client was served within 0.07 / 0.065 / 0.062 s.
* **Raw GET stream then RST**: initialize, then `GET /mcp` with the session id
  (SSE), `SO_LINGER 0` close (RST). Three times: new client in 0.071 /
  0.058 / 0.078 s.
* CPU: `utime+stime` of the server over 5 s was **0.00 s** both at baseline
  and after all of the drops (no spin). RSS 9392 kB at baseline, 11048 kB
  after the nine drops; fds 10, threads 10 before and after (no stuck task).
* **Abandoned sessions** (initialize, never DELETE, socket closed): 200 of
  them raised RSS from 11 MB to 22.2 MB (about 55 kB per session) and it
  did not fall within 30 s; fds stay at 10. A longer run (`sleak.py`, 300
  sessions): RSS 7504 kB -> 26128 kB (about 62 kB per session) and it is
  **still 26088 kB 420 s after**. rmcp's default `SessionConfig.keep_alive`
  is 300 s (`src/main.rs:993` does not change it), so the sessions should be
  gone after 300 s; a second wave of 300 grew RSS only to 34624 kB (+8.5 MB,
  not +18.6 MB), so freed memory is being reused. I could not tell the two
  apart from outside (no session count is exposed). It is bounded by the
  300 s timeout times the rate at which a peer can open sessions, but the
  server does not limit how many sessions it holds: at 62 kB each, a peer
  with the key (or on the hotspot/tailnet, where no key is needed) can use
  about 16 MB per 260 sessions. Not a fault by itself; noted in Handoffs.

### 4.3 (c) Half-open client (`sc.py`, `sfd.py`)

* 103 connections opened: 1 with half of the POST headers, 1 silent, 101 with
  complete headers and `Content-Length` but only 60 of the body bytes. Other
  clients were served normally while they were open (new client in 0.073 s,
  and 0.193 s after 200 s). The server's fd count rose 11 -> 113.
* **The server never timed any of them out**: after 200 s, 0 of 103
  connections had been closed by the server (no 408, no FIN). There is no
  header-read or body-read timeout (`axum::serve` in `src/main.rs`, no
  `tokio::time::timeout` or hyper header timeout).
* Consequence, measured with the open-file limit lowered to 256
  (`NOFILE=256`, `prlimit`-style `RLIMIT_NOFILE` in the child): 306 silent
  connections fill all 256 fds (`fds 256`); a new SDK client then **fails**
  (15 s timeout, never answered). The server is not spinning (CPU 0.02 s
  over 5 s) and **recovers** at once when the silent connections close (new
  client in 1.2 s, fds back to 10). With the default limit of this host
  (1048576) the same needs about a million connections, but a board's init
  script usually gives 1024 or less (not checked: no board used). The
  silent peers need no key: the connection is accepted before any header is
  read, so this works from any network that can reach the port.
* SIGTERM with the 103 half-open connections open: exit 0 in 9 ms.

### 4.4 (d) SIGTERM (`sd.py`, one process per run)

Time from `Popen.terminate()` (SIGTERM) to `wait()` returning, exit status,
and the last log line before `shutting down` (the last line of
`out.log` is always `shutting down`).

| case | run 1 | run 2 | run 3 | exit | fds at kill |
|---|---|---|---|---|---|
| 5 idle SDK sessions open | 1.4 ms | 2.4 ms | 1.7 ms | 0 | 14 |
| busy: 5 idle sessions + 3 SDK processes calling in a loop + 3 raw POST SSE responses open + 3 raw standalone GET SSE streams | 8.2 ms | 5.8 ms | 4.6 ms | 0 | 27, 27, 26 |

The target (well under 5 s) is met by three orders of magnitude, and the
idle baseline of Setup (about 4 ms) is not slower. Last log lines:
idle `... InitializeRequestParams { ... protocol_version: ProtocolVersion("2025-11-25") ...`
then `shutting down`; busy `ErrorData { code: ErrorCode(-32603), message:
"open .../no-video-device: No such file or directory (os error 2)" ...`
then `shutting down` (the failing call of the looping clients; no panic, no
other error). The comment at `src/main.rs:1039` holds: open connections are
not waited for. The killed server's open SSE sockets are reset, the SDK
clients then print connection errors (client side only).

### 4.5 Notes outside this section's question

* Every `ClientSession` close prints `Session termination failed: 202` in
  the SDK 2.4.0: the server answers DELETE `/mcp` with 202 and the SDK
  treats that as a failure (it did not accept 202). For section 2 (session id handling) to judge.
* On this build a tool without a camera fails as a JSON-RPC error
  (`MCPError`, code -32603, `open ...: No such file or directory`), not as a
  result with `isError: true`. For section 3 to judge.

### 4.6 Reproduce

Needs python3 with venv + PyPI, and `target/release/tailvision` built
(`cargo build --release`). All files in one directory `$W` that is in
`$TMPDIR` (not the repository), with `REPO` in `common.py` set to the
checkout:

```sh
python3 -m venv $W/venv && $W/venv/bin/pip install mcp   # mcp 2.4.0
cd $W
venv/bin/python sa.py                                    # 4.1   (about 20 s)
venv/bin/python sb.py                                    # 4.2   (about 60 s)
venv/bin/python sleak.py                                 # 4.2 long (about 8 min)
venv/bin/python sc.py                                    # 4.3   (about 215 s)
NOFILE=256 venv/bin/python sfd.py                        # 4.3 fd limit (about 25 s)
for m in idle busy; do for i in 1 2 3; do venv/bin/python sd.py $m $((18570+i)); done; done   # 4.4
```

(`sd.py busy` ports must be free; each run starts its own server on
`127.0.0.1:PORT`.)

`common.py`:

```python
import atexit, asyncio, os, json, subprocess, time, tempfile, signal, socket
import httpx2
from mcp import ClientSession
from mcp.client.streamable_http import streamable_http_client
REPO="/home/orion/connected-work/task"
class Srv:
    def __init__(s, port):
        s.port=port; s.D=tempfile.mkdtemp(prefix="tv.",dir=os.environ["TMPDIR"])
        D=s.D
        s.log=open(D+"/out.log","w")
        s.p=subprocess.Popen([REPO+"/target/release/tailvision","--bind",f"127.0.0.1:{port}","--state-dir",D+"/state","--no-hotspot","--no-led","--no-gadget","--status-file","","--hotspot-password-file",D+"/hp","--wifi-country-file",D+"/wc","--wifi-iface","tvtest-nonexistent0","--device",D+"/no-video-device"],stdout=s.log,stderr=s.log,preexec_fn=(lambda: __import__('resource').setrlimit(7,(int(os.environ['NOFILE']),)*2)) if os.environ.get('NOFILE') else None)
        s.pid=s.p.pid; atexit.register(lambda: s.p.poll() is None and s.p.kill())
        for _ in range(100):
            try: socket.create_connection(("127.0.0.1",port),timeout=1).close(); break
            except OSError: time.sleep(.2)
        s.key=json.load(open(D+"/state/config.json"))["mcp_key"]
        s.url=f"http://127.0.0.1:{port}/mcp"
    def rss(s):
        for l in open(f"/proc/{s.pid}/status"):
            if l.startswith("VmRSS"): return int(l.split()[1])
    def fds(s): return len(os.listdir(f"/proc/{s.pid}/fd"))
    def thr(s): return len(os.listdir(f"/proc/{s.pid}/task"))
    def cpu(s):
        f=open(f"/proc/{s.pid}/stat").read().rsplit(")",1)[1].split()
        return (int(f[11])+int(f[12]))/os.sysconf("SC_CLK_TCK")
    def tail(s,n=5): return open(s.D+"/out.log").read().splitlines()[-n:]
class Cli:
    def __init__(s,srv): s.srv=srv
    async def __aenter__(s):
        s.hc=httpx2.AsyncClient(headers={"Authorization":"Bearer "+s.srv.key},timeout=60)
        s.cm=streamable_http_client(s.srv.url,http_client=s.hc)
        st=await s.cm.__aenter__()
        s.sess=ClientSession(st[0],st[1]); await s.sess.__aenter__()
        await s.sess.initialize(); return s.sess
    async def __aexit__(s,*a):
        try: await s.sess.__aexit__(*a)
        finally:
            await s.cm.__aexit__(*a); await s.hc.aclose()
```

`victim.py`:

```python
import asyncio,sys
from common import *
class S: pass
async def main():
    s=S(); s.url=sys.argv[1]; s.key=sys.argv[2]
    async with Cli(s) as c:
        print("up",flush=True)
        while True:
            for n in ("list_formats","take_screenshot"):
                try: await c.call_tool(n,{})
                except Exception: pass
asyncio.run(main())
```

`probe2.py`:

```python
import asyncio,sys,os
from common import *
class S: pass
async def main():
    s=S(); s.url=sys.argv[1]; s.key=sys.argv[2]
    async with Cli(s) as c: await c.list_tools()
    print("OK",flush=True); os._exit(0)
asyncio.run(main())
```

`sa.py`:

```python
import asyncio,time,sys,statistics as st
from common import *
async def one(s):
    t0=time.time(); lat={}
    try:
        async with Cli(s) as c:
            lat['init']=time.time()-t0
            t=time.time(); await c.list_tools(); lat['list']=time.time()-t
            errs=0
            for n in ["list_formats","take_screenshot"]:
                try: await c.call_tool(n,{})
                except Exception: errs+=1
            lat['total']=time.time()-t0
            return lat,errs,None
    except BaseException as e: return None,0,repr(e)[:120]
async def main():
    s=Srv(18551)
    # warm one
    await one(s)
    await asyncio.sleep(1)
    print("start rss_kb",s.rss(),"fds",s.fds(),"threads",s.thr())
    for N in (10,50):
        t0=time.time(); res=await asyncio.gather(*[one(s) for _ in range(N)]); wall=time.time()-t0
        ok=[r for r in res if r[0]]; fail=[r[2] for r in res if not r[0]]
        for k in ('init','list','total'):
            v=sorted(r[0][k] for r in ok)
            print(N,k,"p50=%.3f max=%.3f"%(st.median(v),v[-1]) if v else "none")
        print(N,"ok",len(ok),"fail",len(fail),fail[:3],"tool-call-exceptions(expected)",sum(r[1] for r in ok),"wall %.2f"%wall)
        print(N,"during-after rss_kb",s.rss(),"fds",s.fds(),"threads",s.thr())
        await asyncio.sleep(3)
        print(N,"+3s rss_kb",s.rss(),"fds",s.fds(),"threads",s.thr())
    await asyncio.sleep(10)
    print("+10s rss_kb",s.rss(),"fds",s.fds(),"threads",s.thr())
    t0=time.time(); s.p.terminate(); print("exit",s.p.wait(), "%.3f"%(time.time()-t0)); print(s.tail(3))
asyncio.run(main())
```

`sb.py`:

```python
import asyncio,time,socket,json,subprocess,os,signal,sys
from common import *
def snap(s,l): print(l,"rss_kb",s.rss(),"fds",s.fds(),"threads",s.thr(),flush=True)
def cpu5(s):
    a=s.cpu(); time.sleep(5); b=s.cpu(); return round(b-a,2)
def raw(s,body,extra="",path="/mcp",method="POST",sid=None,clen=None):
    k=socket.create_connection(("127.0.0.1",s.port))
    h=f"{method} {path} HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer {s.key}\r\nContent-Type: application/json\r\nAccept: application/json, text/event-stream\r\n"
    if sid: h+=f"mcp-session-id: {sid}\r\n"
    h+=extra
    if method=="POST": h+=f"Content-Length: {clen if clen is not None else len(body)}\r\n"
    h+="\r\n"; k.sendall(h.encode()+body); return k
INIT=json.dumps({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"raw","version":"0"}}}).encode()
async def newclient(s):
    t0=time.time()
    async with Cli(s) as c:
        await c.list_tools()
    return round(time.time()-t0,3)
async def main():
    s=Srv(18552)
    await newclient(s); snap(s,"baseline")
    print("baseline cpu 5s",cpu5(s))
    # 1 SIGKILL client
    for i in range(3):
        v=subprocess.Popen([sys.executable,"victim.py",s.url,s.key],stdout=subprocess.PIPE)
        v.stdout.readline(); await asyncio.sleep(1.0)
        os.kill(v.pid,signal.SIGKILL); v.wait()
        t=await newclient(s); print("sigkill",i,"new client ok in",t)
    await asyncio.sleep(1); snap(s,"after 3 SIGKILL")
    # 2 raw: POST initialize, close after reading first bytes of SSE
    for i in range(3):
        k=raw(s,INIT); d=k.recv(300); k.close()
        t=await newclient(s); print("raw close mid-SSE-initialize",i,"first bytes",d[:15],"new ok",t)
    # 3 raw: open GET SSE stream with a real session, then close the socket abruptly (RST)
    import struct
    for i in range(3):
        k=raw(s,INIT); buf=b""
        while b"\r\n\r\n" not in buf: buf+=k.recv(4096)
        sid=[l.split(b": ")[1].decode() for l in buf.split(b"\r\n") if l.lower().startswith(b"mcp-session-id")][0]
        k.close()
        g=raw(s,b"",method="GET",sid=sid,extra="")
        gb=g.recv(300); g.setsockopt(socket.SOL_SOCKET,socket.SO_LINGER,struct.pack("ii",1,0)); g.close()
        t=await newclient(s); print("raw GET SSE then RST",i,gb[:20],"new ok",t)
    await asyncio.sleep(1); snap(s,"after raw drops")
    print("cpu 5s after drops",cpu5(s))
    snap(s,"after cpu sample")
    # 4 abandoned sessions (initialize, never DELETE, socket closed)
    for i in range(200):
        k=raw(s,INIT); buf=b""
        while b"\r\n\r\n" not in buf: buf+=k.recv(4096)
        k.close()
    await asyncio.sleep(2); snap(s,"after 200 abandoned sessions (no DELETE)")
    await asyncio.sleep(30); snap(s,"+30s")
    print("new client after", await newclient(s))
    t0=time.time(); s.p.terminate(); print("exit",s.p.wait(),"%.3f"%(time.time()-t0))
if __name__=="__main__": asyncio.run(main())
```

`sleak.py`:

```python
import asyncio,time
from common import *
from sb import raw,INIT,snap
async def main():
    s=Srv(18553); snap(s,"start")
    for i in range(300):
        k=raw(s,INIT); buf=b""
        while b"\r\n\r\n" not in buf: buf+=k.recv(4096)
        k.close()
    snap(s,"300 abandoned sessions")
    prev=0
    for t in (120,240,330,420):
        await asyncio.sleep(t-prev); prev=t; snap(s,f"+{t}s")
    # second wave to see if freed memory is reused
    for i in range(300):
        k=raw(s,INIT); buf=b""
        while b"\r\n\r\n" not in buf: buf+=k.recv(4096)
        k.close()
    snap(s,"second wave of 300 (after expiry)")
    s.p.terminate(); s.p.wait()
asyncio.run(main())
```

`sc.py`:

```python
import asyncio,time,socket,select
from common import *
from sb import raw,INIT,snap,newclient
async def main():
    s=Srv(18554); snap(s,"start")
    socks=[]
    # A: half a POST body; B: half of the headers; C: connect and send nothing
    k=raw(s,INIT[:60],clen=len(INIT)); socks.append(("half body",k))
    k=socket.create_connection(("127.0.0.1",s.port)); k.sendall(b"POST /mcp HTTP/1.1\r\nHost: x\r\nAuthorization: Bear"); socks.append(("half headers",k))
    k=socket.create_connection(("127.0.0.1",s.port)); socks.append(("silent",k))
    for _ in range(100):
        k=raw(s,INIT[:60],clen=len(INIT)); socks.append(("half body x100",k))
    snap(s,"103 half-open connections")
    print("other client while half-open:",await newclient(s),flush=True)
    t0=time.time(); closed={}
    while time.time()-t0<200:
        await asyncio.sleep(5)
        for n,k in socks:
            if id(k) in closed: continue
            r,_,_=select.select([k],[],[],0)
            if r:
                try: d=k.recv(200)
                except OSError as e: d=b"ERR"+str(e).encode()
                closed[id(k)]=(n,round(time.time()-t0),d[:40])
        if len(closed)==len(socks): break
    print("closed by server:",len(closed),"of",len(socks),sorted(set(v for v in closed.values()))[:5])
    snap(s,"after wait"); print("other client:",await newclient(s))
    t0=time.time(); s.p.terminate(); print("SIGTERM with half-open conns: exit",s.p.wait(),"%.3f"%(time.time()-t0))
asyncio.run(main())
```

`sfd.py`:

```python
import asyncio,time,socket,resource,subprocess,sys
from common import *
from sb import raw,INIT,snap
async def main():
    s=Srv(18555); lim=int(open(f"/proc/{s.pid}/limits").read().split("Max open files")[1].split()[0]); print("server fd limit",lim)
    socks=[]
    try:
        for i in range(lim+50):
            k=socket.create_connection(("127.0.0.1",s.port)); socks.append(k)
    except OSError as e: print("client side stop at",len(socks),e)
    await asyncio.sleep(2); snap(s,f"{len(socks)} silent connections")
    def probe():
        t0=time.time()
        try: r=subprocess.run([sys.executable,"probe2.py",s.url,s.key],capture_output=True,timeout=15,text=True); ok="OK" in r.stdout
        except subprocess.TimeoutExpired: ok=False
        return ("ok" if ok else "FAILED")+" after %.2fs"%(time.time()-t0)
    print("new client at limit:",probe())
    c0=s.cpu(); await asyncio.sleep(5); print("cpu 5s while at limit",round(s.cpu()-c0,2))
    for k in socks: k.close()
    await asyncio.sleep(2); snap(s,"after closing them")
    print("new client after release:",probe())
    s.p.terminate(); print("exit",s.p.wait())
asyncio.run(main())
```

`sd.py`:

```python
import asyncio,time,socket,subprocess,sys,os,json
from common import *
from sb import raw,INIT
def sess(s):
    k=raw(s,INIT); buf=b""
    while b"\r\n\r\n" not in buf: buf+=k.recv(4096)
    sid=[l.split(b": ")[1].decode() for l in buf.split(b"\r\n") if l.lower().startswith(b"mcp-session-id")][0]
    return k,sid
async def case(name,busy,port):
    s=Srv(port); held=[]; procs=[]; cms=[]
    # idle SDK sessions
    for _ in range(5):
        c=Cli(s); await c.__aenter__(); cms.append(c)
    if busy:
        for _ in range(3): procs.append(subprocess.Popen([sys.executable,"victim.py",s.url,s.key],stdout=subprocess.PIPE))
        for p in procs: p.stdout.readline()
        for _ in range(3):  # raw open SSE: unfinished POST responses + standalone GET streams
            k,sid=sess(s); held.append(k)
            g=raw(s,b"",method="GET",sid=sid); g.recv(200); held.append(g)
        await asyncio.sleep(0.5)
    fds=s.fds()
    t0=time.time(); s.p.terminate(); rc=s.p.wait(); dt=time.time()-t0
    last=[l.split("\x1b[0m")[-1][:90] for l in s.tail(2)]
    for p in procs: p.kill()
    for k in held: k.close()
    return name,fds,rc,round(dt,4),last
async def main():
    busy=sys.argv[1]=="busy"
    r=await case(sys.argv[1],busy,int(sys.argv[2])); print(r,flush=True); os._exit(0)
asyncio.run(main())
```

## Handoffs

### From section 1

TODO(section 1): filled by the item for this section.

### From section 2

No fault found.

### From section 3

TODO(section 3): filled by the item for this section.

### From section 4

**Fault found: no read timeout on connections; silent peers can use up every
file descriptor** (section 4.3). Owner: #495 owns `src/main.rs`, where
`axum::serve` is called (about line 1034); the web surface (#491, #536, #537)
owns the router in `src/web.rs`. Symptom: 306 silent TCP connections (no
bytes sent, or a POST whose body never completes) with `RLIMIT_NOFILE` 256
make every new MCP client hang; the server recovers when they close. They
are never closed by the server (0 of 103 after 200 s). No key is needed to
do it. Failing-test sketch, in the style of `Server::start` in
`tests/http_surface.rs` (which has the SIGTERM-style test to copy the
spawn/kill helpers from):

```rust
#[test]
fn silent_connections_are_closed_by_the_server() {
    let srv = Server::start();           // same helper as the other tests
    // a connection that sends a request line and half a body, then nothing
    let mut s = TcpStream::connect(srv.addr).unwrap();
    s.write_all(b"POST /mcp HTTP/1.1\r\nHost: x\r\nContent-Length: 200\r\n\r\n{\"jsonrpc\"").unwrap();
    s.set_read_timeout(Some(Duration::from_secs(70))).unwrap();
    let mut buf = [0u8; 64];
    // expectation: the server answers 408 or closes within a bounded time
    // (say 60 s); today read() times out, i.e. the connection is held open
    let n = s.read(&mut buf);
    assert!(matches!(n, Ok(_)), "server still holds a silent connection after 70 s: {n:?}");
}
```

(a faster variant: spawn the server with a small `RLIMIT_NOFILE` through
`pre_exec`, open that many silent connections, and assert that a normal
request still gets an answer once the timeout has passed.) A fix would be a
hyper `header_read_timeout` (and a body timeout) or an fd cap for connections
without a request. Not applied.

Smaller points, not faults: (1) sessions are never limited in number and
cost about 60 kB each until rmcp's 300 s `keep_alive` runs out; RSS does not
fall afterwards (4.2). A cap on sessions would belong to #495 (the
`StreamableHttpServerConfig` at `src/main.rs:993`). (2) SIGTERM, crash-free
drops and many clients: **no fault found**.

## Summary

TODO(section summary): filled by the item for this section.
