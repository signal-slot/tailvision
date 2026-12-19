import http.client, json, os, socket, subprocess, sys, time, pathlib, shutil

ROOT = pathlib.Path("/home/orion/connected-work/task")
BIN = ROOT / "target/debug/tailvision"
STATE = ROOT.parent / "task.tmp/repro-state"
shutil.rmtree(STATE, ignore_errors=True); STATE.mkdir(parents=True)

def free_port():
    s = socket.socket(); s.bind(("127.0.0.1", 0)); p = s.getsockname()[1]; s.close(); return p

port = free_port()
proc = subprocess.Popen([
    str(BIN), "--bind", f"127.0.0.1:{port}", "--state-dir", str(STATE / "state"),
    "--no-hotspot", "--no-led", "--no-gadget", "--status-file", "",
    "--hotspot-password-file", str(STATE / "hp"), "--wifi-country-file", str(STATE / "wc"),
    "--wifi-iface", "tvtest-nonexistent0", "--device", str(STATE / "no-video-device"),
], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, env={**os.environ, "RUST_BACKTRACE": "1"})

deadline = time.time() + 20
key = None
while time.time() < deadline:
    cfg = STATE / "state/config.json"
    if cfg.exists():
        try:
            key = json.loads(cfg.read_text())["mcp_key"]; break
        except Exception: pass
    if proc.poll() is not None:
        print("child exited:", proc.stdout.read().decode()[-2000:]); sys.exit(1)
    time.sleep(0.05)
print("server up, port", port)

def post(body, sid=None, timeout=30):
    conn = http.client.HTTPConnection("127.0.0.1", port, timeout=timeout)
    headers = {"Authorization": f"Bearer {key}", "Accept": "application/json, text/event-stream",
               "Content-Type": "application/json", "Connection": "close"}
    if sid: headers["Mcp-Session-Id"] = sid
    t0 = time.time()
    conn.request("POST", "/mcp", body=body, headers=headers)
    r = conn.getresponse()
    data = r.read()
    dt = time.time() - t0
    conn.close()
    return r.status, {k.lower(): v for k, v in r.getheaders()}, data, dt

st, h, data, dt = post(json.dumps({"jsonrpc":"2.0","id":0,"method":"initialize",
    "params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"repro","version":"0"}}}))
sid = h.get("mcp-session-id")
print("init", st, f"{dt:.2f}s", "session", sid)
st, h, data, dt = post(json.dumps({"jsonrpc":"2.0","method":"notifications/initialized"}), sid)
print("initialized", st, f"{dt:.2f}s")

artifact = (ROOT / "fuzz/artifacts/mcp_http/crash-a7554dc02834292b768048fc677e7d2416f99ae8").read_bytes()
tool_line, rest = artifact.split(b"\n", 1)
tool = tool_line.decode()
rest_str = rest.decode("utf-8", "replace")
try:
    arguments = json.loads(rest_str)   # verbatim JSON like arguments_json
except Exception:
    arguments = rest_str               # as a JSON string
body = json.dumps({"jsonrpc":"2.0","id":1,"method":"tools/call",
                   "params":{"name":tool,"arguments":arguments}})
print("body:", body[:200])
st, h, data, dt = post(body, sid, timeout=60)
print(f"tools/call -> {st} in {dt:.2f}s, {len(data)} bytes")
print(data[:500].decode(errors="replace"))

# repeat a few times to see whether the delay is systematic
for i in range(3):
    st, h, data, dt = post(body, sid, timeout=60)
    print(f"repeat {i}: {st} in {dt:.2f}s")

# a plain tools/call with valid empty args, for comparison
st, h, data, dt = post(json.dumps({"jsonrpc":"2.0","id":2,"method":"tools/call",
    "params":{"name":"take_screenshot","arguments":{}}}), sid, timeout=60)
print(f"take_screenshot {{}} -> {st} in {dt:.2f}s, {len(data)} bytes")
print(data[:300].decode(errors="replace"))

proc.kill()
out = proc.stdout.read().decode(errors="replace")
print("--- child output tail ---")
print(out[-1500:])
