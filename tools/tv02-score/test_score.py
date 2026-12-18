# SPDX-License-Identifier: MIT
import math
import os
import unittest

import score

HERE = os.path.dirname(os.path.abspath(__file__))
TRUTH = os.path.join(HERE, "..", "..", "tests", "fixtures", "tv02_rig.json")
SAMPLE = os.path.join(HERE, "sample_reply.json")

# Corrected corners printed by src/screen/rig_tests.rs load_truth() (f32), from
# a temporary test that is not committed.
RUST = {
    ("tv02_01.jpg", "m5stack"): [(909.77673, 232.21213), (1052.2346, 219.25772), (1066.0317, 327.78973), (923.5212, 341.16373)],
    ("tv02_01.jpg", "frdm"): [(865.01276, 604.15607), (1064.8661, 477.34686), (1156.844, 625.2047), (956.8053, 749.16626)],
    ("tv02_02.jpg", "m5stack"): [(909.8755, 232.50476), (1052.5223, 219.35596), (1065.7433, 326.92294), (923.52454, 341.74158)],
    ("tv02_02.jpg", "frdm"): [(865.0129, 604.25134), (1064.9612, 477.25162), (1156.939, 625.2996), (956.8049, 749.45197)],
    ("tv02_03.jpg", "m5stack"): [(909.9718, 232.50555), (1052.5221, 219.25876), (1065.744, 327.21164), (923.52625, 342.03046)],
    ("tv02_03.jpg", "frdm"): [(865.0129, 604.25134), (1064.7711, 477.53748), (1156.844, 625.2047), (956.805, 749.35675)],
    ("tv02_04.jpg", "m5stack"): [(910.0714, 232.89542), (1052.8116, 219.84299), (1065.937, 328.0782), (923.62384, 342.31995)],
    ("tv02_04.jpg", "frdm"): [(864.91736, 604.7279), (1064.962, 478.01447), (1157.1289, 625.96454), (956.89966, 749.8329)],
}


def sample_screens():
    with open(SAMPLE, encoding="utf-8") as fh:
        return score.parse_screens(score.reply_text(fh.read()))


class LensTest(unittest.TestCase):
    def test_matches_rust_within_0_05_px(self):
        truth = score.load_truth(TRUTH)
        worst = 0.0
        for (frame, name), want in RUST.items():
            got = truth[frame][1][name]
            for g, w in zip(got, want):
                worst = max(worst, math.dist(g, w))
        self.assertLess(worst, 0.05)

    def test_centre_and_left_edge_midpoint(self):
        lens = score.Lens(2304, 1296)
        self.assertAlmostEqual(lens.f, 982.14, places=1)
        c = lens.undistort((1152, 648))
        self.assertAlmostEqual(c[0], 1152, places=6)
        l = lens.undistort((0, 648))
        self.assertAlmostEqual(l[0], 0, places=6)


class ParseTest(unittest.TestCase):
    def test_numbered_screens(self):
        s = sample_screens()
        self.assertEqual(len(s), 2)
        self.assertEqual(s[1][0], (865.1, 604.4))

    def test_sse_and_plain_text(self):
        with open(SAMPLE, encoding="utf-8") as fh:
            raw = fh.read()
        import json
        sse = "event: message\ndata: " + json.dumps(json.loads(raw)) + "\n\n"
        self.assertEqual(len(score.parse_screens(score.reply_text(sse))), 2)
        text = score.reply_text(raw)
        self.assertEqual(len(score.parse_screens(score.reply_text(text))), 2)

    def test_single_screen_fallback(self):
        s = score.parse_screens("corners (Auto) TL=(1.0,2.0) TR=(5.0,2.0) BR=(5.0,6.0) BL=(1.0,6.0)")
        self.assertEqual(len(s), 1)


class ScoreTest(unittest.TestCase):
    def setUp(self):
        self.truth = score.load_truth(TRUTH)

    def test_sample_passes(self):
        screens = sample_screens()
        res = score.score(self.truth, screens)
        lines, ok = score.report(res, screens, 2.0)
        self.assertTrue(ok, lines)
        self.assertEqual(len(lines), 4)
        for p in res["panels"].values():
            self.assertLess(max(p[1]), 1.0)

    def test_order_independent(self):
        screens = sample_screens()[::-1]
        _, ok = score.report(score.score(self.truth, screens), screens, 2.0)
        self.assertTrue(ok)

    def test_extra_screen_fails(self):
        screens = sample_screens() + [[(100, 100), (200, 100), (200, 175), (100, 175)]]
        res = score.score(self.truth, screens)
        self.assertEqual(res["extras"], [2])
        self.assertFalse(score.report(res, screens, 2.0)[1])

    def test_missing_panel_unmatched(self):
        screens = sample_screens()[:1]
        res = score.score(self.truth, screens)
        lines, ok = score.report(res, screens, 2.0)
        self.assertFalse(ok)
        self.assertIsNone(res["panels"]["frdm"])
        self.assertTrue(any("UNMATCHED" in l for l in lines))

    def test_tolerance(self):
        screens = [[(x + 3, y) for x, y in q] for q in sample_screens()]
        self.assertFalse(score.report(score.score(self.truth, screens), screens, 2.0)[1])
        self.assertTrue(score.report(score.score(self.truth, screens), screens, 4.0)[1])

    def test_bezel_sized_outline_fails(self):
        screens = sample_screens()
        q = screens[0]
        cx, cy = score.centroid(q)
        screens[0] = [(cx + 1.3 * (x - cx), cy + 1.3 * (y - cy)) for x, y in q]
        self.assertFalse(score.report(score.score(self.truth, screens), screens, 2.0)[1])

    def test_cli(self):
        self.assertEqual(score.main(["--reply", SAMPLE, "--truth", TRUTH]), 0)


if __name__ == "__main__":
    unittest.main()
