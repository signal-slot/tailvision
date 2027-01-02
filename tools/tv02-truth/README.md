# tv02-truth

`fit_m5.py` measures the corners of the M5Stack's LCD (its active area) on
the tailvision-02 fixture frames `tests/fixtures/tv02_01.jpg` ..
`tv02_04.jpg`, from the step of the LCD's glowing black against the bezel.
It is how the `m5stack` entries of `tests/fixtures/tv02_rig.json` were
made; `tests/fixtures/tv02_rig.md` ("M5Stack re-measurement") explains the
method and quotes its output.

    python3 tools/tv02-truth/fit_m5.py           # corners, residuals, checks
    python3 tools/tv02-truth/fit_m5.py --json    # also the per-frame corners as json

Needs python3 with numpy and Pillow. It reads the four JPEGs and writes
nothing; it takes a few seconds. The numbers are deterministic.

The script is specific to these frames: the runs of each side it measures
(`RUNS`) are chosen around this UI's shapes, and the start rectangle
(`START`) was picked by eye.
