import http.client, json, os, random, socket, subprocess, sys, time, pathlib, shutil

ROOT = pathlib.Path("/home/orion/connected-work/task")
BIN = ROOT / "target/debug/tailvision"
STATE = ROOT.parent / "task.tmp/hammer-state"
shutil.rmtree(STATE, ignore_errors=True); STATE.mkdir(parents=True)

def free_port():
    s = socket.socket(); s.bind(("127.0.0.1", 0)); p = s.getsockname()[1]; s.close(); return p

port = free_port()
log = open(ROOT.parent / "task.tmp/hammer-server.log", "wb")
proc = subprocess.Popen([
    str(BIN), "--bind", f"127.0.0.1:{port}", "--state-dir", str(STATE / "state"),
    "--no-hotspot", "--no-led", "--no-gadget", "--status-file", "",
    "--hotspot-password-file", str(STATE / "hp"), "--wifi-country-file", str(STATE / "wc"),
    "--wifi-iface", "tvtest-nonexistent0", "--device", str(STATE / "no-video-device"),
], stdout=log, stderr=log, env={**os.environ, "RUST_BACKTRACE": "1"})

deadline = time.time() + 20
key = None
while time.time() < deadline:
    cfg = STATE / "state/config.json"
    if cfg.exists():
        try: key = json.loads(cfg.read_text())["mcp_key"]; break
        except Exception: pass
    if proc.poll() is not None:
        print("child exited early"); sys.exit(1)
    time.sleep(0.05)

sid = None
def post_raw(body, timeout=5.0):
    """Mimic the fuzz client: fresh connection, wait for head."""
    s = socket.create_connection(("127.0.0.1", port), timeout=timeout)
    s.settimeout(timeout)
    req = (f"POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n"
           f"Authorization: Bearer {key}\r\nAccept: application/json, text/event-stream\r\n"
           f"Content-Type: application/json\r\nContent-Length: {len(body)}\r\n")
    if sid: req += f"Mcp-Session-Id: {sid}\r\n"
    req += "\r\n"
    t0 = time.time()
    s.sendall(req.encode() + body)
    buf = b""
    while b"\r\n\r\n" not in buf:
        if time.time() - t0 > timeout:
            s.close(); return None, time.time() - t0
        try: d = s.recv(65536)
        except socket.timeout: s.close(); return None, time.time() - t0
        if not d: s.close(); return None, time.time() - t0
        buf += d
    dt = time.time() - t0
    s.settimeout(2.0)
    try:
        while True:
            d = s.recv(65536)
            if not d: break
            buf += d
    except Exception: pass
    s.close()
    return buf, dt

body = json.dumps({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"hammer","version":"0"}}}).encode()
buf, dt = post_raw(body)
head = buf.split(b"\r\n\r\n")[0].decode(errors="replace")
for line in head.splitlines():
    if line.lower().startswith("mcp-session-id"): sid = line.split(":",1)[1].strip()
print("session", sid, flush=True)
post_raw(json.dumps({"jsonrpc":"2.0","method":"notifications/initialized"}).encode())

TOOLS = ["calibrate_camera","capture_debug","list_formats","press_key","swipe","take_screenshot","tap","type_text"]
n = timeouts = 0
t_start = time.time()
DURATION = float(sys.argv[1]) if len(sys.argv) > 1 else 240.0
while time.time() - t_start < DURATION:
    tool = random.choice(TOOLS)
    rest = bytes(random.getrandbits(8) for _ in range(random.randint(1, 60))).decode("utf-8", "replace")
    try: args = json.loads(rest)
    except Exception: args = rest
    body = json.dumps({"jsonrpc":"2.0","id":n+1,"method":"tools/call","params":{"name":tool,"arguments":args}}).encode()
    n += 1
    buf, dt = post_raw(body)
    if buf is None:
        timeouts += 1
        print(f"[{time.time()-t_start:7.1f}s] exec {n} TIMEOUT after {dt:.2f}s: {tool} args={rest!r}", flush=True)
        buf2, dt2 = post_raw(body)
        print(f"  retry -> {'ok' if buf2 else 'TIMEOUT'} in {dt2:.2f}s", flush=True)
        t3 = time.time()
        try:
            s = socket.create_connection(("127.0.0.1", port), timeout=5)
            s.sendall(b"GET /fuzz-probe HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n")
            s.settimeout(5)
            r = s.recv(4096)
            print(f"  probe ok {time.time()-t3:.2f}s: {r.splitlines()[0] if r else b'EOF'}", flush=True)
            s.close()
        except Exception as e:
            print(f"  probe FAILED after {time.time()-t3:.2f}s: {e}", flush=True)
    if n % 500 == 0:
        print(f"[{time.time()-t_start:7.1f}s] exec {n} timeouts {timeouts}", flush=True)

print(f"done: {n} execs in {time.time()-t_start:.0f}s, {timeouts} timeouts ({1000*timeouts/max(n,1):.1f} per mille)")
proc.kill()
