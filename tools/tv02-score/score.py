#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Score tailvision capture_debug corners against the tv02 truth.

See README.md. Standard library only.
"""
import argparse
import itertools
import json
import math
import re
import sys
import urllib.request

# src/lens.rs, IMX708_WIDE: Camera Module 3 Wide on the IMX708.
SENSOR = (4608.0, 2592.0)
FOCAL_PX = 2.75 / 0.0014
LAMBDA = -0.0365

SCREEN_RE = re.compile(
    r"screen (\d+): TL=\(([-\d.]+),([-\d.]+)\) TR=\(([-\d.]+),([-\d.]+)\) "
    r"BR=\(([-\d.]+),([-\d.]+)\) BL=\(([-\d.]+),([-\d.]+)\)"
)
MAIN_RE = re.compile(
    r"TL=\(([-\d.]+),([-\d.]+)\) TR=\(([-\d.]+),([-\d.]+)\) "
    r"BR=\(([-\d.]+),([-\d.]+)\) BL=\(([-\d.]+),([-\d.]+)\)"
)


class Lens:
    """The division model of src/lens.rs (Profile::at and Lens::undistort)."""

    def __init__(self, width, height, lam=None, crop=None):
        lam = LAMBDA if lam is None else lam
        w, h = max(width, 1.0), max(height, 1.0)
        if crop and crop.get("width", 0) > 0 and crop.get("height", 0) > 0:
            sx, sy = w / crop["width"], h / crop["height"]
            cx = (SENSOR[0] / 2 - crop["x"]) * sx
            cy = (SENSOR[1] / 2 - crop["y"]) * sy
            f = FOCAL_PX * sx
        else:
            s = max(w / SENSOR[0], h / SENSOR[1])
            cx, cy, f = w / 2, h / 2, FOCAL_PX * s
        edge = cx / f
        self.cx, self.cy, self.f, self.lam = cx, cy, f, lam
        self.f_out = f * (1.0 + lam * edge * edge)

    def undistort(self, p):
        x, y = (p[0] - self.cx) / self.f, (p[1] - self.cy) / self.f
        s = self.f_out / (1.0 + self.lam * (x * x + y * y))
        return (self.cx + x * s, self.cy + y * s)


def order_quad(pts):
    """Quad::ordered of src/screen.rs: clockwise from the corner with the
    smallest x + y (TL, TR, BR, BL)."""
    cx = sum(p[0] for p in pts) / 4
    cy = sum(p[1] for p in pts) / 4
    v = sorted(pts, key=lambda p: math.atan2(p[1] - cy, p[0] - cx))
    i = min(range(4), key=lambda k: v[k][0] + v[k][1])
    return [v[(i + k) % 4] for k in range(4)]


def load_truth(path):
    """{frame file: (size, {panel name: corrected corners})}."""
    with open(path) as fh:
        data = json.load(fh)
    out = {}
    for f in data["frames"]:
        size = (f["width"], f["height"])
        lens_info = f["lens"]
        if lens_info.get("profile") != "IMX708_WIDE":
            raise ValueError("unsupported lens profile %r" % lens_info.get("profile"))
        lens = Lens(size[0], size[1], lens_info.get("lambda"), lens_info.get("crop"))
        panels = {
            p["name"]: order_quad([lens.undistort(tuple(q)) for q in p["raw"]])
            for p in f["panels"]
        }
        out[f["file"]] = (size, panels)
    return out


def reply_text(raw):
    """The text of a reply: a JSON-RPC response, an SSE stream of them, or
    plain text. Returns all text content joined."""
    docs = []
    stripped = raw.strip()
    try:
        docs.append(json.loads(stripped))
    except ValueError:
        for line in raw.splitlines():
            if line.startswith("data:"):
                try:
                    docs.append(json.loads(line[5:].strip()))
                except ValueError:
                    pass
    if not docs:
        return raw
    texts = []
    for d in docs:
        if not isinstance(d, dict):
            continue
        res = d.get("result", d)
        if isinstance(res, dict) and res.get("isError"):
            texts.append("")
        for c in (res.get("content") or []) if isinstance(res, dict) else []:
            if isinstance(c, dict) and c.get("type") == "text":
                texts.append(c.get("text", ""))
    return "\n".join(texts)


def parse_screens(text):
    """Corners [TL, TR, BR, BL] of every numbered screen, by number. A reply
    without a numbered list (one screen) gives its single outline as screen 1."""
    found = {}
    for m in SCREEN_RE.finditer(text):
        v = [float(g) for g in m.groups()]
        found[int(v[0])] = [(v[1], v[2]), (v[3], v[4]), (v[5], v[6]), (v[7], v[8])]
    if not found:
        m = MAIN_RE.search(text)
        if m:
            v = [float(g) for g in m.groups()]
            found[1] = [(v[0], v[1]), (v[2], v[3]), (v[4], v[5]), (v[6], v[7])]
    return [found[k] for k in sorted(found)]


def corner_errors(a, b):
    """Per-corner distances for the best of the four cyclic orderings, as
    rig_tests.rs does (smallest worst corner)."""
    best = None
    for r in range(4):
        e = [math.dist(a[i], b[(i + r) % 4]) for i in range(4)]
        if best is None or max(e) < max(best):
            best = e
    return best


def centroid(q):
    return (sum(p[0] for p in q) / 4, sum(p[1] for p in q) / 4)


def short_side(q):
    return min(math.dist(q[i], q[(i + 1) % 4]) for i in range(4))


def match(truth, screens):
    """Assign screens to panels one-to-one, minimising the summed centroid
    distance; a pair counts only if the centroids are within half the panel's
    short side. Returns ({panel: (screen index, errors) or None}, extras)."""
    names = list(truth)
    best, best_cost = None, None
    for pick in itertools.product(range(-1, len(screens)), repeat=len(names)):
        used = [p for p in pick if p >= 0]
        if len(set(used)) != len(used):
            continue
        cost = 0.0
        ok = True
        for n, p in zip(names, pick):
            if p < 0:
                cost += 1e6
                continue
            d = math.dist(centroid(truth[n]), centroid(screens[p]))
            if d > 0.5 * short_side(truth[n]):
                ok = False
                break
            cost += d
        if ok and (best_cost is None or cost < best_cost):
            best, best_cost = pick, cost
    pick = best if best is not None else (-1,) * len(names)
    result = {}
    for n, p in zip(names, pick):
        result[n] = None if p < 0 else (p, corner_errors(screens[p], truth[n]))
    matched = {p for p in pick if p >= 0}
    extras = [i for i in range(len(screens)) if i not in matched]
    return result, extras


def score(truth_frames, screens, frame=None):
    """Score against one frame of the truth (named by `frame`) or, by default,
    the frame that fits best (smallest summed worst-corner error, unmatched
    panels last). Returns a dict."""
    cands = [frame] if frame else list(truth_frames)
    best = None
    for name in cands:
        if name not in truth_frames:
            raise KeyError("no truth frame %r (have %s)" % (name, ", ".join(truth_frames)))
        _, panels = truth_frames[name]
        res, extras = match(panels, screens)
        key = (
            sum(1 for r in res.values() if r is None),
            sum(max(r[1]) for r in res.values() if r),
        )
        if best is None or key < best[0]:
            best = (key, name, res, extras)
    _, name, res, extras = best
    return {"frame": name, "panels": res, "extras": extras}


def report(result, screens, tolerance):
    """Lines to print and whether everything is within tolerance."""
    ok = not result["extras"]
    lines = []
    for n, r in result["panels"].items():
        if r is None:
            lines.append("%s: UNMATCHED (no detected screen on this panel)" % n)
            ok = False
            continue
        idx, errs = r
        good = max(errs) <= tolerance
        ok = ok and good
        lines.append(
            "%s: screen %d, max %.2f px, mean %.2f px (corners %s) %s"
            % (n, idx + 1, max(errs), sum(errs) / 4,
               " ".join("%.2f" % e for e in errs), "OK" if good else "FAIL")
        )
    if result["extras"]:
        lines.append(
            "extra screens: %s" % ", ".join("%d" % (i + 1) for i in result["extras"])
        )
    else:
        lines.append("extra screens: none")
    lines.append(
        "%s (truth frame %s, %d screen(s) detected, tolerance %.2f px)"
        % ("PASS" if ok else "FAIL", result["frame"], len(screens), tolerance)
    )
    return lines, ok


def rpc(url, payload, headers):
    req = urllib.request.Request(
        url,
        data=json.dumps(payload).encode(),
        headers=dict(
            headers,
            **{"Content-Type": "application/json",
               "Accept": "application/json, text/event-stream"}
        ),
    )
    with urllib.request.urlopen(req, timeout=120) as resp:
        return resp.headers, resp.read().decode("utf-8", "replace")


def call_tool(url, tool):
    """initialize, notifications/initialized, then tools/call; returns the
    raw body of the tool call's reply."""
    headers, _ = rpc(url, {
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": {"protocolVersion": "2025-03-26", "capabilities": {},
                   "clientInfo": {"name": "tv02-score", "version": "1"}},
    }, {})
    h = {}
    if headers.get("Mcp-Session-Id"):
        h["Mcp-Session-Id"] = headers["Mcp-Session-Id"]
    rpc(url, {"jsonrpc": "2.0", "method": "notifications/initialized"}, h)
    _, body = rpc(url, {
        "jsonrpc": "2.0", "id": 2, "method": "tools/call",
        "params": {"name": tool, "arguments": {}},
    }, h)
    return body


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("url", nargs="?", default="http://tailvision-02/mcp",
                    help="MCP endpoint (default %(default)s)")
    ap.add_argument("--tool", default="capture_debug",
                    choices=["capture_debug", "take_screenshot"])
    ap.add_argument("--reply", help="read a saved reply instead of calling the server")
    ap.add_argument("--truth", default=None,
                    help="tv02_rig.json (default tests/fixtures/tv02_rig.json of this repository)")
    ap.add_argument("--frame", help="truth frame file name (default: best fit)")
    ap.add_argument("--tolerance", type=float, default=2.0)
    a = ap.parse_args(argv)
    truth_path = a.truth
    if truth_path is None:
        import os
        truth_path = os.path.join(os.path.dirname(os.path.abspath(__file__)),
                                  "..", "..", "tests", "fixtures", "tv02_rig.json")
    truth = load_truth(truth_path)
    if a.reply:
        with open(a.reply, encoding="utf-8") as fh:
            raw = fh.read()
    else:
        raw = call_tool(a.url, a.tool)
    screens = parse_screens(reply_text(raw))
    if not screens:
        print("no screen corners in the reply", file=sys.stderr)
        return 2
    lines, ok = report(score(truth, screens, a.frame), screens, a.tolerance)
    print("\n".join(lines))
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
