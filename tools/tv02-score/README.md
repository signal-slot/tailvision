# tv02-score

Scores the corners that tailvision's `capture_debug` (or `take_screenshot`)
reports against the hand-checked truth of the tailvision-02 rig
(`tests/fixtures/tv02_rig.json`). Python 3, standard library only.

    python3 tools/tv02-score/score.py [URL] [--tool capture_debug|take_screenshot]
    python3 tools/tv02-score/score.py --reply saved_reply.json --truth tests/fixtures/tv02_rig.json

- `URL` defaults to `http://tailvision-02/mcp` (streamable HTTP: `initialize`,
  `notifications/initialized`, then `tools/call` with default arguments).
  `--reply FILE` reads a saved reply instead (JSON-RPC response, SSE stream or
  plain text) and contacts nothing.
- The numbered `screen N: TL=… TR=… BR=… BL=…` corners are parsed. Truth raw
  corners are mapped to corrected-frame pixels with the IMX708_WIDE division
  model of `src/lens.rs` (λ −0.0365, f 982.14, centre 1152,648 at 2304×1296).
- Each panel (`m5stack`, `frdm`) is matched to the detected screen whose centroid
  lies within half the panel's short side; one line per panel gives max and mean
  corner error in px, then unmatched panels and extra screens.
- The truth file has several frames; by default the best-fitting one is used
  (`--frame tv02_02.jpg` picks one).
- Exit status 0 only if both panels match with max error ≤ `--tolerance`
  (default 2.0) and there are no extra screens; 1 otherwise; 2 if the reply has
  no corners.

Tests: `python3 -m unittest discover tools/tv02-score`. They include a check
that the lens mapping agrees with the corrected corners printed by
`rig_tests.rs` `load_truth()` within 0.05 px. `sample_reply.json` is a
hand-made reply in the `describe()` format, not a recording.
