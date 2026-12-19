# Recording pipeline: how the pieces fit together

Developer note for the recording feature (MCP tool `record`, `GET /record.mp4`,
glitch finder). It describes the intended design. Status words refer to the
`main` this note was written on (commit b1dd22d): **present** = the file is in
the tree, **planned** = it is being written in a separate item and is not in
`main` yet. Nothing here reports a result measured on a board.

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
 tailvision (src/record.rs, planned)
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

* LicheeRV Nano: `cvi-still` (`lichee/cvi-still/`, present). Today it is started
  per still and restarts the pipeline each time. Its **video mode** (VENC H.264
  plus the TVR1 luma stream) is planned (item cvi-video); the present binary
  has still capture only. It must be stopped cleanly: killed while streaming it
  can leave the SG2002 VI driver stuck until reboot (see the comment in
  `src/libcamera.rs`), so stop it with SIGTERM first and SIGKILL only after a
  grace period.
* Pi Zero W / Zero 2 W: `rpicam-vid` (launcher planned) or the V4L2 M2M encoder
  (`src/v4l2.rs` is present; the encoder ioctls are planned). `rpicam-still`
  and `rpicam-vid` cannot share the pipeline handler.

tailvision itself never opens the sensor. The existing still path keeps a
process-wide mutex in `src/libcamera.rs` (present) so one camera program runs
at a time; `camera_lock` (planned) extends this so a recording and a still
exclude each other and the loser gets a plain "camera busy" message instead of
a hung child. A still taken while recording is refused, not queued.

## Memory bounds

The boards have little RAM; the rules are:

* Encoding is in hardware (VENC / Pi encoder). tailvision never encodes video.
* The TVR1 parser hands out one record at a time; it does not collect the
  stream.
* The MP4 writer appends samples to the file as they arrive. Its heap grows
  only with the sample tables (a few bytes per frame; at 60 fps, 60 s is 3600
  entries) that must be written at the end, never with the video bytes.
* Analysis frames go through `record_queue` (planned), a fixed-capacity queue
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

* LicheeRV: `/root/recordings/`. Never `/tmp` or `/var/tmp`: on the LicheeRV
  they are RAM, so a recording there eats the memory the pipeline needs
  (`src/libcamera.rs` already says this for stills).
* Pi: a directory on the SD card, also not tmpfs.
* `recordings` (planned) owns that directory: naming, retention (oldest removed
  first, a size/count cap) and safe lookup. A request names a recording by id;
  it is looked up in the directory, never joined to a user-supplied path.
* `record_meta` (planned) writes a sidecar JSON next to each MP4 (mode, fps,
  drops, events); `score_csv` (planned) writes per-frame scores there while
  recording runs.
* `file_serve` (planned) streams the MP4 for `/record.mp4` and `/recordings/`
  with Range and HEAD, reading from the file in chunks.
* `record_preflight` (planned) checks free disk, that the target is not tmpfs,
  and free memory before the recorder is started.

## Failure handling

* Recorder exits early, hangs, or the pipe breaks: tailvision stops the child
  (SIGTERM, then SIGKILL), finishes nothing half-written, and returns an error
  that says what happened.
* Partial file: an MP4 whose writer did not finish (no moov atom, cancelled
  request, error) is deleted, together with its sidecars. Only a completed file
  is kept and listed.
* tailvision killed or crashed during a recording: the recorder child is
  started with a parent-death signal (as in the still path) so it does not
  outlive us holding the camera, and `record_cleanup` (planned) at startup
  kills orphaned recorders and removes leftover partial files.
* Camera busy: reported at once, nothing started.
* Board that cannot record: `record_caps` (planned) holds per-board
  capabilities and the plain "cannot record" message that the tool returns.
* A truncated or corrupt TVR1 stream ends the recording with an error; the
  parser must not panic or allocate from an unchecked length field.

## Module map

Status as of the base commit. All the recording modules listed below were
absent from `src/` and `lichee/` on this base; they are in other items.

| Module | Role | Status |
|---|---|---|
| `lichee/cvi-still` (still mode) | LicheeRV camera program | present |
| `lichee/cvi-still` video mode (VENC H.264 + TVR1 luma stream) | LicheeRV recorder | planned |
| rpicam-vid launcher / V4L2 M2M H.264 encoder | Pi recorder | planned (`src/v4l2.rs` present, without encoder ioctls) |
| `src/tvr1.rs` | streaming TVR1 parser | planned |
| `src/mp4.rs` | streaming H.264 MP4 writer | planned |
| `src/glitch.rs` | finder: frame differences in the screen region | planned |
| `glitch_period` | periodic-event analysis | planned |
| `glitch_stills` | before/glitch/after cropped stills | planned |
| `luma_region` | screen-region luma extraction | planned |
| `record_queue` | bounded frame queue | planned |
| `record_params` | option parsing shared by MCP and HTTP | planned |
| `recordings` | on-disk storage, retention, lookup | planned |
| `file_serve` | Range/HEAD file streaming | planned |
| `record_report` | compact reply text | planned |
| `record_caps` | per-board capabilities, "cannot record" text | planned |
| `camera_lock` | one camera user at a time | planned |
| `frame_timing` | frame interval, drops, exposure coverage | planned |
| `banding` | rolling-shutter / refresh banding prediction | planned |
| `src/record.rs` | ties the above together | planned |

Wiring convention: a module is added with one `mod` line in `src/main.rs`.
Each module must build and test on its own, without the unlanded ones.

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
