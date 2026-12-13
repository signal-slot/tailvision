#!/usr/bin/env python3
"""Load STL files as written by case.py and check them with manifold3d.

Run:  python3 check_stl.py                  checks stl/*-lichee.stl
      python3 check_stl.py stl/*.stl        checks the files given
Prints, per file: manifold status (NoError = watertight and manifold), the
number of separate bodies, volume and bounding box; exits 1 if a file is not
NoError, is not exactly one body or has no volume.

case.py itself prints the clearances (board, lens window, USB-C plug,
microSD card, cable) for the LicheeRV variant, from the solids before export.
"""
import glob
import os
import struct
import sys

import numpy as np
from manifold3d import Manifold, Mesh


def load_stl(path):
    with open(path, "rb") as f:
        data = f.read()
    n = struct.unpack_from("<I", data, 80)[0]
    rec = np.frombuffer(data, dtype=[("n", "<f4", 3), ("v", "<f4", (3, 3)), ("attr", "<u2")],
                        count=n, offset=84)
    tri = rec["v"].reshape(-1, 3)
    verts, idx = np.unique(tri, axis=0, return_inverse=True)   # weld the shared corners
    return Manifold(Mesh(vert_properties=np.ascontiguousarray(verts, dtype=np.float32),
                         tri_verts=np.ascontiguousarray(idx.reshape(-1, 3), dtype=np.uint32)))


def main():
    here = os.path.dirname(os.path.abspath(__file__))
    paths = sys.argv[1:] or sorted(glob.glob(os.path.join(here, "stl", "*-lichee.stl")))
    bad = 0
    for p in paths:
        m = load_stl(p)
        status = m.status().name
        bodies = len(m.decompose()) if status == "NoError" else 0
        vol = m.volume()
        bb = m.bounding_box()
        ok = status == "NoError" and bodies == 1 and vol > 0
        bad += not ok
        print(f"{'ok ' if ok else 'BAD'} {os.path.basename(p):18s} status {status}, {bodies} body, "
              f"volume {vol:.1f} mm3, {bb[3]-bb[0]:.1f} x {bb[4]-bb[1]:.1f} x {bb[5]-bb[2]:.1f} mm")
    sys.exit(1 if bad or not paths else 0)


if __name__ == "__main__":
    main()
