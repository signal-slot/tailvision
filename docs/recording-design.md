# Recording pipeline: how the pieces fit together

Developer note for the recording feature (MCP tool `record`, `GET /record.mp4`,
glitch finder). It describes the design and the code as it is on this branch.
Status words: **wired** = the file exists and `src/main.rs` declares the
module; **file only** = the file exists but `main.rs` has no `mod` line for
it; **planned (record-core / record-tool)** = no code yet, or not called yet
by the recording engine or the tool. Nothing here reports a result measured
on a board.

## Goal

Catch screen corruption that lasts one display frame (~16 ms at 60 Hz) without
an agent watching video. A recording therefore produces two things from one
camera run: an H.264 MP4 for a human, and a small glitch report (timestamps,
scores, a few cropped stills) for the agent.

## Data flow

```
 sensor (IMX708)
    |  MIPI/CSI
    v
 ISP  ---------------------------------------------- one camera owner ----
    |                                                 (recorder process)
    +--> LicheeRV: cvi-still video mode (VI/VPSS)
    |       |-- VENC hardware H.264 ----> Annex-B access units
    |       '-- luma analysis stream ----> small Y planes
    |         both interleaved on stdout in the TVR1 container
    |
    '--> Pi Zero: rpicam-vid (H.264 from the Pi's hardware encoder;
            V4L2 M2M encoder is the other route) + analysis luma
    |
    v   pipe (stdout of the recorder child)
 tailvision (src/record/: mod.rs, cvi.rs)
    |
    |  tvr1 parser (streaming, bounded buffers)
    |     |                                   |
    |     | H.264 samples                     | luma frames
    |     v                                   v
    |  mp4 writer  --> file on disk     luma_region (crop to screen)
    |  (streams, no whole video in RAM)       |
    |                                  record_queue (bounded; drops, counts)
    |                                         v
    |                                  glitch finder --> events
    |                                     |        '--> period / stills
    v                                     v
 record_report: compact text  <----  frame_timing, banding notes
 + stills (JPEG) + link to the MP4
    |
    v
 MCP reply  /  HTTP: file_serve streams the MP4 (Range/HEAD)
```

The camera is read once. The MP4 and the analysis come from the same run, so a
timestamp in the report is a frame in the file.

## Who owns the camera

Exactly one process touches the sensor at a time:

* LicheeRV Nano: `cvi-still` (`lichee/cvi-still/`). A still still restarts the
  pipeline each time. Its **video mode** (VENC H.264 plus the TVR1 luma
  stream) is in `cvi-still.c`; `src/record/cvi.rs` starts it and reads TVR1.
  It must be stopped cleanly: killed while streaming it can leave the SG2002
  VI driver stuck until reboot (see the comment in `src/libcamera.rs`). So
  `stop_child` sends SIGTERM first and SIGKILL only after `TERM_GRACE` (3 s,
  `libcamera::term_grace()`); `record` uses the same grace. A recording
  stopped by SIGTERM still ends with its TVR1 end record.
* Pi Zero W / Zero 2 W: `rpicam-vid`. The launcher `src/rpicam_vid.rs` is
  wired, but `src/record/` has no Pi backend yet (its doc says so): planned
  (record-core / record-tool, item pi-record). `src/v4l2.rs` has the M2M
  encoder ioctls as the other route. `rpicam-still` and `rpicam-vid` cannot
  share the pipeline handler.

tailvision itself never opens the sensor. The still path keeps a
process-wide mutex (`CAMERA`) in `src/libcamera.rs`, and `record` holds that
same lock for its whole run, so stills wait for it. `camera_lock` (wired, not
called by `record` or the tool yet: planned (record-core / record-tool)) is the
async replacement. Its rules: a recording reserves the camera at once, so new
stills are refused from then on; it then waits for stills already running. A
still may wait a little for another still, but fails fast with a plain
"camera busy" message while a recording runs. A second recording is refused.
A still taken while recording is refused, not queued.

## Memory bounds

The boards have little RAM; the rules are:

* Encoding is in hardware (VENC / Pi encoder). tailvision never encodes video.
* The TVR1 parser hands out one record at a time; it does not collect the
  stream.
* The MP4 writer appends samples to the file as they arrive. Its heap grows
  only with the sample tables (a few bytes per frame; at 60 fps, 60 s is 3600
  entries) that must be written at the end, never with the video bytes.
* Analysis frames go through `record_queue` (wired; `record` does not use it yet: planned (record-core)), a fixed-capacity queue
  between the stream reader and the glitch finder. When the analyser is slower
  than the reader, the queue drops frames and counts them; the count goes in
  the report (a dropped analysis frame is a gap in the glitch search, not in
  the MP4). The reader never blocks on analysis, so the pipe is always drained
  and the encoder does not stall.
* Stills are cropped and JPEG-compressed to a small size before they enter the
  reply; the reply carries a link to the MP4, not the bytes.
* The finder keeps a short ring of recent region frames plus per-frame scores,
  not every frame.

## Where files live

* The directory is passed to `record(req, cache, dir)`; the tool picks it
  (planned (record-tool)). Never `/tmp` or `/var/tmp`: on the LicheeRV they are
  RAM, so a recording there eats the memory the pipeline needs.
  `record_preflight` refuses a tmpfs/ramfs directory and names
  `/root/recordings` as an example on the SD card. `recordings::DEFAULT_DIR`
  is `/var/lib/tailvision/recordings` (next to `config.json`).
* Today `record` stores each recording in `<dir>/<id>/` as `video.mp4`,
  `report.json` and `glitch-<n>.jpg`, written as `video.mp4.part` and renamed
  when done, and keeps the newest `KEEP` = 5. It needs `MIN_FREE_BYTES`
  (100 MiB) free. A failed recording removes its directory.
* `recordings` (wired, not called by `record` yet: planned (record-tool)) is the
  planned owner: stems like `rec-<UTC>-<n>`, files `<stem>.mp4`,
  `<stem>.glitch-N.jpg`, a `.part` suffix until `finish`, retention (default
  10 recordings, 200 MiB; refuses to start with under 64 MiB free) and safe
  lookup: only plain file names that exist in the store are served, never a
  joined user path.
* `record_meta` (file only, no `mod` line) writes a sidecar JSON next to each
  MP4; `score_csv` (file only) writes per-frame scores while recording runs.
  Both: planned (record-core / record-tool).
* `file_serve` (wired, not used by a route yet: planned (record-tool)) streams a
  file with Range and HEAD, reading in chunks.
* `record_preflight` (wired, not called by `record` yet) checks free disk, that
  the target is not tmpfs, and free memory before the recorder is started.

## Failure handling

* Recorder exits early, hangs, or the pipe breaks: tailvision stops the child
  (SIGTERM, then SIGKILL after the 3 s grace), finishes nothing half-written, and returns an error
  that says what happened.
* Partial file: an MP4 whose writer did not finish (no moov atom, cancelled
  request, error) is deleted. In `record` the whole recording directory goes
  (`RemoveOnDrop`). Only a completed file is kept. A recorder killed after the
  hang limit sends no end record; the TVR1 reader treats a stream that stops
  between records as a clean end and `record` warns.
* tailvision killed or crashed during a recording: the child gets a
  parent-death signal, SIGTERM (`die_with_parent`, `PR_SET_PDEATHSIG`; SIGTERM
  so cvi-still can stop its pipeline). `record_cleanup` (wired, not called at
  startup yet: planned (record-tool)) kills orphaned recorders
  (`cvi-still` video mode, `rpicam-vid`) and removes leftover `*.part` files.
* Camera busy: reported at once, nothing started.
* Board that cannot record: `record_caps` (wired, not called by the tool yet)
  holds per-board capabilities and the plain "cannot record" messages. It has
  an `Unsupported::NoHwEncoder` case that `route_for` does not return yet.
* A truncated or corrupt TVR1 stream ends the recording with an error; the
  parser must not panic or allocate from an unchecked length field.
  Limits: 8 MiB per H.264/analysis payload, 64 KiB per JSON payload.

## TVR1 framing

Each record has a 24-byte header, little endian: `"TVR1"`, type (1 byte), 3
zero bytes, frame number (u32, the VI frame counter, so a lost frame is a
gap), payload length (u32), time stamp (u64, microseconds, monotonic). Types:
1 = H.264 access unit (Annex B), 2 = analysis frame (u16 width, u16 height,
then luma rows), 3 = info JSON (first, frame 0), 4 = end JSON (last, frame 0).
A type 1 and a type 2 record with the same frame number come from the same
frame. A stream without an end record is incomplete. `src/tvr1.rs` is the
parser; the format is documented in `lichee/cvi-still/cvi-still.c`.

## Module map

Checked against `src/` and `lichee/cvi-still/` on this branch.

| Module | Role | Status |
|---|---|---|
| `lichee/cvi-still` (still and video mode, VENC H.264 + TVR1) | LicheeRV camera program | present |
| `src/record/` (`mod.rs`, `cvi.rs`) | recording engine: recorder, TVR1, MP4, analysis, report | wired; LicheeRV backend only |
| `src/rpicam_vid.rs` | rpicam-vid launcher (Pi recorder) | wired; no Pi backend in `record` yet: planned (pi-record) |
| `src/v4l2.rs` | V4L2 M2M H.264 encoder route (Pi) | wired |
| `src/tvr1.rs` | streaming TVR1 parser | wired, used by `record/cvi.rs` |
| `src/mp4.rs` | streaming H.264 MP4 writer | wired, used by `record` |
| `src/mp4_probe.rs` | minimal MP4 box reader | wired |
| `src/glitch.rs` | finder: frame differences in the screen region | wired, used by `record` |
| `src/glitch_period.rs` | periodic-event analysis | wired |
| `src/glitch_stills.rs` | before/glitch/after cropped stills | wired |
| `src/contact_sheet.rs` | one JPEG strip around an event | wired |
| `src/event_area.rs`, `src/occlusion.rs`, `src/scene_motion.rs` | where an event is; object in front; camera moved | wired |
| `src/luma_region.rs` | screen-region luma extraction | wired |
| `src/record_queue.rs` | bounded frame queue | wired, not used by `record` yet: planned (record-core) |
| `src/record_params.rs` | option parsing shared by MCP and HTTP | file only (no `mod`): planned (record-tool) |
| `src/recordings.rs` | on-disk storage, retention, lookup | wired, not used by `record` yet: planned (record-tool) |
| `src/record_meta.rs`, `src/score_csv.rs` | sidecar JSON; per-frame score CSV | file only: planned (record-core / record-tool) |
| `src/file_serve.rs` | Range/HEAD file streaming | wired, no route yet: planned (record-tool) |
| `src/record_report.rs` | compact reply text | wired, no tool yet: planned (record-tool) |
| `src/record_headers.rs`, `src/mcp_content.rs`, `src/record_progress.rs` | HTTP headers, MCP content, progress notifications | wired, no tool or route yet: planned (record-tool) |
| `src/record_caps.rs` | per-board capabilities, "cannot record" text | wired, not called yet |
| `src/camera_lock.rs` | one camera user at a time | wired, not called yet |
| `src/record_preflight.rs`, `src/record_cleanup.rs` | start checks; startup cleanup | wired, not called yet |
| `src/sensor_modes.rs`, `src/exposure_plan.rs`, `src/encode_params.rs`, `src/h264_sps.rs` | mode table, full-frame exposure, bitrate/GOP/level, SPS parser | wired; not used by `record` yet |
| `src/banding.rs`, `src/refresh_measure.rs` | banding prediction and measurement | wired |
| `src/score_plot.rs` | PNG timeline of scores | wired |
| `src/bin/glitch_scan.rs` | glitch finder on any MP4 (host tool) | present |
| `frame_timing` | frame interval, drops, exposure coverage | planned: no file in `src/` |

Modules that no code calls yet carry `#[allow(dead_code)]` in `main.rs`.
Wiring convention: a module is added with one `mod` line in `src/main.rs`.
Each module must build and test on its own.

## Banding versus glitch

Rolling shutter and a refresh rate that beats against the frame rate give
bands that drift across frames. A real glitch is a frame that differs from
both neighbours. `banding` predicts the beat; the finder reports scores and
the prediction so the agent can judge. Neither is hidden.

## Open points for `record.rs`

* The `record` tool is long-running; progress notifications are a separate item.
* Whether cropping the MP4 to the detected screen happens in the recorder or
  only in the analysis is not decided here; the TVR1 stream carries full-frame
  H.264 plus luma, and cropping the video would mean re-encoding.
