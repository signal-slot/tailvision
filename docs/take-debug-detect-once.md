# take_debug: detect once? (plan #615, item b-debug-once)

Candidate 5 of docs/debug-peak-memory.md: with no `manual_corners`, no cached
reuse, no `region` and no `screen` number, `debug_from_shot`
(src/pipeline.rs) runs `screen::detect_all` and then `resolve_corners` →
`detect_corners` runs `screen::detect` on the same frame. The idea was to let
`detect_corners` pick its quad from the `all` it is given and skip the second
detection.

**Result: not possible without changing replies.** `screen::detect` is not a
function of `screen::detect_all`, neither by construction nor on the
fixtures. src/pipeline.rs is unchanged. What src/screen* (held by #472) would
have to expose to save the CPU is at the end.

## 1. By construction (src/screen.rs at dec4768, read only)

The two are separate detectors. They share only their first step.
(`git diff 549dba3 dec4768 -- src/screen.rs src/screen` is empty: the code
read here is the one the item names.)

| | `detect(frame, min_area_ratio, lens)` | `detect_all(frame, min_area_ratio, lens)` |
|---|---|---|
| shared first step | `detection_copy`: 480 px copy, lens-corrected, blank check | same |
| candidates | `find_screen_quad` → `screen_candidates` (canny + Otsu brightness masks + UI content), scored frame-wide | `find_all_screens_from` → `multi::outlines_from` (straight-edge outlines), plus `glowing_screens` in a dark room |
| selection | `best_single` (frame-wide score); then two overrides: `best_each` + `dark_between` (a pick holding several screens), and `multi::sides_and_outlines` (the pick is none of the outlined screens) | every outline that passes `plausibility::plausible` on the camera pixels, plus `small_panels` (min_area_ratio < 0.1), sorted left to right |
| empty / failure | `Err` only if `best_single` finds nothing | `Err` if no outline passes plausibility and no small panel is found |

So:

* `detect` can return `Ok(q)` while `detect_all` returns `Err`, because plausibility
  rejects every outline or there is no straight-edge outline at all.
  `debug_from_shot` maps that `Err` to `[]` (`unwrap_or_default`). There is
  then nothing to pick from, yet take_screenshot and capture_debug both give
  corners today.
* `detect` can return a quad that is in no element of `detect_all`. Its
  candidates come from `screen_candidates` (brightness and content masks),
  which `detect_all` never builds. Only the `sides_and_outlines` override
  returns a `multi` outline (`outlines[0]`, best by score, not by position).
* `detect_all`'s order is left to right, not by score. Its first, largest or
  best-scored element has no fixed relation to `detect`'s pick.

capture_debug documents its corners as "the corners take_screenshot would
use". take_screenshot (`screen_from_shot`, `all = None`) calls `detect`. A
pick from `all` would break that promise on the frames below.

## 2. On the fixtures (host, release build)

A temporary `#[ignore]` test in src/pipeline.rs (removed again, see the
appendix) ran `detect` and `detect_all` with `min_area_ratio = 0.05` (the
default) on every frame fixture: am62p_0x, am62p_region_01, lens_am62p_0x,
lens_tv01_0x, scene01-05 and tv02_0x. The `*_debug.jpg` files were left out
because they are annotated outputs, not frames. Each frame ran without a lens
and with `lens::IMX708_WIDE.at(w, h, None)`. For each `detect_all` candidate
the table gives the largest corner distance (px) to `detect`'s quad.

| fixture | lens | detect | detect_all | max corner distance to detect's quad, per candidate (left → right) |
|---|---|---|---|---|
| am62p_01..05 | no / yes | Ok | **Err** (no screen-like quadrilateral) | (10 of 10 runs) |
| lens_tv01_01..03 | no / yes | Ok | **Err** | (6 of 6 runs) |
| scene01_dark_ui_slint | no | Ok | **Err** | |
| scene01_dark_ui_slint | yes | Ok | 1 | [2043] |
| scene02_dashboard_dark | no / yes | Ok | 1 | [1179] / [1176] |
| scene03_bright_tablet_bezel | no / yes | Ok | 1 | [19] / [16] |
| scene04_three_screens_wide | no | Ok | 2 | [1920, 19] |
| scene04_three_screens_wide | yes | Ok | 2 | [2049, 1777] |
| scene05_three_screens_lit | no / yes | Ok | 3 | [1554, **0**, 2170] / [1525, **0**, 2026] |
| am62p_region_01 | no / yes | Ok | 2 | [1271, **0**] / [1247, **0**] |
| lens_am62p_01..05 | no | Ok | 1 | 5, 14, 10, 17, 15 |
| lens_am62p_01..05 | yes | Ok | 1 | 15, 27, 44, 36, 12 |
| tv02_01 | no | Ok | 2 | [582, 586] |
| tv02_01 | yes | Ok | 1 | [272] |
| tv02_02 | no / yes | Ok | 2 | [273, 585] / [561, 576] |
| tv02_03 | no / yes | Ok | 2 | [274, 585] / [272, 577] |
| tv02_04 | no / yes | Ok | 2 | [273, 584] / [270, 575] |

Of 46 runs (23 frames, without and with the lens):

* 17: `detect_all` errs while `detect` succeeds;
* 13 (all 8 tv02 runs, scene01 with the lens, scene02, scene04): `detect`'s
  quad is hundreds of pixels from every candidate;
* 12 (lens_am62p_*, scene03): one candidate, 5-44 px off, because the two
  detectors refine differently;
* 4 (scene05, am62p_region_01): `detect`'s quad is exactly an element of
  `detect_all`, and it is the second one, not the first or the largest.

Example, tv02_01 with the wide lens (corrected-frame pixels):

```
detect     = [(700, 49), (1247, 40), (1236, 505), (719, 514)]
detect_all = [[(906, 227), (1048, 213), (1061, 329), (920, 343)]]
```

and am62p_01 with no lens: `detect` = [(441, 96), (4502, 182), (4454, 2582),
(384, 2515)], `detect_all` = Err. Whichever is right, the two answers differ,
and switching capture_debug to a pick from `detect_all` would change its
`corners` (and on am62p_0x turn a reply into an error or into no corners).
Which of the two is right is #472's question, not this item's.

## 3. Host CPU time of debug_from_shot (before; there is no after)

Per-thread CPU (`getrusage(RUSAGE_THREAD)`), mean of 5 runs, release build,
AMD Ryzen Threadripper PRO 5975WX, at dec4768. The request is the default one
(no region, no screen, empty cache) with `min_area_ratio = 0.05` and JPEG
quality 85, on the 2304x1296 tv02 frames. `detect` and `detect_all` were also
timed alone on the decoded frame.

| fixture | lens | debug_from_shot | detect alone | detect_all alone |
|---|---|---|---|---|
| tv02_01 | no | 337 ms | 203 ms | 98 ms |
| tv02_01 | IMX708_WIDE | 372 ms | 99 ms | 98 ms |
| tv02_03 | no | 291 ms | 130 ms | 121 ms |
| tv02_03 | IMX708_WIDE | 421 ms | 119 ms | 112 ms |

The second detection (`detect`) is 27-60 % of debug_from_shot's CPU on the
host. That is the 1.8 s per call on the C906 that candidate 5 names. Since no
fix lands, there is no "after". Item d-timing has no fix to time and can only
take the baseline on rt1170-01-tailvision.

`min_area_ratio` matters for the number: `Options::default()` gives 0.0, and
only src/main.rs fills in 0.05. With 0.0 `detect` alone costs 180-350 ms on
the same frames, because `screen_candidates` then keeps every small contour.

## 4. Handoff for #472 (src/screen*)

Everything that would save the time lives in src/screen*. In order of how
much it saves without changing a reply:

1. **One call that returns both answers**: something like
   `screen::detect_both(frame, min_area_ratio, lens) -> (Result<Quad>, Result<Vec<Quad>>)`
   (or a `Detection` value built once, with `.single()` and `.all()`). It
   would compute these only once:
   * `detection_copy` (resize to 480 px, lens correction, blank check);
   * the edge pixels: `detect_all` computes `multi::edges(&small)`, and
     `find_screen_quad` computes them again in `multi::sides_and_outlines`
     (`edgels(rgb)`);
   * the `multi` outlines: `sides_and_outlines` runs `outlines_of` +
     `separate` with the same `min_area_ratio` that `detect_all` passes to
     `outlines_from`.

   `screen_candidates`, `best_single`/`best_each`, `dark_between` and the
   `sides` check are `detect`'s own and still run. Both results stay
   bit-identical. pipeline.rs would then call it in `debug_from_shot` only
   when `req.region`, `req.screen` and `manual_corners` are unset and no
   cached reuse applies, and pass the quad and the list on. That is a small
   pipeline.rs change (a new `Option<Quad>` beside `all`) once screen
   exposes the call.
2. **A `detect` that takes precomputed parts**, e.g.
   `detect_from(prepared, min_area_ratio)` with
   `prepare(frame, lens) -> Prepared { small, f, edges, outlines }`, as the
   building block for (1).
3. **Changing what capture_debug reports** (corners = a pick from
   `detect_all`) would remove the second detection entirely. It changes
   replies on most fixtures (section 2) and breaks "the corners
   take_screenshot would use", unless take_screenshot changes the same way.
   That needs an owner decision on which detector is authoritative. It is not
   a refactor.

Until then the double detection stays. It costs CPU only, no peak memory
(docs/debug-peak-memory.md: the two run one after the other).

## Appendix: the comparison test

It was added temporarily to the end of src/pipeline.rs and removed before
the commit. Run with
`cargo test --release --bin tailvision detect_vs_detect_all -- --ignored --nocapture`.

```rust
#[cfg(test)]
mod tmp_detect_vs_all {
    use super::*;
    #[test]
    #[ignore]
    fn detect_vs_detect_all() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");
        let mut names: Vec<String> = std::fs::read_dir(dir).unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| {
                ["tv02_", "am62p_", "lens_", "scene"].iter().any(|p| n.starts_with(p))
                    && (n.ends_with(".jpg") || n.ends_with(".png"))
                    && !n.contains("debug")
            })
            .collect();
        names.sort();
        // Largest corner distance between two quads.
        let ml = |a: &Quad, b: &Quad| a.0.iter().zip(b.0.iter())
            .map(|(p, q)| ((p.0 - q.0).powi(2) + (p.1 - q.1).powi(2)).sqrt())
            .fold(0f32, f32::max);
        for n in names {
            let frame = image::open(format!("{dir}/{n}")).unwrap().to_rgb8();
            for wide in [false, true] {
                let lens = wide.then(|| crate::lens::IMX708_WIDE.at(frame.width(), frame.height(), None));
                let d = screen::detect(&frame, 0.05, lens.as_ref());
                let a = screen::detect_all(&frame, 0.05, lens.as_ref());
                match (&d, &a) {
                    (Ok(q), Ok(all)) => println!("RESULT {n} lens={wide} n={} dists={:?}",
                        all.len(), all.iter().map(|c| ml(q, c) as i32).collect::<Vec<_>>()),
                    _ => println!("RESULT {n} lens={wide} detect_ok={} detect_all_ok={}", d.is_ok(), a.is_ok()),
                }
            }
        }
    }
}
```

The timing in section 3 came from a second `#[ignore]` test in the same
module. It built a `capture::Shot` from the fixture JPEG (fourcc `MJPG`, no
crop) and called `debug_from_shot` with a `ScreenRequest` that sets only
`lens`, `jpeg_quality = 85` and `options.min_area_ratio = 0.05`, and a fresh
`CornerCache`. It read `getrusage(RUSAGE_THREAD)` user+system time around
that call and around `detect` and `detect_all` alone.
