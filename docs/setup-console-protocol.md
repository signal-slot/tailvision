# The USB setup console's JSON-line protocol

The setup console (`src/setup_console.rs`) serves the gadget's serial port
(`/dev/ttyGS0`). The WebSerial setup page (`web/index.html`) talks to it with
one JSON object per line each way. A person at a terminal uses the same port
with plain text; the two are told apart by the first byte of a line.

This document describes behaviour, not line numbers: the console is being
changed by the console-hardening item (bounded output, echo loop, terminal
escapes, passwords starting with `{`). Where that item changes something it is
said so. `tests/setup_protocol_contract.rs` checks that the page and the
console agree on command names, arguments and reply fields; it reads both
files as text.

References are `file: function`.

## Framing

- A request is one line, ended by CR or LF (a CR LF pair counts as one end).
  `setup_console.rs: Port::read_line`.
- A line whose first byte is `{` is a program's request (`Input::Json`). It is
  not echoed. Any other line is a person's (`Input::Text`) and is echoed.
  `Port::read_line`. (A person's password that starts with `{` is the case
  console-hardening fixes; until then the guided password prompt answers it as
  a JSON line.)
- A reply is one JSON object followed by CR LF (`Port::write` turns `\n` into
  `\r\n`). The page splits on CR or LF, trims, ignores lines not starting
  with `{` and lines that do not parse (the unit's prompts, `^C`, echo).
  `index.html: readLoop`.
- Line-length limit: the console keeps at most `MAX_LINE` (1024) bytes of a
  line and drops the rest of it up to the line end (`setup_console.rs:
  MAX_LINE`, `Port::read_line`). A longer request is therefore cut, usually
  into invalid JSON, and answered with a `bad JSON` error. Control bytes
  below 0x20 (except tab) are dropped. The page's own limit is for what it
  reads: 64 KiB without a line end is discarded and reported (`index.html:
  readLoop`, `MAX_LINE`). The largest request the page sends (`wifi` with a
  32-byte name and a 64-byte password) is far below 1024.
- Requests are answered in order, one at a time. While the guided flow waits
  for a person's answer, JSON lines are still answered and the prompt is
  repeated (`Port::ask`).

## Requests

`setup_console.rs: Command` (serde, `tag = "cmd"`, snake_case,
`deny_unknown_fields`): a request is `{"cmd": <name>, "id": <any>, ...args}`.
`id` is optional and may be any JSON value. An unknown field, an unknown
command name or a missing required field is an error reply.

The page sends requests with `index.html: call(cmd, args, timeoutMs)`, which
adds a number `id` counting from 1.

| `cmd` | Arguments | Reply fields (besides `ok`, `id`) | Page call site | Console arm |
|---|---|---|---|---|
| `status` | none | `state` | `connect` (retried up to 5 times, 3 s each), the login poll (every 2 s, 10 s timeout) | `handle_json`: `Command::Status` |
| `scan` | none | `networks`: `[{ssid, signal, secure}]` | `scan()` (30 s) | `Command::Scan`, `scan`, `networks` |
| `wifi` | `ssid` (required), `psk` (optional, default `""`) | `internet` (bool), `state` | `#join` click (90 s) | `Command::Wifi`, `join`, `check_wifi` |
| `hostname` | `name` (required) | `state` | `#name-save` click (30 s) | `Command::Hostname`, `rename` |
| `login` | none | `url` (string, or `null` when already on the tailnet), `state` | `#login` click (90 s) | `Command::Login`, `login` |

Names that differ from the page's wording: the page's "join" is `wifi`, its
"name" is `hostname`, and `mcp_add` is not a command: it is a field of
`state` (below). The page's "login link" is the `url` of the `login` reply.

Argument checks (error replies, `setup_console.rs`):

- `wifi`, `check_wifi`: `ssid` 1 to 32 bytes; no control characters in `ssid`
  or `psk`; `psk` empty (open network), 8 to 63 characters, or 64 hex digits.
- `hostname`, `rename`: after trimming, `netmgr::valid_hostname` (1 to 63
  letters, digits and hyphens, not starting or ending with a hyphen).
- `login`: the Tailscale login may take up to about 70 s to produce its link
  (`login`, `LINK_WAIT`), hence the page's 90 s timeout.

## Replies

`setup_console.rs: answer`. Every reply is one JSON object:

- Success: the command's fields plus `"ok": true`.
- Failure: `{"ok": false, "error": "<text>"}`.
- `id`: the request's `id` is copied into the reply when it is not `null`
  (also for errors). A request with no `id`, or `"id": null`, gets a reply
  with no `id`.

The page matches a reply to its request by `id` (`readLoop`: `pending.get(m.id)`)
and resolves on `ok`, rejects with `error` otherwise (`call`). A reply whose
`id` matches nothing is ignored, so a request with no `id` can never be
answered to the page.

### Errors

`setup_console.rs: parse_command`, `handle_json`:

| Cause | `error` text starts | `id` in the reply |
|---|---|---|
| Not JSON | `bad JSON: ` | none |
| JSON but not a valid command (unknown `cmd`, unknown or missing field, wrong type) | `bad command: ` | the request's `id`, when it is a JSON object with one |
| `wifi` argument rejected | the `check_wifi` text | request's |
| `wifi` join failed | `could not join "<ssid>": ...` | request's |
| `hostname` invalid | the `rename` text | request's |
| `scan`, `login` failed | the underlying error (`login`: Tailscale's error, or "Tailscale gave no login link; is the unit on the Internet?") | request's |

A `wifi` request that joins the network but finds no Internet is not an error:
`ok` is true and `internet` is false (the page then shows "no Internet").

### `state`

`setup_console.rs: State`, `state()`. The page reads it in `index.html: show`.

```json
{
  "product": "tailvision", "version": "0.1.0", "hostname": "tailvision-01",
  "wifi": {"state": "connected", "ssid": "home", "ip": "192.168.1.5", "hotspot": false},
  "tailscale": {"state": "Running", "running": true, "dns_name": "tailvision-01.<tailnet>", "ip": "100.x.y.z"},
  "login": {"url": null, "waiting": false, "error": null},
  "mcp_add": "claude mcp add --transport http tailvision-01 http://tailvision-01.<tailnet>/mcp"
}
```

- `wifi.ssid` and `wifi.ip` are `null` while the setup hotspot is up
  (`hotspot: true`).
- `login.url` is `null` once Tailscale runs; `login.waiting` is true while a
  login is pending.
- `mcp_add` is `null` until Tailscale runs. It is built by
  `mcp_add_command` as `claude mcp add --transport http <name> http://<dns
  name>/mcp`, where `<name>` is the host name reduced to letters, digits, `-`
  and `_` (or the product name when nothing is left). The page shows and
  copies it only if it matches `index.html: MCP_ADD`, the same shape
  (`bad_mcp` message otherwise).
- The page also checks the `login` reply's `url` with `safeLoginUrl` (https
  only) before opening it.

## The PSK in echoes and logs

- JSON lines are never echoed (`Port::read_line`: no echo when the line
  started with `{`), so a `wifi` request's `psk` is not sent back.
- The guided flow's password prompt (`Port::ask` with `mask = true`, used in
  `step_wifi`) echoes one `*` per character, not per UTF-8 byte.
- Replies do not contain the `psk`. A join error is `could not join
  "<ssid>": <cause>`; it names the SSID only.
- The console's own logging (`tracing`) records only that the console is ready
  or why the port could not be opened; no request is logged.
- The page clears its password field after every join attempt (`#join`
  handler).
- Not covered here: how `supervisor::join_from_console` and `netmgr` pass the
  password to `wpa_cli`/`nmcli` (their own files).

## Contract test

`tests/setup_protocol_contract.rs` fails when:

- the page sends a `call('<cmd>', ...)` that is not a `Command` variant;
- the page sends an argument the variant lacks, or omits a required one;
- the page reads a reply field (`r.<f>` or `(await call(...)).<f>`) that the
  command's arm in `handle_json` does not emit and `answer` does not add;
- the page reads a `state` field (`st.<f>`, `st.wifi.<f>`, ...) that `State`,
  `WifiState`, `TailscaleState` or `LoginState` lacks.

Limits: it does not run either side, and does not check value types, the
`MCP_ADD` regex against `mcp_add_command`, or the timeouts.

## Known mismatch: the setup-code lock

Since commit 23185b3 ("Setup page: ask for the setup code when the unit
answers locked") the page speaks a lock protocol the console does not
implement yet:

- web/index.html `$('unlock').onclick` sends `{"cmd":"unlock","code":...}`;
  src/setup_console.rs has no `Unlock` variant in `Command`, so
  `parse_command` answers it with a `bad command: unknown variant` error
  (the id echoed), and the page shows that text.
- web/index.html `show`/`showLocked` accept a flat status from a locked unit
  (`locked`, `name`, `wifi_connected`, `tailscale_connected`) and read
  `setup_code` once after the first setup; the console's `State` has none of
  these and its `status` always answers `{"state":{...}}` unlocked.
- web/index.html `call` reads `reason` (`locked`, `wrong_code`, `no_code`)
  and `retry_after_s` from an error reply; `answer` emits only `ok`, `error`
  and `id`.

The contract test keeps these names in `LOCK_COMMANDS`,
`LOCK_STATE_FIELDS` and `LOCK_ERROR_FIELDS`, skips them in the main checks,
checks that the page still uses each one, and asserts them in
`the_console_speaks_the_lock_protocol_the_page_uses`, which is `#[ignore]`d
until a follow-up item adds the lock to the console. Run it with
`cargo test --test setup_protocol_contract -- --ignored`.
