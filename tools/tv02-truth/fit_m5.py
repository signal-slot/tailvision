#!/usr/bin/env python3
"""Fits the M5Stack LCD's active-area corners on the tv02 fixture frames.

The LCD's black is not the bezel's black: the backlight leaks through the
active area, so it is a few grey levels lighter than the glass around it.
For each side this script samples that step in short runs between the UI's
bright shapes, fits a straight line through the step positions in
undistorted (lens-corrected) coordinates and intersects neighbouring lines.
It prints the corners in raw frame pixels, the line residuals, the spread
over the four frames and the checks described in tests/fixtures/tv02_rig.md.

    python3 tools/tv02-truth/fit_m5.py            # the table
    python3 tools/tv02-truth/fit_m5.py --json     # the corners as json

Needs python3 with numpy and Pillow. Reads tests/fixtures/tv02_0[1-4].jpg.
"""
import json
import os
import sys

import numpy as np
from PIL import Image

FIXTURES = os.path.join(os.path.dirname(__file__), "..", "..", "tests", "fixtures")
FRAMES = ["tv02_01.jpg", "tv02_02.jpg", "tv02_03.jpg", "tv02_04.jpg"]

# lens::IMX708_WIDE at 2304x1296 (src/lens.rs): f = 2.75 mm / 1.4 um on the
# 4608 px wide sensor, optical centre at the frame centre, lambda -0.0365.
W, H = 2304, 1296
CX, CY = W / 2, H / 2
F = 2.75e-3 / 1.4e-6 * (W / 4608)
LAMBDA = -0.0365

# Where the search starts: the lit rectangle seen by eye on a contrast
# stretched crop, raw px, TL TR BR BL. Only the search windows depend on it.
START = [(899.7, 219.2), (1055.6, 204.3), (1070.4, 321.8), (913.9, 337.1)]

LCD = np.array([[0, 0], [320, 0], [320, 240], [0, 240]], float)


def undistort(p):
    """Raw px -> normalised undistorted camera coordinates (unit focal)."""
    p = np.asarray(p, float)
    x, y = (p[..., 0] - CX) / F, (p[..., 1] - CY) / F
    s = 1 / (1 + LAMBDA * (x * x + y * y))
    return np.stack([x * s, y * s], -1)


def distort(u):
    """Inverse of `undistort`."""
    u = np.asarray(u, float)
    x, y = u[..., 0], u[..., 1]
    s = 2 / (1 + np.sqrt(np.maximum(1 - 4 * LAMBDA * (x * x + y * y), 0)))
    return np.stack([x * s * F + CX, y * s * F + CY], -1)


def homography(src, dst):
    a = []
    for (x, y), (u, v) in zip(src, dst):
        a.append([x, y, 1, 0, 0, 0, -u * x, -u * y, -u])
        a.append([0, 0, 0, x, y, 1, -v * x, -v * y, -v])
    return np.linalg.svd(np.array(a))[2][-1].reshape(3, 3)


def apply(h, p):
    p = np.asarray(p, float)
    q = np.concatenate([p, np.ones(p.shape[:-1] + (1,))], -1) @ h.T
    return q[..., :2] / q[..., 2:]


def bilinear(img, p):
    x, y = p[..., 0], p[..., 1]
    x0, y0 = np.floor(x).astype(int), np.floor(y).astype(int)
    fx, fy = x - x0, y - y0
    return (
        img[y0, x0] * (1 - fx) * (1 - fy)
        + img[y0, x0 + 1] * fx * (1 - fy)
        + img[y0 + 1, x0] * (1 - fx) * fy
        + img[y0 + 1, x0 + 1] * fx * fy
    )


def load(name):
    """Luminance (mean of R, G, B) of a fixture frame."""
    im = Image.open(os.path.join(FIXTURES, name)).convert("RGB")
    return np.asarray(im, float).mean(2)


# The runs along each side where the step is measured, in LCD pixels of the
# START rectangle (x along the top and bottom, y along the left and right).
# They leave out the stretches where a bright UI shape (or the dark ring the
# camera's sharpening draws around it) comes within about 10 LCD px of the
# edge: the title text (top, x < 245; left, y < 22), the line chart's ends
# (left, y 80..112; right, y 32..64), the bar chart (left, y 180..230), the
# circle (bottom, x 190..284) and the bright speck outside the bottom right
# corner (right, y > 224).
RUNS = {
    "left": [(22, 80), (112, 180), (230, 238)],
    "right": [(0, 32), (64, 224)],
    "top": [(250, 318)],
    "bottom": [(4, 188), (284, 318)],
}
RUN = 8.0  # LCD px averaged along the side for one step position
STEP = 0.25  # LCD px between profile samples (about 0.12 frame px)
HALF = 14.0  # profile half length, LCD px
SIGMA = 2.0  # Gaussian smoothing of a profile, LCD px (about 1 frame px)
WINDOW = 5.0  # the step is searched within this of the current line, LCD px


def gauss(a, sigma):
    k = np.arange(-int(4 * sigma), int(4 * sigma) + 1)
    w = np.exp(-k * k / (2 * sigma * sigma))
    return np.convolve(np.pad(a, len(k) // 2, mode="edge"), w / w.sum(), "valid")


def side_point(side, s, t):
    """LCD coordinates of the point `t` along `side`, `s` inward of it."""
    return {
        "left": (s, t),
        "right": (320 - s, t),
        "top": (t, s),
        "bottom": (t, 240 - s),
    }[side]


def step_positions(img, h, side):
    """Undistorted points on the dark->light step along one side.

    `h` maps LCD pixels to undistorted coordinates. Each point is the
    strongest inward-rising gradient of the profile across the side,
    averaged over RUN along it, refined with a parabola.
    """
    s = np.arange(-HALF, HALF + STEP / 2, STEP)
    out = []
    for a, b in RUNS[side]:
        n = max(1, round((b - a) / RUN))
        for k in range(n):
            t0, t1 = a + (b - a) * k / n, a + (b - a) * (k + 1) / n
            t = np.arange(t0, t1, 0.5)
            ss, tt = np.meshgrid(s, t)
            lcd = np.stack(side_point(side, ss, tt), -1)
            prof = bilinear(img, distort(apply(h, lcd))).mean(0)
            grad = np.gradient(gauss(prof, SIGMA / STEP), STEP)
            i = int(np.argmax(np.where(np.abs(s) <= WINDOW, grad, -np.inf)))
            den = grad[i - 1] - 2 * grad[i] + grad[i + 1]
            d = 0.0 if den == 0 else (grad[i - 1] - grad[i + 1]) / (2 * den)
            at = np.array(side_point(side, s[i] + d * STEP, (t0 + t1) / 2))
            out.append(apply(h, at))
    return np.array(out)


def fit_line(pts, through=None):
    """Total least squares line (a, b, c), a*x + b*y + c = 0, |(a, b)| = 1,
    with points beyond 2.5 robust sigma dropped. With `through` (a
    homogeneous point) the line is held to pass through it. Returns the
    line, the signed residuals of the kept points and how many were kept."""
    keep = np.ones(len(pts), bool)
    for _ in range(4):
        p = pts[keep]
        if through is None:
            c = p.mean(0)
            n = np.linalg.svd(p - c)[2][-1]
            line = np.array([n[0], n[1], -n @ c])
        else:
            # Lines through `through` are l = alpha*u + beta*v with u, v
            # spanning the plane orthogonal to it; least squares on the
            # algebraic distance, then normalised.
            u, v = np.linalg.svd(through.reshape(1, 3))[2][1:]
            ph = np.concatenate([p, np.ones((len(p), 1))], 1)
            m = np.stack([ph @ u, ph @ v], 1)
            ab = np.linalg.svd(m)[2][-1]
            line = ab[0] * u + ab[1] * v
            line = line / np.hypot(line[0], line[1])
        res = pts @ line[:2] + line[2]
        sig = 1.4826 * np.median(np.abs(res[keep] - np.median(res[keep]))) + 1e-9
        new = np.abs(res) <= max(2.5 * sig, 1e-6)
        if new.sum() < 3 or (new == keep).all():
            break
        keep = new
    return line, res[keep], int(keep.sum())


def meet(l1, l2):
    p = np.cross(l1, l2)
    return p[:2] / p[2]


def fit_frame(img, start=START, rounds=3):
    """Corners (raw px, TL TR BR BL) of the lit rectangle in one frame."""
    raw = np.array(start, float)
    info = {}
    for _ in range(rounds):
        h = homography(LCD, undistort(raw))
        lines = {}
        for side in ("left", "right", "bottom"):
            pts = step_positions(img, h, side)
            lines[side], res, kept = fit_line(pts)
            info[side] = (res, kept, len(pts))
        # The top edge is only free of the title text over its right fifth,
        # too short a run to give its direction. A rectangle seen by a
        # calibrated camera has orthogonal vanishing points: the top line
        # must pass through the point of the bottom line that is orthogonal
        # to the vanishing point of the left and right sides.
        vv = np.cross(lines["left"], lines["right"])
        vh = np.cross(lines["bottom"], vv)
        pts = step_positions(img, h, "top")
        lines["top"], res, kept = fit_line(pts, through=vh)
        info["top"] = (res, kept, len(pts))
        free, _, _ = fit_line(pts)
        und = np.array(
            [
                meet(lines["top"], lines["left"]),
                meet(lines["top"], lines["right"]),
                meet(lines["bottom"], lines["right"]),
                meet(lines["bottom"], lines["left"]),
            ]
        )
        raw = distort(und)
    free_und = np.array([meet(free, lines["left"]), meet(free, lines["right"])])
    info["free_top"] = distort(free_und)
    info["und"] = und
    return raw, info


def metric_aspect(und):
    """Width / height of the rectangle whose corners (TL TR BR BL) are at
    the undistorted normalised points `und`, and the angle between its
    sides in degrees (90 for a true rectangle under this lens)."""
    h = homography(np.array([[0, 0], [1, 0], [1, 1], [0, 1]], float), und)
    a, b = h[:, 0], h[:, 1]
    cos = a @ b / (np.linalg.norm(a) * np.linalg.norm(b))
    return np.linalg.norm(a) / np.linalg.norm(b), np.degrees(np.arccos(cos))


def circle_centre(img, h):
    """Raw px centroid of the UI's white circle (luminance over 200 inside
    a box around it), a sharp bright feature that tracks how far the whole
    picture sits from frame to frame."""
    x0, y0 = np.round(distort(apply(h, np.array([234.0, 172.0])))).astype(int)
    ys, xs = np.mgrid[y0 - 36 : y0 + 37, x0 - 36 : x0 + 37]
    w = np.clip(img[y0 - 36 : y0 + 37, x0 - 36 : x0 + 37] - 200, 0, None)
    return np.array([(w * xs).sum(), (w * ys).sum()]) / w.sum()


def report(name, raw, info):
    px = F  # undistorted normalised -> px at the frame's scale
    print(f"{name:<14}" + "  ".join(f"{x:7.2f},{y:7.2f}" for x, y in raw))
    for side in ("left", "right", "top", "bottom"):
        res, kept, total = info[side]
        print(
            f"    {side:<7} {kept:2d}/{total:2d} runs, line residual rms "
            f"{np.sqrt(np.mean(res**2)) * px:.2f} px, "
            f"standard error {np.std(res) * px / np.sqrt(max(kept - 2, 1)):.2f} px"
        )
    ft = info["free_top"]
    print(
        "    top fitted without the rectangle constraint: TL "
        f"{ft[0][0]:.2f},{ft[0][1]:.2f} TR {ft[1][0]:.2f},{ft[1][1]:.2f}"
    )
    asp, ang = metric_aspect(info["und"])
    u = info["und"] * px
    d = lambda i, j: np.hypot(*(u[i] - u[j]))
    print(
        f"    sides (corrected px) top {d(0, 1):.2f} bottom {d(3, 2):.2f} "
        f"left {d(0, 3):.2f} right {d(1, 2):.2f}; image aspect "
        f"{(d(0, 1) + d(3, 2)) / (d(0, 3) + d(1, 2)):.4f}, metric aspect "
        f"{asp:.4f} (4:3 = 1.3333)"
    )


def main():
    frames = [load(f) for f in FRAMES]
    mean = sum(frames) / len(frames)
    print("M5Stack LCD, lit rectangle; raw frame px, TL TR BR BL\n")
    print("Fit on the mean of the four frames (three rounds from START):")
    best, info = fit_frame(mean)
    report("mean of 4", best, info)
    h = homography(LCD, undistort(best))

    print("\nConsistency: the same fit on parts of the data, one round from")
    print("the mean fit; distance of each corner from the mean fit, px:")
    parts = [(f, frames[i]) for i, f in enumerate(FRAMES)]
    parts += [
        ("frames 1+2", (frames[0] + frames[1]) / 2),
        ("frames 3+4", (frames[2] + frames[3]) / 2),
        ("frames 1+3", (frames[0] + frames[2]) / 2),
        ("frames 2+4", (frames[1] + frames[3]) / 2),
    ]
    for name, img in parts:
        raw, _ = fit_frame(img, start=best, rounds=1)
        dist = np.hypot(*(raw - best).T)
        print(
            f"    {name:<12}"
            + "  ".join(f"{x:7.2f},{y:7.2f}" for x, y in raw)
            + "   dist "
            + " ".join(f"{v:.2f}" for v in dist)
        )

    print("\nFrame-to-frame shift of the picture (centroid of the UI's white")
    print("circle against the mean of 4), raw px:")
    c0 = circle_centre(mean, h)
    result = {}
    for f, img in zip(FRAMES, frames):
        shift = circle_centre(img, h) - c0
        result[f] = np.round(best + shift, 1).tolist()
        print(f"    {f}  dx {shift[0]:+.2f}  dy {shift[1]:+.2f}")

    print("\nTruth per frame = mean fit + that frame's shift (raw px):")
    for f in FRAMES:
        print(f"    {f}  " + "  ".join(f"{x:6.1f},{y:6.1f}" for x, y in result[f]))
    if "--json" in sys.argv:
        print(json.dumps(result))


if __name__ == "__main__":
    main()
