"""Replay the hang inputs of fuzz-mcp_http-run3.log, one fresh server per
input, so a wedge caused by one input does not poison the next.

Each input is sent the way the fuzz target sends it (0xff -> verbatim body,
{/[ -> verbatim body, else tools/call), over a fresh connection with a 5 s
HEAD timeout (the fuzz client only waits for the response head,
src/child.rs send()). After every timeout: is the child alive, does
GET /fuzz-probe still get an answer, and what did the child print? After 3
consecutive timeouts the input is declared WEDGED and the next input gets a
fresh server.
"""

import http.client, json, os, re, socket, subprocess, sys, time, pathlib, shutil

ROOT = pathlib.Path("/home/orion/connected-work/task")
BIN = ROOT / "target/debug/tailvision"
BASE = ROOT / "task.tmp"
LOG = ROOT / "fuzz-mcp_http-run3.log"
REPEATS = 30
HEAD_TIMEOUT = 5.0
MAX_CONSECUTIVE_TIMEOUTS = 3

TOOLS = ["calibrate_camera", "capture_debug", "list_formats", "press_key",
         "swipe", "take_screenshot", "tap", "type_text"]


def log(*a):
    print(*a, flush=True)


def split_tool_input(data: bytes):
    text = data.decode("utf-8", "replace")
    first, _, rest = text.partition("\n")
    tool = next((t for t in TOOLS if t == first),
                TOOLS[(data[0] if data else 0) % len(TOOLS)])
    return tool, rest


def arguments_json(rest: str) -> str:
    try:
        json.loads(rest)
        return rest
    except Exception:
        return json.dumps(rest)


def body_for(data: bytes) -> bytes:
    if data[:1] == b"\xff":
        return data[1:]
    if data[:1] in (b"{", b"["):
        return data
    tool, rest = split_tool_input(data)
    return json.dumps({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                       "params": {"name": tool, "arguments": arguments_json(rest)}}).encode()


INIT = json.dumps({"jsonrpc": "2.0", "id": 0, "method": "initialize",
                   "params": {"protocolVersion": "2025-03-26", "capabilities": {},
                              "clientInfo": {"name": "replay", "version": "0"}}}).encode()


class Server:
    def __init__(self, tag):
        self.state = BASE / f"replay-state-{tag}"
        shutil.rmtree(self.state, ignore_errors=True)
        self.state.mkdir(parents=True)
        s = socket.socket(); s.bind(("127.0.0.1", 0)); self.port = s.getsockname()[1]; s.close()
        self.proc = subprocess.Popen([
            str(BIN), "--bind", f"127.0.0.1:{self.port}",
            "--state-dir", str(self.state / "state"),
            "--no-hotspot", "--no-led", "--no-gadget", "--status-file", "",
            "--hotspot-password-file", str(self.state / "hp"),
            "--wifi-country-file", str(self.state / "wc"),
            "--wifi-iface", "tvtest-nonexistent0",
            "--device", str(self.state / "no-video-device"),
        ], stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
            env={**os.environ, "RUST_BACKTRACE": "1"})
        deadline = time.time() + 20
        self.key = None
        while time.time() < deadline:
            cfg = self.state / "state/config.json"
            if cfg.exists():
                try:
                    self.key = json.loads(cfg.read_text())["mcp_key"]; break
                except Exception:
                    pass
            if self.proc.poll() is not None:
                log("child exited:", self.child_output()[-2000:]); sys.exit(1)
            time.sleep(0.05)
        self.session = self.init()

    def child_output(self):
        try:
            self.proc.stdout.seek(0)
        except Exception:
            pass
        # non-blocking-ish: read what is buffered via a thread is overkill;
        # use /proc instead is not available for pipes. Read with O_NONBLOCK.
        import fcntl
        fd = self.proc.stdout.fileno()
        fl = fcntl.fcntl(fd, fcntl.F_GETFL)
        fcntl.fcntl(fd, fcntl.F_SETFL, fl | os.O_NONBLOCK)
        try:
            data = self.proc.stdout.read()
        except Exception:
            data = b""
        fcntl.fcntl(fd, fcntl.F_SETFL, fl)
        return data.decode(errors="replace") if isinstance(data, bytes) else ""

    def init(self):
        # The child writes config.json before the listener binds: retry.
        deadline = time.time() + 15
        while True:
            try:
                conn = http.client.HTTPConnection("127.0.0.1", self.port, timeout=10)
                conn.request("POST", "/mcp", body=INIT,
                             headers={"Authorization": f"Bearer {self.key}",
                                      "Accept": "application/json, text/event-stream",
                                      "Content-Type": "application/json"})
                r = conn.getresponse(); r.read()
                sid = r.getheader("Mcp-Session-Id")
                conn.close()
                return sid
            except (ConnectionRefusedError, TimeoutError, OSError):
                if time.time() >= deadline or self.proc.poll() is not None:
                    raise
                time.sleep(0.2)

    def post(self, body, timeout=HEAD_TIMEOUT):
        """(status_or_None, head_seconds). None status = no head in time."""
        conn = http.client.HTTPConnection("127.0.0.1", self.port, timeout=timeout)
        headers = {"Authorization": f"Bearer {self.key}",
                   "Accept": "application/json, text/event-stream",
                   "Content-Type": "application/json", "Connection": "close"}
        if self.session:
            headers["Mcp-Session-Id"] = self.session
        t0 = time.time()
        try:
            conn.request("POST", "/mcp", body=body, headers=headers)
            r = conn.getresponse()
            dt = time.time() - t0
            status = r.status
            try:
                conn.close()
            except Exception:
                pass
            return status, dt
        except (TimeoutError, OSError, http.client.HTTPException) as e:
            dt = time.time() - t0
            try:
                conn.close()
            except Exception:
                pass
            self.last_err = repr(e)
            return None, dt

    def probe(self):
        """GET /fuzz-probe: does a plain request still get an answer?"""
        try:
            conn = http.client.HTTPConnection("127.0.0.1", self.port, timeout=HEAD_TIMEOUT)
            t0 = time.time()
            conn.request("GET", "/fuzz-probe", headers={"Connection": "close"})
            r = conn.getresponse(); r.read()
            dt = time.time() - t0
            conn.close()
            return f"{r.status} in {dt:.2f}s"
        except Exception as e:
            return f"FAIL {e!r}"

    def stop(self):
        try:
            self.proc.kill()
        except Exception:
            pass


inputs = []
pat = re.compile(r"HANG #(\d+):.*?\ninput: \[([0-9, ]+)\]")
text = LOG.read_text(errors="replace")
for m in pat.finditer(text):
    nums = [int(x) for x in m.group(2).split(",")]
    inputs.append((int(m.group(1)), bytes(nums)))
log(f"{len(inputs)} hang inputs parsed")

results = {}
for n, data in inputs:
    body = body_for(data)
    srv = Server(f"in{n}")
    log(f"HANG #{n}: server up on {srv.port}, session {srv.session}")
    timeouts = 0
    consec = 0
    worst = 0.0
    wedged = False
    for i in range(REPEATS):
        st, dt = srv.post(body)
        if st is None:
            timeouts += 1
            consec += 1
            alive = srv.proc.poll() is None
            probe = srv.probe() if alive else "(child dead)"
            log(f"  replay {i}: TIMEOUT after {dt:.2f}s, child_alive={alive}, probe={probe}, err={getattr(srv, 'last_err', '')}")
            if consec == 1:
                log("  --- child output ---")
                log(srv.child_output()[-3000:])
                log("  --- end child output ---")
            if consec >= MAX_CONSECUTIVE_TIMEOUTS:
                wedged = True
                log(f"  WEDGED after {i + 1} replays")
                break
        else:
            consec = 0
            if st == 404:
                srv.session = srv.init()
                st, dt = srv.post(body)
                if st is None:
                    timeouts += 1
        worst = max(worst, dt)
    srv.stop()
    results[n] = (timeouts, worst, wedged, srv.proc.poll())
    log(f"HANG #{n}: {timeouts} timeouts, worst head {worst:.2f}s, wedged={wedged}, child rc={srv.proc.poll()}")

log("=== summary ===")
for n, (t, w, wedged, rc) in results.items():
    log(f"HANG #{n}: timeouts={t} worst={w:.2f}s wedged={wedged} child_rc={rc}")