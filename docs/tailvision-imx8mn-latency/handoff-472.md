# Handoff to plan #472: detection and region path on tailvision-imx8mn (plan #635, item handoff-472)

Written from the merged docs of plan #635 and docs/tailvision-imx8mn-check.md (plan #620). No code changed, no
device touched, nothing re-measured here. **Every number below is copied from the source named next to it; none is new.**
Source keys:

* **[obs]** docs/tailvision-imx8mn-latency/imx8mn-observe.md (board: tailvision-imx8mn, 2026-12-30, installed binary
  not main's tip, exact commit unknown).
* **[check]** docs/tailvision-imx8mn-check.md (board: tailvision-imx8mn, plan #620, SD image built from main 2026-12-27).
* **[hist]** docs/tailvision-imx8mn-latency/host-region-timing.md (host only, x86-64, `cargo test --release`).
* **[hmem]** docs/tailvision-imx8mn-latency/host-region-memory.md (host only, counting allocator).
* **[tv01]** docs/tailvision-imx8mn-latency/tv01-observe.md (board: tailvision-01, 2026-12-31).

**Addendum 2027-01-02:** board numbers for the guard and the large region are in the "Addendum: board numbers" after section 8.
Where it replaces a statement below, it says so. The text above is otherwise unchanged.

Tags: **BOARD** = measured on a unit; **HOST** = measured on the x86-64 task machine; **ARITH** = arithmetic on other numbers.
Board behaviour is not claimed from host results.

## 1. Short version for #472

1. The large region `[330,260,1410,1250]` (1080x990) never answered on tailvision-imx8mn. BOARD [obs] section 1/3: the kernel
   OOM-killed `tailvision` about 8 s after the call, twice out of two, with an empty reply; anon RSS at the kills was 55628 kB
   and 55216 kB. The ~124 s no-answer of [check] (3 of 3 calls, client side only) was not reproduced as a cut; [obs] calls the
   death plus a client waiting on a closed connection "most likely" but says that is a hypothesis for the 124 s number.
2. The memory goes into `screen::detect_in` (src/screen.rs), not the pipeline. HOST [hmem] sections 2-3: 47.25 MiB of the
   55.79 MiB peak is the whole-frame `imageops::resize` (Triangle) that `detect_in` does when the box's long side exceeds
   2 x `DETECT_SIZE` = 960 px: a 40.50 MiB RGBA-f32 intermediate (2304x1152x16 = 42 467 328 B) plus a 6.75 MiB resized copy
   (2048x1152x3 = 7 077 888 B), on top of the 8.54 MiB frame. Only the 480x440 crop is used by the detector afterwards.
3. A memory guard was added in src/pipeline.rs (merged item mem-fix): the large region is now refused before detection with an
   error, so the client gets an answer instead of a dead process. It does not make the large region work; that needs a change in
   `detect_in` (#472's file). See section 3.
4. Separately from size, detection quality on this scene is poor and unstable (section 5). That is the original #620 handoff;
   it is repeated here only to keep the stills and the region numbers together.

## 2. Timings per region size

### 2a. On the board, tailvision-imx8mn (BOARD)

End-to-end `take_screenshot` wall time seen by the client. Stages in the pipeline log are capture + decode + detect + warp_encode.

| Request | Wall time | Result | Source |
|---|---|---|---|
| no region, plain | 22.4 s, 18.8 s (task machine, via the tailnet) | image | [obs] section 1 |
| no region, plain | 16.2 s; `output_width=800`: 43.2 s | image (wrong area) | [check] section 3 / section 4 rows 1, 13 |
| `region=[470,350,1310,1120]` (840x770) | 13.1 s | image | [obs] section 1 |
| `region=[470,350,1310,1120]` | 21.4 s | image, usable, ~70 px of the panel's left edge cut | [check] section 4 row 14 |
| `region=[440,340,1310,1120]` + `rotation_degrees=90` (870x780) | 18.1 s | image, only the right two thirds | [check] section 4 row 15 |
| `region=[330,260,1410,1250]` (1080x990) | no reply, each given up after about 124 s, 3 of 3 | transport dropped (client side only) | [check] section 4 rows 10-12 |
| `region=[330,260,1410,1250]` | 8.1 s and 8.0 s, reply 28 bytes (headers and an empty event) | process OOM-killed at 03:52:18 and 03:52:49 | [obs] section 1 |

Pipeline stages (BOARD, [obs] section 1, syslog `tailvision::pipeline`, ms capture / decode / detect / warp_encode):
plain 4546 / 861 / 2791 / 4681 and 4589 / 865 / 2993 / 4347; small region 4365 / 883 / 5406 / 695. The large region logs
nothing (killed before the line). The wall time minus the stage sum (3-9 s for ~1 MB bodies) is tailnet transfer, which is
slow on this unit (31-122 KB/s for HTTP, [obs] summary 2); the same transfer on tailvision-01 is not slow ([tv01] summary 3).
So wall times above are not detection times. The service-only numbers for the detector on this unit are the "detect" column
above (2.8-5.4 s on no region and the small region).

On tailvision-01 (BOARD, [tv01] sections 1-2) only the plain call was timed: 11.1-13.2 s wall, stage sums 10.7-12.3 s, detect
2.19-3.42 s. **No region, and not the large region, was sent to tailvision-01** (item tv01-large-region, not part of this
document). The reply texts there show unstable corners (fill 61 %, 64 %, 47 %, [tv01] section 2).

### 2b. On the host (HOST, [hist] section 2, ms, mean of 3, `detect_in(frame, region, None)` on `raw.jpg` 2304x1296)

| Region (w x h) | box | decode | detect | total |
|---|---|---|---|---|
| none | - | 17.4 | 90.3 | 107.7 |
| 840x770 | [470,350,1310,1120] | 16.3 | 164.6 | 180.9 |
| 870x780 | [440,340,1310,1120] | 17.7 | 173.7 | 191.5 |
| 900x830 | [400,300,1300,1130] | 19.2 | 168.3 | 187.5 |
| 960x880 | [380,290,1340,1170] | 18.0 | 59.2 | 77.3 |
| 1020x940 | [360,280,1380,1220] | 19.6 | 346.5 | 366.1 |
| 1080x990 | [330,260,1410,1250] | 19.4 | 432.6 | 452.1 |

Reading it ([hist] section 3): detect cost steps up by ~180 ms above a 960 px long side, because of the whole-frame resize;
960x880 is fast (59 ms) because `all_outlines` found two outlines and returned early, a content effect and not a size effect.
For every large box `all_outlines` returned n=0 and the code fell back to `find_screen_quad(&crop, 0.1)` (~190 ms host); the
1080x990 quad (654,260) (1408,260) (1408,1248) (596,1248) is clamped to the box edges, so it is the box and not the panel.
`raw.jpg` has the green/yellow outlines drawn on it ([hist] section 1), so these are not pristine-frame times.

**Do not read the host table as board time.** [hist] section 4 gives a board *estimate* by an old C906 ratio (~28x, range
23-32x: 1080x990 about 12.7 s, 840x770 about 5 s); that is ARITH, it was not measured on a unit, and [hist] itself says it does
not transfer to tailvision-imx8mn. The conclusion that does hold ([hist] section 4, from host ratios): the large box costs only
~2.6x the 840x770 box, so detector cost does not explain a ~124 s no-answer; memory does ([obs], [hmem]).

## 3. Peak memory of the large-region path, and the guard

HOST [hmem] section 1 (live heap, lens on, MiB; counting allocator; real `pipeline::screen_from_shot` peak equals the stage
replay in every case):

| Region | detect-stage peak | overall peak |
|---|---|---|
| [330,260,1410,1250] (1080x990) | **55.79** | 55.79 (detect) |
| [470,350,1310,1120] (840x770) | 13.18 | 13.18 (detect) |
| [440,340,1310,1120] (870x780) | 15.63 | 15.63 (detect) |
| no region | 12.99 | 14.03 (rectify) |

Everything after detection is under 11 MiB for every region; the camera JPEG is freed before detection and the frame before
the encode, so nothing in src/pipeline.rs, src/main.rs or src/mcp_content.rs holds memory that matters ([hmem] section 3).
Boxes of 960 px or less skip the resize and peak at 4-7 MiB over the frame.

BOARD correlation ([obs] section 3): `tailvision` died at anon-rss 55628 kB / 55216 kB, total-vm ~78 MB, on a unit with 130868 kB
total RAM, no swap, `tailscaled` at VmRSS 48.8 MB, `active_file:8 inactive_file:7` pages and `free:356` at the first kill. The
host 55.79 MiB agrees with the board's ~55 MB, but [hmem] states the counter measures live heap and the unit's figure is RSS
anon, "which agrees but is not the same number"; musl's allocator was not measured.

### The guard (src/pipeline.rs, merged item mem-fix; code read, not run here)

* `region_resize_bytes(size, region)` mirrors `detect_in`'s box arithmetic and returns `fw * nh * 16 + nw * nh * 3` when
  `g = min(2 * 480 / max(rw, rh), 1) < 1`, else 0. For 1080x990 on 2304x1296 that is 42 467 328 + 7 077 888 = 49 545 216 B
  (the same bytes [hmem] section 2 measured; the code comment says tests/region_peak_memory.rs pins it).
* `check_region_memory` reads `MemAvailable` from `/proc/meminfo` (`mem_available`, with a `MemProbe` test seam). It refuses with
  an error when `need + REGION_DETECT_MARGIN` (8 MiB) exceeds `MemAvailable`; with no reading it refuses nothing. The text
  tells the caller to use a region of at most 960 px on its long side or pass `manual_corners`. `manual_corners` and
  `reuse_detection` hits skip detection, so they skip the guard. The refused call is not cached.
* ARITH from numbers in this repo: need + margin = 49 545 216 + 8 388 608 = 57 933 824 B = 55.25 MiB. Idle `MemAvailable` on
  tailvision-imx8mn was "~50 MB" ([obs] section 3) and 47600 kB on tailvision-01 ([tv01] section 4). Both are below 55.25 MiB,
  so the large region should be refused on both units at idle. **That is a prediction, not a board result**: whether the guard
  fires on a unit, what the client sees and how long it takes is for item imx8mn-verify (docs/tailvision-imx8mn-latency/
  imx8mn-verify.md, not merged when this was written; see the addendum). [obs] also warns that `MemAvailable` overstates headroom on this unit
  (its "Cached" 47 MB was not droppable file cache; only ~60 KB of file pages were left at the kill), so the guard is
  an estimate that may be optimistic as well as pessimistic.
* The guard leaves the cause in place. With it the large region is refused (~8.5-10.6 MiB peak, the decode peak, [hmem]
  section 5, an estimate); without a change in `detect_in` the large region will always be refused on a unit this size.
  [hmem] section 5 suggests lowering the threshold once #472's change lands (then ~13-16 MiB, host).

### Options inside #472's files (from [hmem] section 4 and [hist] section 5; none implemented or tried)

* sample the crop directly from the frame with a small box prefilter, as the `g == 1` path does;
* resize only the box plus the `EDGE_PAD` margin, not the whole frame, or filter the crop in row strips;
* lower `g` so the intermediate is small.

[hmem] estimates any of them brings the large region to the 13-16 MiB the smaller boxes show and removes the ~180 ms step
(host). Edges will move slightly with a different prefilter: re-run `tv02_region_corners_within_2px` and the `region_edge_tests`.
If the resize changes, `region_resize_bytes` in src/pipeline.rs (a mirror of it) must change with it, or the guard
over- or under-refuses.

## 4. OOM behaviour

All BOARD, tailvision-imx8mn, [obs] section 3 unless noted:

* Kill lines: `Out of memory: Killed process 1505 (tailvision) total-vm:78772kB, anon-rss:55628kB` and process 1619,
  `anon-rss:55216kB`, both invoked from `tokio-rt-worker`.
* The call dies ~8 s in; the client sees headers and an empty SSE event (28 bytes), no JSON-RPC answer.
* `S96tailvision` restarted the service within 4 s each time; the in-memory corner cache was reset. Calls after the kills were
  not slowed by an abandoned call. The camera lock went with the process.
* One sampled `/debug.jpg` (not a region call) took the whole unit to `AnonPages` 67 MB with `tailvision` RSS 29 MB and
  `MemAvailable` down to 23 MB, and survived. So even a plain debug frame leaves little room beside `tailscaled`.
* [check] saw the same large region fail three times as "transport dropped mid-call" after ~124 s and the unit still answered
  `list_formats` at once; nothing was known about OOM then. No OOM line is in [tv01]'s dmesg on tailvision-01 (ring covers
  about 13.7 h), but it never saw a region.
* Not measured: `tailvision` RSS per second during a region call, musl allocator behaviour, the unit's `MemAvailable` during
  a call ([hmem] "Not measured").

## 5. Stills and regions used

Stills (all in docs/tailvision-imx8mn-check/, from tailvision-imx8mn, [check] section 1 table): `debug.jpg` and `raw.jpg`
(lens-corrected 2304x1296 frame with outlines), `screenshot-auto.jpg` (662x779) and `screenshot-auto-2.jpg` (800x535) (plain
calls), `screen-1-of-2.jpg` (125x86) and `screen-2-of-2.jpg` (96x85) (`screen=N`), `screenshot-region.jpg` (742x739) and
`screenshot-region-rot90.jpg` (775x604). The host timing and memory runs used `raw.jpg` as input ([hist] section 1,
[hmem] intro): it has overlays, so it is not a pristine frame; [hist] section 5 asks for a clean frame from the unit for
detection experiments if one can be pulled. The five uncorrected `/shot.jpg` frames of [check] step 5 are not committed.

Regions used: `[470,350,1310,1120]`, `[440,340,1310,1120]` (with rotation 90), `[330,260,1410,1250]` ([check] section 4), plus
the other box sizes in [hist] section 2 (host only, never sent to a board). Scene: a **round** DJ-deck display in a round
black bezel, lit panel bounding box x 500-1280, y 380-1090 ([check] section 4).

Detection results on the board ([check] "Handoff to plan #472" table, unchanged and not re-verified here): plain call outlines
13 % and 14 % fill (left half of the display plus desk) and once 76 % (desk and floor); `screen=N` always returned a key of the key
pad, never the display, and the count M was 0, 1 or 2 with the scene unchanged; with a region the quad followed the
region's own edge (x = 1308.2 is the clamped box edge) and moved by hundreds of pixels for a 30 px change of the box. On
tailvision-01 the plain call also changed corners and fill call to call (47-64 %, [tv01] section 2), a different scene.

## 6. Which numbers came from where

| Number or claim | Where | Source |
|---|---|---|
| OOM kill ~8 s after the large-region call, anon-rss ~55 MB, 2 of 2 | BOARD tailvision-imx8mn | [obs] |
| ~124 s no-answer, 3 of 3 | BOARD tailvision-imx8mn, client side only | [check] |
| 13.1-22.4 s plain/small-region wall; stage ms | BOARD tailvision-imx8mn | [obs], [check] |
| 11.1-13.2 s plain wall, detect 2.19-3.42 s | BOARD tailvision-01 | [tv01] |
| detect ms per region size (59-433 ms) | HOST | [hist] |
| 55.79 / 13.18 / 15.63 / 14.03 MiB peaks, 47.25 MiB resize | HOST | [hmem] |
| 12.7 s, 5 s, 3 s "on the board" | ARITH (C906 ratio), not measured on a unit | [hist] section 4 |
| guard refuses the large region at idle | ARITH, not run on a board | this document, from [obs], [tv01], src/pipeline.rs |

## 7. Open questions for #472

1. Does the large region work on tailvision-imx8mn once `detect_in` no longer resizes the whole frame? The host predicts a
   13-16 MiB peak ([hmem]); no board has run it. Item imx8mn-verify tests the guard, not a `detect_in` change.
2. Is the memory guard still needed after that change, and what threshold? It is calibrated to the resize ([hmem] section 5).
   The `region_resize_bytes` mirror must follow any change in `detect_in`'s box arithmetic.
3. For a round or dark panel, what should a region return? Large boxes fall back to `find_screen_quad` and return the box
   border ([hist] section 3); small boxes returned quads that cut one side ([check] section 4). Is an axis-aligned bounding box
   of the region the right answer when no quadrilateral exists?
4. Detection is unstable on a still scene: M of 0/1/2, 13 % vs 76 % fill ([check]), and changing corners on tailvision-01
   ([tv01]). Can the detector be made deterministic, and should multi-screen numbering ignore ~0.2 %-of-frame candidates (keys)?
5. A clean, non-overlaid frame from tailvision-imx8mn would make host experiments valid; `raw.jpg` has outlines drawn on it.
6. Stage "detect" on this unit was 2.8-5.4 s ([obs]) against 0.09-0.43 s on the host ([hist]); the ratio was not measured as such
   (different frames, a different pipeline stage mix). If #472 changes detect cost, the board time per region size still has to
   be measured on a unit.
7. Not known: the exact commit of the binary on each unit ([obs] section 4, [tv01] section 5), so none of the board numbers is
   tied to a commit of `src/screen*`.

## 8. What was not done here

No board was touched, no number was re-measured, and the guard was read, not run. The tailnet transfer slowness of
tailvision-imx8mn is not a #472 matter and is left to the other items of plan #635.

## Addendum: board numbers (2027-01-02)

Only existing docs are the source; nothing was measured or run for this addendum. New source keys:
**[verify]** docs/tailvision-imx8mn-latency/imx8mn-verify.md (BOARD, tailvision-imx8mn, build = main `242aaa46751e` with
shot-progress2 and mem-fix; session A 2026-12-31 over ssh/curl, session B 2027-01-01 over MCP only) and **[tv01L]**
docs/tailvision-imx8mn-latency/tv01-large-region.md (BOARD, tailvision-01, the old binary without mem-fix, 2026-12-31 run A;
run B read-only). [hmem] and [hist] stay HOST; the ARITH lines stay ARITH.

### A1. Replaces or confirms (section 3 and section 7)

| Earlier statement | Board result | Status | Source |
|---|---|---|---|
| Section 3 ARITH: need + margin = 55.25 MiB, idle `MemAvailable` ~50 MB on imx8mn, so the guard "should" refuse the large region there. | MemAvailable before the call 51268 / 51112 / 50460 kB; the large region was refused 3 of 3 (session A) and 4 of 4 (session B, error text says about 56 MiB needed, 45 MiB available). | **Confirmed on tailvision-imx8mn** (refusal path only). | [verify] "Large region", session A and B tables |
| Section 1 item 3: the client gets an answer instead of a dead process. | Reply 4.9, 5.1, 5.4 s, `isError: true` text; session B replies within 8.7 s (upper bound, includes the agent's own turn time). No `oom-kill` line in dmesg after any call (session A); VmHWM 15892 kB after the large calls. The process did not restart (pid 2158 all session). | **Confirmed on tailvision-imx8mn.** | [verify] session A table, session B table |
| Section 3: "whether the guard fires on a unit, what the client sees and how long it takes is for imx8mn-verify". | Guard fires; client sees the text "region [330, 260, 1410, 1250] on the 2304x1296 frame needs about 56 MiB more for detection but only 45 MiB of memory are available; use a region of at most 960 px on its long side, or pass manual_corners"; ~5 s. | **Answered** (guard text matches the code summary in section 3). | [verify] session B error text |
| Section 3 ARITH: guard refuses ~8.5-10.6 MiB peak (HOST estimate, [hmem] section 5). | VmHWM after the refused large calls 15892 kB (15.5 MiB), after a no-region call 17152 kB (16.75 MiB). This is the process high-water mark over the session, not the refusal alone. | **Replaced by a board number** as an upper bound; the 8.5-10.6 MiB estimate is not checked. | [verify] session A tables |
| Section 2a / 1 item 4: the ~124 s cut of [check] was not reproduced; the client could wait on a closed connection. | With the fix the first progress came at 0.3, 2.1, 0.6 s and the reply before 6 s; nothing waited ~124 s. Heartbeats: `working 0 s` at once, then about every 5 s. | **Replaces** the open question for the fixed build: the client now has progress and an answer. | [verify] session A |
| Section 2a: no region was sent to tailvision-01. | One large call was sent: reply after 6.94 s, HTTP 200, 28 bytes, empty (no result, no error). Kernel OOM kill of `tailvision` pid 500, anon-rss 40056 kB, total-vm 69852 kB; supervisor started pid 498. MemAvailable before the call 40940 kB. | **Replaces** "not sent"; the old binary dies on this unit as on imx8mn. | [tv01L] "The one large call" |
| Section 3 ARITH: MemAvailable 47600 kB on tailvision-01 is below the 55.25 MiB need, so the guard should refuse there. | MemAvailable 48032 kB (first reading) and 40940 kB (before the call). Both are below 55.25 MiB, but the binary there has no guard, so the guard was not run on tailvision-01. | **Prediction stays a prediction on tailvision-01**; the OOM kill is consistent with it. | [tv01L] memory state |
| Section 4: "No OOM line is in [tv01]'s dmesg ... it never saw a region." | The ring held an earlier OOM kill of pid 1142 (anon-rss 46744 kB, about 100 min before run A) that the note's author did not cause; cause unconfirmed (another caller polls about every 11 min). | **Replaces** "no OOM line" for tailvision-01. | [tv01L] "Other findings" |
| Section 3 / 4: the host 55.79 MiB "agrees" with the board ~55 MB. | Another board point: on tailvision-01 the kill came at anon-rss 40056 kB, not 55 MB, because less memory was free; the kill size depends on what is free, not on the need alone. | **Adds** to the "agrees but is not the same number" caveat. | [tv01L]; [obs] for the 55 MB |
| Not stated before: smaller region on tailvision-01. | 640x480 `[330,260,970,740]`: reply after 9.90 s, JSON-RPC error -32603 "no screen found in the region...", no kill; VmHWM 4828 -> 26300 kB (about 26 MB), MemAvailable 41364 -> 38648 kB. | New BOARD number; no earlier prediction. It is the only memory point for a small box on tailvision-01. | [tv01L] "Comparison" |

Comparison timings of [verify] for the fixed build on tailvision-imx8mn, small region `[600,500,900,800]`: 6.1 s and 7.9 s
reply, image (session A); no region 10.6 s, image. They are from short sessions on a link whose speed varies; [verify] itself
does not attribute them to the build.

### A2. What did not run on a board

* **The success path of the large region on tailvision-imx8mn.** MemAvailable was 45-51 MiB in both sessions, below the ~56 MiB
  needed, so only the refusal ran. No board has completed a `[330,260,1410,1250]` call, with or without a `detect_in` change
  ([verify] "Caveat"). Open question 1 of section 7 is therefore unchanged: it is still a HOST prediction (13-16 MiB, [hmem]).
* **`REGION_DETECT_MARGIN` (8 MiB) and the guard threshold** were never exercised at the edge on a board ([verify] caveat).
  Whether `MemAvailable` overstates headroom on a unit ([obs]) is untested for the guard.
* **The guard on tailvision-01.** That unit runs the old binary, which has neither mem-fix nor shot-progress2
  ([tv01L] "Binary"). No guard reply, no heartbeat was seen there, and a second large call was not made because it would
  kill the live service ([tv01L] "What did not run").
* **ssh-side measurements in session B of [verify]:** no dmesg, VmHWM or pid check, no hash, and no progress times (the
  forwarded MCP tool shows no progress notifications). Session B timings are upper bounds.
* **No board ran anything from #472's files** (`src/screen*`): no detection change, no detect time per region size on a unit,
  no clean non-overlaid frame. Open questions 3-7 of section 7 are unchanged by these results.
* The ~124 s transport cut of [check] was not seen again on any board; with the old binary on imx8mn the symptom was an OOM
  kill at about 8 s ([obs]), and on tailvision-01 at 6.9 s ([tv01L]). Whether the same OOM produced the 124 s waits of
  [check] remains a hypothesis.

### A3. Split of the new numbers

| Number | Where | Source |
|---|---|---|
| Guard refusal 3/3 and 4/4, 4.9-5.4 s, first progress 0.3-2.1 s, VmHWM 15892 kB, no oom line | BOARD tailvision-imx8mn | [verify] |
| Empty reply 6.94 s, OOM kill anon-rss 40056 kB, MemAvailable 40940 kB, 640x480 peak ~26 MB | BOARD tailvision-01 | [tv01L] |
| 55.79 MiB peak, 13-16 MiB estimate after a `detect_in` change, 8.5-10.6 MiB refusal-peak estimate | HOST | [hmem] (unchanged) |
| need + margin = 55.25 MiB | ARITH | section 3 (unchanged) |
