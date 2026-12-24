# RT1170 LCD, real camera footage, no glitch

`quiet.mp4`: 26 consecutive frames of the lit i.MX RT1170 LCD (Slint printer
demo, static home screen), seen by the tailvision camera
`rt1170-01-tailvision` (LicheeRV Nano W + Camera Module 3 Wide) on
2026-12-24, 07:40:50-07:42:53 UTC. **No glitch anywhere.** The glitch finder
must report nothing here. It is the real-noise negative control next to the
synthetic `tests/fixtures/glitch-clip/smooth.mp4`. Full data and scores:
`docs/glitch-tuning-2/rt1170.md` (this is clip A3 there).

| Property | Value |
|---|---|
| Codec | H.264 Constrained Baseline, yuv420p, no audio |
| Size | 152x264 (portrait, as the camera sees the panel; UI text runs top to bottom) |
| Frames | 26, nominal 1 fps (duration 26 s). Real spacing was 4.9 s on average in this slice (3.9 s median over the whole series), see below |
| Bytes | 215524 (budget 300 KB) |
| sha256 | `2addf9b1d18756da7743bf6002a2724fd642aba5c944fadcd9895eb64a30c505` |
| `glitch_scan quiet.mp4` | 26 frames, analysed at 138x240, baseline d1 median 0.62, p95 0.72, max 0.72, **no events** |
| `glitch_scan quiet.mp4 --max 152x264` | median 0.62, p95 0.62, max 0.68, no events |

## Source

Frames were not recorded as video: the unit's MCP server has no record tool.
Each frame is one `take_screenshot` JPEG, requested back to back:

```
take_screenshot region=[960,450,1400,1060]
                manual_corners=[[924,445],[1218,435],[1260,960],[886,968]]
                output_width=304 output_height=528 quality=92 skip_frames=0
```

They were numbered in arrival order (series frames 52-77 of 211) and saved as
`A3.d/0000.jpg` .. `0025.jpg` (304x528 JPEG). The full-size frames are not
in the repository. Footage stays on the machine that took it.

## Cut command

Same encoder family and option style as `tests/fixtures/glitch-clip/make.sh`
(libx264, baseline, yuv420p, `-preset slow`, no audio), with ffmpeg
7.0.2-static:

```
ffmpeg -hide_banner -loglevel error -y -framerate 1 -i A3.d/%04d.jpg \
    -vf scale=152:264:flags=area \
    -c:v libx264 -profile:v baseline -pix_fmt yuv420p -preset slow -crf 20 \
    -an -bitexact -map_metadata -1 quiet.mp4
```

Halving the size keeps the clip under 300 KB. Sensor grain makes the
full-size 26-frame clip 0.8 MB at CRF 20. Halving loses nothing at the
default analysis size: `glitch_scan` scales to fit 320x240 (138x240 here)
before its at most 160x120 grid. CRF 20 keeps the camera noise. The source
JPEGs analysed at 152x264 give median 0.62 / p95 0.68 / max 0.69, and this
file gives 0.62 / 0.72 / 0.72. Higher CRF values smooth the noise away (at
full size, CRF 26 dropped the median from 0.68 to 0.57).
