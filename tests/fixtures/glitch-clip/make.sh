#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Regenerate the synthetic glitch clips in this directory (and expected.json).
#
# Purpose: host-side fixtures for testing recording analysis (the glitch
# finder) without a board. Each clip is 320x240, 60 fps, 240 frames (4 s),
# H.264 Constrained Baseline, yuv420p, no audio. The base "UI animation" is
# a dark screen with a blue bar sweeping left-to-right (wrapping every ~1.1 s),
# a static green square (top right) and a static grey underline (bottom left),
# so most of every frame is stationary and a glitch stands out.
#
# Note: the bar/band motion uses overlay, whose x/y expressions are
# re-evaluated per frame; drawbox expressions are only evaluated once, so a
# drawbox-x animation would silently produce a static bar.
#
# Determinism: with the same ffmpeg/libx264 build and these fixed options the
# output is byte-for-byte reproducible. A different libx264 version may encode
# slightly different bytes; the properties the tests check (codec, size,
# frame count, fps) and the glitch frame indices are stable regardless.
#
# Usage: bash tests/fixtures/glitch-clip/make.sh   (writes into this dir)
set -euo pipefail
cd "$(dirname "$0")"

command -v ffmpeg >/dev/null 2>&1 || {
    echo "make.sh: ffmpeg not found in PATH; install ffmpeg (needs libx264)" >&2
    exit 1
}
# Encoder probe: captured into a variable rather than written to a temp file,
# so there is nothing to clean up, nothing guessable in a shared /tmp, and no
# need for TMPDIR (which is usually unset).
#
# Deliberately NOT `ffmpeg -encoders | grep -q libx264`: grep -q exits at the
# first match, ffmpeg then dies of SIGPIPE (141), and `set -o pipefail` turns
# that into a pipeline failure, so the check would always report "no libx264".
case "$(ffmpeg -hide_banner -encoders 2>/dev/null || true)" in
    *libx264*) ;;
    *)
        echo "make.sh: this ffmpeg has no libx264 encoder" >&2
        exit 1
        ;;
esac

W=320
H=240
FPS=60
FRAMES=240 # 4 s at 60 fps

# Fixed encode options: small files (CRF 30 is plenty for flat synthetic
# content and keeps the whole fixture well under 300 KB), deterministic.
ENC=(
    -c:v libx264 -profile:v baseline -pix_fmt yuv420p
    -preset slow -crf 30 -an -frames:v "$FRAMES"
)

# Base animation shared by all clips, as one filter_complex graph:
# dark background + two static boxes, then a 40x60 blue bar overlaid with a
# per-frame x expression (360 px/s = 6 px per frame at 60 fps, wrapping over
# 400 px so the bar leaves and re-enters the frame). The graph's output is
# left unlabeled so per-clip glitch filters can be chained after it.
ANIM="color=c=0x182028:s=${W}x${H}:r=${FPS}:d=4,"\
"drawbox=x=250:y=30:w=40:h=40:color=0x3fb950:t=fill,"\
"drawbox=x=30:y=180:w=120:h=8:color=0x8b949e:t=fill[bg];"\
"color=c=0x58a6ff:s=40x60:r=${FPS}:d=4[bar];"\
"[bg][bar]overlay=x='mod(t*360,400)-80':y=90"

gen() { # gen <output.mp4> <filter_complex>
    local out="$1" graph="$2"
    ffmpeg -hide_banner -loglevel error -y \
        -filter_complex "$graph" \
        "${ENC[@]}" "$out"
}

# smooth.mp4: animation only, no glitch. Baseline for false positives.
gen smooth.mp4 "$ANIM"

# black.mp4: one fully black frame (video black, Y=16) at frame 120,
# t = 2.000 s. A single dropped/darkened frame - the classic one-frame LCD
# corruption the owner wants to catch.
gen black.mp4 "$ANIM,drawbox=x=0:y=0:w=iw:h=ih:color=black:t=fill:enable='eq(n,120)'"

# dip.mp4: a 3-frame 40% brightness dip at frames 60-62
# (t = 1.000-1.033 s), like the AM62P flicker seen on tailvision-01:
# whole screen briefly dark. lutyuv scales luma only, chroma untouched.
gen dip.mp4 "$ANIM,lutyuv=y='val*0.4':enable='between(n,60,62)'"

# tear.mp4: frame 180 (t = 3.000 s) has its lower half (rows 120-239)
# shifted 20 px to the right, with a 20 px black strip on the left edge -
# a torn/shifted frame. Built by cropping the lower half from x=0, padding
# 20 px on the left (which drops the rightmost 20 columns) and overlaying
# it back at y=120 for that frame only.
gen tear.mp4 "$ANIM,split[a][b];[b]crop=iw-20:ih/2:0:ih/2,pad=iw+20:ih:20:0[c];[a][c]overlay=0:120:enable='eq(n,180)'"

# band.mp4: NO glitch. A steady horizontal brightness band (320x30, white at
# 30% alpha) drifting vertically about 1 px per frame (40 px amplitude, 4 s
# period), simulating rolling-shutter / refresh beat banding. Frame-to-frame
# change stays tiny everywhere; the glitch finder must not flag it.
gen band.mp4 "$ANIM[anim];color=c=white@0.30:s=${W}x30:r=${FPS}:d=4[band];[anim][band]overlay=x=0:y='40+40*sin(2*PI*t/4)'"

# expected.json: the structural facts the fixture test and the glitch-finder
# tests rely on. Frame indices are 0-based decode order; timestamp = frame/60.
cat >expected.json <<'JSON'
{
  "generated_by": "make.sh",
  "codec": "h264",
  "profile": "Constrained Baseline",
  "pixel_format": "yuv420p",
  "width": 320,
  "height": 240,
  "fps": 60,
  "frames": 240,
  "duration_seconds": 4.0,
  "frame_indices_are": "0-based decode order; timestamp_seconds = frame / 60",
  "animation": "dark screen (0x182028); blue bar 40x60 sweeping at 360 px/s (wraps every ~1.1 s); static green square at (250,30) 40x40; static grey underline at (30,180) 120x8",
  "clips": {
    "smooth.mp4": {
      "glitches": [],
      "notes": "animation only; no glitch anywhere. Baseline clip: the glitch finder must report nothing here."
    },
    "black.mp4": {
      "glitches": [
        {
          "type": "black_frame",
          "frames": [120],
          "timestamps_seconds": [2.0],
          "duration_frames": 1,
          "detail": "frame 120 is fully video-black (every pixel Y=16); neighbouring frames are normal (mean luma ~48). A frame that differs from both neighbours."
        }
      ],
      "notes": "single fully black frame at a known index."
    },
    "dip.mp4": {
      "glitches": [
        {
          "type": "brightness_dip",
          "frames": [60, 61, 62],
          "timestamps_seconds": [1.0, 1.0166667, 1.0333333],
          "duration_frames": 3,
          "detail": "frames 60-62 have luma scaled to 40% (measured mean luma 48.4 -> 18.6, chroma untouched), back to normal at 63. Models the AM62P flicker seen on tailvision-01 (whole screen dark 2-3 frames)."
        }
      ],
      "notes": "3-frame 40% brightness dip."
    },
    "tear.mp4": {
      "glitches": [
        {
          "type": "torn_frame",
          "frames": [180],
          "timestamps_seconds": [3.0],
          "duration_frames": 1,
          "detail": "frame 180's lower half (rows 120-239) is shifted 20 px right with a 20 px black strip on the left edge; the upper half is untouched. A shifted/torn frame, not a brightness change (mean luma barely moves)."
        }
      ],
      "notes": "one frame with the lower half shifted by 20 px."
    },
    "band.mp4": {
      "glitches": [],
      "notes": "NOT a glitch: a 30 px white@30% horizontal band drifts vertically about 1 px per frame (40 px amplitude, 4 s period). Every frame differs slightly from its neighbour (rolling-shutter-style banding), but no abrupt or one-frame event. The glitch finder must not report it; it is the negative control for banding vs real glitch."
    }
  },
  "size_budget_kb": 300
}
JSON

echo "generated:"
ls -l *.mp4 expected.json
total=$(du -cb *.mp4 | tail -1 | cut -f1)
echo "total mp4 bytes: $total (budget: $((300 * 1024)))"
[ "$total" -lt $((300 * 1024)) ] || { echo "make.sh: fixture exceeds 300 KB budget" >&2; exit 1; }