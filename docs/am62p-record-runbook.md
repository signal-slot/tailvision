# Runbook: record the AM62P flicker through tailvision-01

For the agent that runs the check (item verify-01 or a rerun). It has the exact
commands, how to read the reply, and a template for the tailvision-01 AM62P
section of `docs/recording-check.md`. Values that no one has measured yet are
marked **TBD**; fill them in from the run, never from this file.

The question: tailvision-01 (LicheeRV Nano, IMX708 Wide, 2304x1296 frame)
watches the AM62P board's LCD running a Slint demo. The screen flickers about
every 2 s. When does it flicker, how long does one flicker last (in frames and
ms), which part of the screen is affected, and what does it look like?

Everything below was written against the code in `src/record/`, `src/main.rs`
(tool and routes), `src/glitch.rs`, `src/glitch_period.rs`,
`src/event_area.rs`, `src/scene_motion.rs`, `src/occlusion.rs`,
`docs/recording-design.md` and `docs/glitch-tuning.md`. Section 5 says which
parts of the reply may not exist yet on the build you install.

## 1. Rules

1. **Only observe the AM62P.** Never touch, flash, reset, power-cycle or log in
   to it, and do not press its buttons or touch screen. The camera is the only
   instrument.
2. **Do not move the camera** (or the AM62P, the desk or the lights, if you can
   avoid it). The region below is in pixels of the camera frame; it is only valid
   for the framing that was checked. If the framing changed, see step 3.1: say so
   and stop. Do not "fix" it by moving anything.
3. Do not run `calibrate_camera` on this framing. In the last check it measured
   a lens value from a wrong "screen" and stored `lens_lambda` in
   `/var/lib/tailvision/config.json`. If a tool changed that file, undo it and say
   so in the report.
4. Keep the backups when installing: `/usr/bin/tailvision.orig` and
   `/usr/bin/cvi-still.orig`. `deploy/install-lichee.sh` does that (it never
   overwrites an existing `.orig` unless you pass `--refresh-orig`; do not pass
   it). Check both exist after the install (step 2.4). `--restore` puts them back.
5. Recordings go to the default `--record-dir`
   (`/var/lib/tailvision/recordings`, SD card). Never write to `/tmp`,
   `/var/tmp` or `/run` on the unit (RAM). The unit keeps only the last 5
   recordings (`record::KEEP`), so **download the MP4 and `report.json` of every
   recording you want to quote straight after the call.**
6. The camera has one user at a time. While `record` runs, stills and the other
   camera tools wait or are refused. Run recordings one after another.
7. Report only what you saw. If the AM62P was not in view, was not lit, or did
   not flicker, say that as the verdict (the previous run did: "not observed,
   screen not in view"); do not fill the template with other data.

## 2. Build and install

On the task machine (cross build; riscv64 musl, linker `rust-lld`, set in
`.cargo/config.toml`):

```sh
rustup target add riscv64gc-unknown-linux-musl
cargo build --release --target riscv64gc-unknown-linux-musl   # about 5 min; jobs = 2 on purpose
lichee/fetch-sdk.sh        # compiler, SDK headers, board libs into ~/.cache/tailvision-lichee
make -C lichee/cvi-still   # builds lichee/cvi-still/cvi-still (video mode: VENC H.264 + TVR1)
```

`fetch-sdk.sh` needs git, curl, xz and debugfs (e2fsprogs) and is safe to rerun.
Use the commit of the integration branch that has the record tool, and write
that commit id in the report. Both binaries must be rebuilt together: the
`record` tool needs the video mode of `cvi-still` from the same commit.

Install (copies `tailvision`, `cvi-still`, `imx708.regs`, init scripts; keeps
`*.orig`; restarts `/etc/init.d/S96tailvision`):

```sh
deploy/install-lichee.sh root@tailvision-01
```

If the board still has Sipeed's default password:
`SSH="sshpass -p root ssh" SCP="sshpass -p root scp" deploy/install-lichee.sh root@tailvision-01`.

2.4 Check on the unit (before and after, md5 and size go into the report):

```sh
ssh root@tailvision-01 'md5sum /usr/bin/tailvision /usr/bin/cvi-still /usr/bin/tailvision.orig /usr/bin/cvi-still.orig; ls -l /usr/bin/*.orig; ps | grep -E "tailvision|cvi"; df -h /var/lib/tailvision; grep MemAvailable /proc/meminfo'
```

Both `.orig` files must still be there and unchanged. If the restart left no
`tailvision` process, look at `logread | grep tailvision` and report; do not
reboot the unit.

Access: from the task machine use the unit's tailnet address (the name may not
resolve for HTTP). On the tailnet no key is needed; from the unit itself
(`127.0.0.1`) and off the tailnet send `Authorization: Bearer <mcp_key>`. The
key is in `/var/lib/tailvision/config.json` on the unit. Read it on the unit,
do not copy it into the report. Below, `H` is the base URL, for example
`H=http://100.64.0.1` (tailvision-01 on the tailnet at the last check; look
it up again).

## 3. Before recording: is the AM62P in view?

3.1 Take one still without changing anything, and look at it:

```sh
curl -s -m60 -o framing.jpg "$H/shot.jpg"
```

(or the MCP `capture_debug` tool with `{"quality":50}`). The Slint demo must be
lit and inside x 1080..1600, y 280..790 of the 2304x1296 frame (the
`capture_debug` frame; `/shot.jpg` is the same size, scale it back if the viewer
shrinks it). The region is [1080,280,1600,790], 520x510 px. Keep `framing.jpg`
(scaled to 768x432) for the report. If the screen is not there, stop and write the
"not observed" verdict.

3.2 Optionally confirm detection inside the region (this is the same selection
`record` uses):

```json
{"name":"take_screenshot","arguments":{"region":[1080,280,1600,790]}}
```

The reply's `corners` and size should be a box of roughly the screen's size
(about 470x410 px in earlier checks). A thin strip, a quad outside the box, or
"the screen is small in the frame" means detection is off; use `manual_corners`
(four `[x,y]` points on the glass) in both the still and the recording.

### Why the region, not whole-frame detection

A recording without `region` runs detection on the whole frame. On this scene
that picks a huge quad over the desk and cables (26 % of the frame in one run,
a 9 % quad over the desk in another), not the LCD. The AM62P's screen is a
fraction of the frame, so the finder would then average the flicker away or
analyse the wrong thing. `region` means the same as in `take_screenshot`: a
rough box a little larger than the screen in `capture_debug` pixels, inside
which the screen is detected. `reuse_detection` is not needed (the camera does
not move, and `record` detects once per recording anyway).

## 4. The recording calls

### Mode and fps: what to use and why

The sensor modes on the LicheeRV (`src/sensor_modes.rs`, `mode` argument):

| mode | frame | fps | field of view |
|---|---|---|---|
| `full` | 2304x1296 binned | up to 56 (a recording with no `fps` gave 30 in the last run: always pass `fps`) | the whole sensor |
| `fast` | 1536x864 crop of the centre, binned, same pixel scale as full | up to 120 (**TBD**: nominal; the table marks it not measured on a board until this run does) | x 384..1920, y 216..1080 of the full frame |

The AM62P region [1080,280,1600,790] lies inside the fast view, at the same
pixel scale as the full mode, so it is resolved just as well. A higher frame
rate means a shorter gap between frames and a 16.7 ms refresh is seen in two
frames instead of one at 56 fps. So: **ask for `fps=120, mode=fast` first.**
The camera exposes for the whole frame interval (`full_exposure`, default
true), so no 16 ms event falls between two exposures; at 120 fps that is about
8 ms of exposure and the picture is darker and noisier than at 56 fps, so check the
baseline.

Fall back, in this order, if the reply says so or shows trouble:

1. `mode=fast` is not used if the detected screen reaches outside the fast view.
   The reply says "mode fast ... is not used: the screen ... reaches outside the
   fast mode's field of view ...; the full mode was used, fps is limited to
   56.02". Then the recording is already a valid 56 fps one; keep it, and say so.
2. Many dropped frames or encoder errors at 120 fps ("N dropped by the camera",
   `dropped` above a few percent of frames): record again with
   `fps=56, mode=full` (measured: 56.0 fps, 0 or 1 dropped in 20 s).
3. A baseline p95 near 8 at 120 fps (too dark and noisy for one-frame
   detection; see `docs/glitch-tuning.md`, "Noisy camera"): use `mode=full`,
   `fps=56`.

Trade-off to quote in the report: full = 2304x1296 field of view, up to 56 fps
(17.9 ms per frame, a 16.7 ms flicker covers one or two frames); fast =
1536x864, up to 120 fps (8.3 ms per frame, the same flicker covers about two).
Do not use `crop=true`; it only changes what the MP4 shows and the finder does
not need it (the design note: cropping the video is not decided).

### MCP call (preferred: the reply has the stills)

Use 20 s: about 10 flickers at one per 2 s.

```json
{"name":"record","arguments":{"seconds":20,"fps":120,"mode":"fast","region":[1080,280,1600,790]}}
```

Fallback:

```json
{"name":"record","arguments":{"seconds":20,"fps":56,"mode":"full","region":[1080,280,1600,790]}}
```

Parameters that exist today (`src/main.rs`, `RecordParams`): `seconds` 1..60,
`fps` (0..240, clamped to the mode's maximum), `mode` (`auto`, `full`, `fast`),
`crop`, `full_exposure` (default true; leave it), `analyse` (default true),
`region`, `screen`, `manual_corners`, `reuse_detection`, `min_area_ratio`.
There is no `stills` parameter: the reply carries up to 3 event stills. `region`
and `screen` conflict; give only one.

If your client times out before the recording ends, the call takes about
`seconds` plus 5 to 15 s (detection, finishing the MP4 and analysis). Use a
client timeout of at least 120 s.

### HTTP call (when you want the MP4 itself)

```sh
curl -s -m180 -D rec.headers -o rec.mp4 \
  "$H/record.mp4?seconds=20&fps=120&mode=fast&region=1080,280,1600,790"
```

(`region=x0,y0,x1,y1` with commas; other keys: `crop`, `full_exposure`,
`analyse`, `screen`, `reuse` / `reuse_detection`, `min_area_ratio`; booleans are
`1`/`0`.) Add `-H "Authorization: Bearer $KEY"` when off the tailnet. `rec.headers`
has `x-tailvision-recording` (the id), `x-tailvision-fps`, `-frames`, `-dropped`,
`-duration`, `-resolution`, `-glitch-events` and `x-tailvision-glitches`
("N events, worst score S"). A `HEAD` does not start a recording. Only GET works.

The HTTP call returns the MP4 but not the glitch text or stills; get those from
the recording's files (the id is in `x-tailvision-recording`):

```sh
curl -s "$H/recordings/<id>/report.json" -o report.json
curl -s "$H/recordings/<id>/video.mp4"  -o video.mp4      # the same file, later
curl -s "$H/recordings/<id>/glitch-1.jpg" -o glitch-1.jpg # when the MCP reply listed it
```

Take the MCP reply as the main record, since its text and stills are what the
owner reads; use HTTP to fetch files and to cross-check
(`x-tailvision-frames` equals the MP4's frame count).

Do both with the same arguments at least once, and do **not** call `record` while
another recording runs.

### How many recordings

Record at least 3 times, 20 s each (about 30 events in total). Record the first
one at 120 fps; if the reply is clean, repeat 2 times, and add one 56 fps full
one as the cross-check (the flicker must show at both rates; the duration in
frames scales with fps, the duration in ms must agree). Write the wall-clock
(UTC) start of each. If `deploy/record-until-event.sh` helps on a quiet unit,
it repeats recordings until the finder reports events; it is not required.

### ffprobe / ffmpeg on every MP4 you quote

The task machine may have no ffprobe or ffmpeg; the unit has ffprobe and ffmpeg
4.4.4 (run them there, on the stored file under
`/var/lib/tailvision/recordings/<id>/video.mp4`).

```sh
ffprobe -v error -show_entries stream=codec_name,profile,level,pix_fmt,width,height,avg_frame_rate,r_frame_rate,nb_frames:format=duration,size -of default=nw=1 video.mp4
ffmpeg -v error -i video.mp4 -f null - ; echo "decode exit $?"
```

Expect `codec_name=h264`, `duration` about the seconds asked (within about 0.1
s), `nb_frames` equal to the frame count in the reply, `avg_frame_rate` equal
to the fps in the reply, empty decode output, exit 0. A software decode of a
20 s 1536x864 or 1920x1072 file on the unit's C906 takes minutes; run it in
the background, or decode on the task machine after the download. A frame at
a time for the look at an event (n = frame number from the report, at `fps`):

```sh
ffmpeg -v error -i video.mp4 -vf "select=between(n\,N-1\,N+1)" -vsync 0 -q:v 3 ev-%d.jpg
```

(Frame numbers: the report's `frame N` is the recorder's frame sequence number;
the MP4 frame index is `N - first frame`. If the two differ by a constant, say so;
check against the still, which is the truth.) On a host that has the tool
built, `cargo run --release --bin glitch_scan -- video.mp4 --region x0,y0,x1,y1`
runs the same finder on the file (region in the MP4's pixels, not the camera
frame's), a good cross-check when the MP4 is cropped by the mode.

`deploy/fetch-recording.sh --url "$H/recordings/<id>/video.mp4" [--key KEY] -o video.mp4`
downloads and runs ffprobe plus a full decode in one go, where curl, ffprobe
and ffmpeg exist.

## 5. Reading the reply

The reply is text (about 1.5-3 KB) plus a link to the MP4 and up to 3 stills.
Lines, top to bottom (examples are from the previous tailvision-01 run, a
different scene):

```
recorded 20.0 s: 1920x1072 H.264, 1120 frames, 56.0 fps average, 29.2 MB
camera: mode 2304x1296, 56.02 fps (frame period 17.9 ms); exposure 17.2 ms = 96% of the frame period: no gap between exposures that a one-frame event could fall into
recorder: 1120 frames, 0 dropped by the camera, 0 encoder errors
glitch analysis of the box 1268,984 460x312 (Manual screen corners):
frames 1120 (dropped 0), 56.0 fps measured
baseline frame-to-frame difference (% of screen contrast): median 26.1, p95 26.4, max 26.9
events (score >= 8 = glitch; below = weak, likely animation or noise):
1. frame 343 t=5.571s transient score 9.8 d_prev 29.5 d_next 17.8 d_skip 17.7 brightness -12.8 rows 34%
   looks like: other: change over 51% of the screen (...) lasting 1 frame [area 51% bbox 0,0 320x218; scores brightness ... ]
```

What each part is for the AM62P question:

| Question | Where | Notes |
|---|---|---|
| Did it record what I asked? | line 1-3 | mode, fps, exposure % of the frame period (about 96 % with `full_exposure`: no gap), `dropped by the camera` (each dropped frame is a hole in the search; the report says `frames N (dropped D)`). `fps_clamped`: "the requested 120 fps clamped to the mode's maximum" means the mode could not do it. |
| Which pixels were analysed? | `glitch analysis of the box x,y WxH` and `(Auto / Manual / Cached screen corners)` | The box is in full-frame pixels. It must sit on the AM62P LCD. If it is the whole frame or a thin strip, the detection failed: say so, rerun with `manual_corners`. |
| Event time and frame | `frame N t=S.SSSs` | `t` is seconds from the first frame (monotonic camera timestamps, so dropped frames do not distort it). |
| Score against the baseline | `score S` and `baseline ... p95 P` | Glitch if `score >= 8` and far above `P` (the AM62P sim gave baseline p95 0.5 and score 40: 75x). Weak events (marked `(weak)`) below 8 are listed but are not claims. Compare each score with p95, quote both. |
| What kind | `transient` (1-2 frames differ from both neighbours), `flicker` (brightness step up and back, 1-3 frames; its scores are in % of **mean brightness**, not contrast), `tear`, `jump` (a lasting change: screen switch, light on/off) | A flicker of the AM62P is expected as `flicker` with class `dip`. |
| Duration in frames | `looks like: ... lasting N frame(s)`; `frames` in report.json event; with a `period` line the range "each 2-3 frames (36-54 ms)" | Quote frames **and** ms (`frames x frame period`): 1-2 frames at 30 fps, 2-3 at 56 fps for the same event. A flicker whose length in ms differs between the 120 and 56 fps recordings is not one thing; say so. |
| Affected area | `area N% bbox x,y WxH` (in analysis pixels, at most 320x240 of the region) and `rows N%` | `area` near 100 % and `rows` 100 %: the whole screen dips (backlight or whole-panel). A band: rows share small and a bbox that spans the width. A small bbox: a local corruption. `bbox` is in the analysed picture, not camera pixels: scale by region size / analysis size. |
| Looks like | `class` (`dip`, `rise`, `black`, `blank`, `band`, `tear`, `shift`, `local`, `animation`, `banding`, `other`) and the shape scores | Only the first shape reaching 0.5 is the class; below that it is `other`. Keep the scores in the report. |
| Banding | line `banding: period P rows, drift D rows/frame, strength S%` | Present only if a steady drifting pattern was found in at least half of the frame pairs. It is excluded from the scores. |
| Period and misses | a `period` line, if present: "N occurrences every T s (+-J s), each ... frames (... ms)", "N expected occurrence(s) missing" | Not in the reply of every build (below). `missing` counts expected slots without an event not explained by dropped frames; a nonzero count means the finder or the recording missed some, or the flicker is not strictly periodic. |
| Camera moved / object in front | `scene` and `occlusion` lines, if present | Not in the reply of every build (below). |
| Files | `files:` and the download lines | `video.mp4`, `report.json`, `glitch-N.jpg` (N = the number in the event list). |

Stills: each `glitch-N.jpg` is `before | glitch | after | difference` of the
cropped region (build with the sheet items: a contact sheet of the frames around
the event). The reply carries up to 3 of them, worst first. The worst events
are not always the periodic ones: the first lines of a list can be the start
dip (below); check the still before you call an event the flicker.

### Parts of the reply that may be missing

The record reply in this tree prints the baseline, banding, events (kind,
class, area, bbox, brightness, rows, scores) and files. These are separate
modules that are on the integration branch but not (or not fully) in the reply
text yet: the `period` / `missing` line (`src/glitch_period.rs`), per-event
area detail (`src/event_area.rs`), `occlusion` (`src/occlusion.rs`), `scene`
movement (`src/scene_motion.rs`), events sorted by score with before/glitch/after
stills per event (items record-wire and report-wire). **Write which of them your
build printed.** Where a line is absent, do not invent it; compute it:

```sh
# event times from report.json (events with a glitch class), period and spread:
python3 -I - <<'EOF'
import json, statistics as st
r = json.load(open("report.json"))["glitch"]
ev = [e for e in r["events"] if e["glitch"]]
t = sorted(e["t_s"] for e in ev)
print("events:", [(e["seq"], round(e["t_s"], 3), e["kind"], e["class"], round(e["score"], 1), e.get("frames")) for e in ev])
iv = [b - a for a, b in zip(t, t[1:])]
print("intervals:", [round(x, 3) for x in iv])
if iv:
    p = st.median(iv)
    print("period median %.3f s, min %.3f, max %.3f" % (p, min(iv), max(iv)))
    # expected slots without an event: interval close to 2x or 3x the period
    print("long gaps (>1.5 period):", [round(x, 3) for x in iv if x > 1.5 * p])
print("baseline", r["baseline"], "dropped", r["dropped"], "frames", r["frames"])
EOF
```

Events less than 2 frames apart are one incident (`NEAR`); count them once, and
for a 2-3 frame flicker take the duration from `frames`/`looks like ... lasting`.
If the finder reports one flicker as two nearby events, say so. The finder
already merges events closer than 2 frames.

### Start of every recording

Every recording in the previous run had one event at frame about 37
(t ~ 0.07 s): a lasting brightness dip while the camera's auto exposure settles.
It was `weak` (6.4 to 8.1; once just over 8). It is not the screen. If it shows
up, name it in the event list as "start-up exposure, ignored" and do not count it
in the period. Real flicker events come back every ~2 s; this one never does.

## 6. Flicker, banding or a hand?

| Looks like | Real flicker (screen) | Banding (rolling shutter / refresh beat) | A hand or object in front |
|---|---|---|---|
| In how many frames | 1-3 (2-3 at 56 fps), then back to normal | in **every** frame, steady | for as many frames as it is there, usually 10+ |
| Repeats | about every 2 s (period, small jitter, 15 % of the period at most for the finder to call it periodic) | the whole recording, at one fixed spacing | not periodic |
| Shape | whole screen dips (area, rows ~ 100 %) or a defined part | horizontal bands drifting by a fixed number of rows each frame (`banding:` line: period in rows, drift rows/frame) | an edge or shape moving across, the area is **not** limited to the screen |
| Scores | `score` 8 or more (the AM62P sim: ~40), `d_prev` and `d_next` both high, `d_skip` low | below 8, class `banding`; factored out of the other scores | `occlusion` verdict if the reply has it; screen and the ring around it change alike; `d_skip` not low |
| In the MP4 | the screen goes dark / changes for a frame or two and comes back | a bar crossing the picture over several frames | something moves over the screen |

Banding comes from the rolling shutter reading the picture top to bottom over
about 9 ms (full mode) while the LCD refreshes or its backlight pulses at a
frequency that beats against the frame rate. It does not stop at a frame
boundary; a real flicker begins and ends within one or two frames. Tests that
settle it: (a) look at the `banding:` line: a steady period and drift, present
in half of the frame pairs or more, is banding; (b) record at 56 fps and at 120
fps: a real flicker keeps its time and period in ms, banding changes its
spacing and drift with the frame rate; (c) the still: banding is horizontal
dark bands over the whole screen in every frame; a flicker is a frame that
differs from its neighbours which are alike.

A hand, or a person's shadow, changes the surroundings of the screen as well as
the screen. If the reply has an `occlusion` line use it; if not, open the
still: the area outside the screen changes too, or the shape is not the
screen's. A camera that moved shows as the whole picture shifted (the `scene`
line, or a persistent `jump`, class `shift` or `tear` over the whole region).
Do not move anything during the recording and say if someone walked in front.

Do not turn a weak event or an `animation` into a flicker. Slint demo content
that animates shows as many weak events near the baseline; if the demo is busy,
the baseline p95 is higher and the `1.5 x p95 + 1` rule hides the steady
motion. Report the baseline anyway.

## 7. Template: tailvision-01 AM62P section for `docs/recording-check.md`

Copy it, fill every `TBD`. Do not touch `docs/recording-check.md` outside this
section. Text in `<...>` is an instruction.

````markdown
# Recording check — tailvision-01 AM62P (rerun <date UTC>)

**Verdict:** <one of: the AM62P flicker was seen N times in T s, every P s (+-J), each F frames (D ms), over <area>, looking like <dip/...>  |  the AM62P flicker was NOT observed because <screen not in view / not lit / not flickering / ...>>

## Setup
- Commit built: TBD. Built with `cargo build --release --target riscv64gc-unknown-linux-musl` and `make -C lichee/cvi-still`; installed with `deploy/install-lichee.sh root@tailvision-01`.
- md5 / size before -> after: tailvision TBD -> TBD, cvi-still TBD -> TBD. `/usr/bin/tailvision.orig` TBD B and `/usr/bin/cvi-still.orig` TBD B present and unchanged: TBD.
- Camera not moved; AM62P not touched. Framing still: `recording-check/tv01-am62p-framing-<time>.jpg` (the AM62P screen is at about x TBD..TBD, y TBD..TBD of the 2304x1296 frame; region used `[1080,280,1600,790]`; box analysed `x,y WxH`, corners source Auto/Manual/Cached: TBD).
- Scene: lights TBD, AM62P screen lit TBD, demo TBD.

## Recordings
| try | start (UTC) | args | mode / fps / frame period | frames / dropped | baseline median / p95 / max | events | id |
|---|---|---|---|---|---|---|---|
| 1 | TBD | `seconds=20 fps=120 mode=fast region=[1080,280,1600,790]` | TBD | TBD | TBD | TBD | TBD |
| 2 | TBD | same | TBD | TBD | TBD | TBD | TBD |
| 3 | TBD | `fps=56 mode=full` | TBD | TBD | TBD | TBD | TBD |

Mode used and why: TBD (fast if the reply says fast; the full-mode fallback and its reason otherwise). Exposure line from the reply: TBD (% of the frame period, "no gap" or a gap in ms).

## MCP reply (try 1, full text, stills omitted)
```
TBD
```
Lines the build did not print (period / missing / occlusion / scene / sorted events): TBD.

## Events (try 1; flicker events only, start-up exposure event listed apart)
| # | frame | t (s) | kind / class | score | p95 | d_prev / d_next / d_skip | frames (ms) | area / rows | note |
|---|---|---|---|---|---|---|---|---|---|
| 1 | TBD | TBD | TBD | TBD | TBD | TBD | TBD | TBD | TBD |

## Period
- Event times (s): TBD. Intervals (s): TBD.
- Period TBD s (median), jitter TBD, min/max TBD. `periodic`: TBD. Missing count TBD (explained by dropped frames: TBD).
- Cross-check, try 2 and 3: period TBD s and TBD s (should agree).

## Duration
TBD frames at TBD fps = TBD ms (range TBD-TBD ms over all events); at the other frame rate TBD frames = TBD ms.

## Affected area
TBD (whole screen / band rows TBD-TBD % / local bbox, in analysis pixels and in camera pixels), `area` TBD %, `rows` TBD %.

## Appearance
TBD in words from the stills: what the screen does (goes dark by TBD %, flashes, tears, shifts), how it comes back, and the shape scores (brightness TBD, blank TBD, band TBD, tear TBD, shift TBD, local TBD).

## Banding / hand / camera check
- `banding:` line: TBD (present? period, drift, strength). Why the events are not it: TBD.
- Occlusion / scene movement: TBD (the reply's lines, or "not printed; checked on the stills: TBD").

## Stills
![before | glitch | after | difference](recording-check/tv01-am62p-<id>-ev1.jpg)
*Event 1, frame TBD, t TBD s.* (up to 3, worst first; plus one of the start-up exposure event for contrast)

## ffprobe / ffmpeg
```
$ ffprobe -v error -show_entries stream=codec_name,profile,level,pix_fmt,width,height,avg_frame_rate,r_frame_rate,nb_frames:format=duration,size -of default=nw=1 video.mp4
TBD
$ ffmpeg -v error -i video.mp4 -f null - ; echo "decode exit $?"
TBD
```
MP4 downloaded over HTTP: bytes TBD, same as on the unit TBD. HTTP call `GET /record.mp4?...` headers: TBD (`x-tailvision-fps`, `-frames`, `-dropped`, `-glitch-events`).

## Cost
MemAvailable before / during / after: TBD. Still time after the recordings (`/shot.jpg` x3): TBD s (earlier: about 2.5 s bright, 5-6.6 s dark).

## Not done / open
TBD
````

Image files for the stills go to `docs/recording-check/` with the names the
template uses, one file per still (the reply's stills are JPEGs; save them
from the MCP reply or download `glitch-N.jpg` from `/recordings/<id>/`).

## 8. Finish

- Leave the new binaries installed (the `.orig` files are the way back:
  `deploy/install-lichee.sh --restore root@tailvision-01`).
- Do not reboot the unit and leave `calibrate_camera` on automatic.
- Report: what you ran, the verdict, the numbers of the template, every
  deviation from this runbook (the mode fallback, a missing reply line, a
  framing change) and what is still TBD.
