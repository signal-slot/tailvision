# tailvision-imx8mn latency: final report (plan #635)

Question: why did the LicheeRV Nano camera unit `tailvision-imx8mn` answer `GET /shot.jpg` in 30.8–68.7 s
(docs/tailvision-imx8mn-check.md, plan #620), against 2.0–2.4 s on `tailvision-01` in
docs/lichee-pipeline-timing.md, and why did `take_screenshot` with `region=[330,260,1410,1250]` (a
1080x990 box) lose its transport after about 124 s?

This report is built only from the merged per-item docs in `docs/tailvision-imx8mn-latency/` and from
`docs/tailvision-imx8mn-check.md`. It adds no new measurement. Unit addresses are written
`<unit-tailnet-ip>`; farm machine names, tailnet names and real addresses are left out. `handoff-472.md` is
present and is the place for the detection findings.

## Answer in short

1. **The slow `/shot.jpg` is the tailnet path to this one unit, not the service.** The service time
   (ttfb) is 4.5–7.5 s on imx8mn and 4.0–7.0 s on tailvision-01: the same order. The body (1.2–1.9 MB) is what
   is slow on imx8mn: 23–261 KB/s over the tailnet, against 0.85–1.23 MB/s on tailvision-01 (raw ssh `dd`,
   6–50x). The same unit pulled 3 MB from the internet over its Wi-Fi at 1.6 MB/s, with a strong link
   (-40 dBm). The hop inside the tailnet path is **not pinned down** (section 5).
2. **No regression in main is shown.** The 2.0–2.4 s of docs/lichee-pipeline-timing.md is a comparison between
   documents (another scene, another build, another day), not a bisect. Nothing was bisected, because the
   timings did not point to a regression.
3. **The large region died of memory, not of time.** On imx8mn the kernel OOM-killed `tailvision` about
   8 s after the call, 2 of 2 times, with an empty reply (anon-rss 55.6 and 55.2 MB). The ~124 s was not
   reproduced as a cut; it is most likely a death plus a client waiting on a closed stream (a hypothesis
   for the 124 s figure; the 8 s death is measured). The host profile shows 47.3 MiB of a 55.8 MiB peak come
   from one whole-frame `resize` in `detect_in`. The same kill happened on tailvision-01 with its old binary.
4. **Fixes merged:** MCP progress heartbeats (`with_heartbeat` in `src/record_progress.rs`, used from
   `src/main.rs`) and a memory guard for regions (`check_region_memory` in `src/pipeline.rs`). On the unit the
   large region now gets an error reply in about 5 s with no oom-kill. It does not make the large region
   produce an image; that needs a change in `detect_in` (plan #472).

## 1. Timings

Every row below is from a board. "Task machine" = curl or MCP from a connected task machine that reaches the
unit through a LAN gateway (it has no tailscaled). "Unit" = curl on the unit to its own `<unit-tailnet-ip>`
(localhost answers 401 without the key, so the tailnet address was used). ttfb = time to first byte; for the
MCP `take_screenshot` the reply is SSE, so the headers come at once and the time that counts is the total.

| Unit | Request | From | Time | Source |
|---|---|---|---|---|
| imx8mn | `/shot.jpg` (plan #620 observation) | task machine | 30.8–68.7 s | check.md |
| imx8mn | `/shot.jpg`, 4 calls | task machine | ttfb 4.7–5.9 s, total 10.2–10.9 s (3 calls) and 39.8 s (1 call) | imx8mn-observe §1 |
| imx8mn | `/shot.jpg`, 4 more calls, 1.9 MB body | task machine | ttfb 4.5–7.5 s, total 15.3–20.8 s, body 146–179 KB/s | tailnet-observe §3 |
| imx8mn | `/shot.jpg`, 2 calls | unit | 4.7 and 7.1 s | imx8mn-observe §2 |
| imx8mn | `/debug.jpg`, 2 calls | task machine | 20.8–21.7 s (ttfb 15.5–16.8 s) | imx8mn-observe §1 |
| imx8mn | `/debug.jpg`, 1 call | unit | 15.8 s | imx8mn-observe §2 |
| imx8mn | `take_screenshot` no region, 2 calls | task machine | 18.8 and 22.4 s | imx8mn-observe §1 |
| imx8mn | `take_screenshot` region 840x770 `[470,350,1310,1120]` | task machine | 13.1 s | imx8mn-observe §1 |
| imx8mn | `take_screenshot` large region, before the fix, 2 calls | task machine | empty reply after 8.1 and 8.0 s, OOM kill | imx8mn-observe §1 |
| imx8mn | `take_screenshot` large region, plan #620 | client of the MCP forward | no reply, dropped after ~124 s, 3 of 3 | check.md |
| imx8mn | `take_screenshot` on the unit itself | unit | **not run** (it would repeat the OOM kill) | imx8mn-observe §2 |
| tailvision-01 | `/shot.jpg`, 5 calls, ~2.07 MB | task machine | ttfb 4.0–5.3 s, total 5.1–7.1 s | tv01-observe §1 |
| tailvision-01 | `/shot.jpg`, 4 calls | unit | ttfb 4.5–7.0 s, total 4.6–7.1 s | tv01-observe §2 |
| tailvision-01 | `take_screenshot` no region, 3 calls | task machine | 12.2–13.2 s | tv01-observe §1 |
| tailvision-01 | `take_screenshot` no region, 3 calls | unit | 11.1–13.0 s | tv01-observe §2 |
| tailvision-01 | `/shot.jpg`, recovery after the kill, 2 calls | unit | 7.5 s and 5.3 s | tv01-large-region |
| tailvision-01 | `take_screenshot` large region, old binary, 1 call | unit | empty reply after 6.9 s, OOM kill (anon-rss 40.1 MB) | tv01-large-region |
| tailvision-01 | `take_screenshot` 640x480 region `[330,260,970,740]` | unit | error "no screen found in the region" after 9.9 s, no kill | tv01-large-region |
| imx8mn | **large region after the fix** (session A, progressToken, 3 calls) | task machine, curl | first progress 0.3–2.1 s; reply 4.9–5.4 s; always the guard error text (`isError: true`), never an image; no oom-kill; VmHWM 15.9 MiB | imx8mn-verify |
| imx8mn | large region after the fix (session B, 2 timed calls) | MCP tool forwarded by connected | reply ≤ 8.6 s and ≤ 8.7 s (upper bounds, include the agent's own turn time), guard error | imx8mn-verify |
| imx8mn | small region `[600,500,900,800]`, no region, after the fix | task machine | 6.1–7.9 s and 10.6 s, images; heartbeat `working 0 s` at once, then about every 5 s | imx8mn-verify |

Service-side stage times (pipeline log, capture / decode / detect / warp_encode): imx8mn 4.4–4.6 s /
0.86–0.88 s / 2.8–5.4 s / 0.3–4.7 s (sum 11.3–12.9 s); tailvision-01 3.9–4.9 s / 1.0–1.2 s / 2.2–3.4 s /
2.6–4.1 s (sum 10.7–12.3 s). These are the same on every call of the day on both units, including calls of
other callers about every 11 minutes.

### Comparison with docs/lichee-pipeline-timing.md

That document gives `/shot.jpg` 2.43 s and `/debug.jpg` 19.73 s on tailvision-01, measured on the unit, with
the camera not aimed at a screen. tailvision-01 now answers `/shot.jpg` in 4.6–7.1 s on the unit. So the
2.0–2.4 s is not reproduced on tailvision-01 either. This is **a comparison between documents** (different
scene, different build, different day; the JPEG body is 0.49 MB there and 2.07 MB now), **not a bisect**.
Neither the installed binary of either unit nor the older build that produced 2.43 s was built or installed
for a timing comparison, so no regression in main is shown or excluded by timing alone.

## 2. The tailnet path and the Wi-Fi

| | tailvision-imx8mn | tailvision-01 |
|---|---|---|
| Wi-Fi link | -40 dBm, 2.4 GHz 40 MHz; rx 258 / tx 229 MBit/s (one reading), 52 / 206 MBit/s (another) | -55 dBm, 5 GHz; rx / tx 258 MBit/s |
| Interface errors | 0 errors, 0 drops | 0 errors; RX dropped 330133 of 7.41 M since boot (not investigated) |
| Router / internet | 2 ms to the router; 3 MB from the internet at 1.6 MB/s | not measured |
| tailnet peers (from the unit) | active peers `direct`; no relay seen; the exact peer on the task machine's path not identified | gateway in front of the task machine: direct, `tailscale ping` 11 ms |
| Ping from the task machine | 20 x 56 B: 0 % loss, rtt 22.7 / 50.9 / 263.6 ms | 20 x 56 B: 5 % loss, rtt 11.2 / 29.1 / 70.3 ms |
| Raw ssh `dd` over the tailnet (no tailvision) | 23–138 KB/s (observe); 102–261 KB/s (tailnet-observe) | **0.85–1.23 MB/s** (4 MiB in 3.4–5.0 s) |
| tailscaled | 1.104.1, kernel tun mode, `tailscale0` MTU 1280, RSS 42–53 MB, 15–58 % of a core, system 47–53 % busy during a transfer | 1.104.1, MTU 1280, RSS 42–47 MB |

What follows from it:

- It is **not the Wi-Fi link**: strong signal, clean counters, and the same `wlan0` moved 1.6 MB/s outside the
  tailnet.
- It is **not the service**: ttfb is the service time; the body then takes 5–13 s more on imx8mn and 0.7–2.3 s
  on tailvision-01 for a body of about the same size.
- It is **not a tailscaled CPU limit**: during a transfer it used about 15 % of a core and the system was
  about 53 % idle (tailnet-observe §4). imx8mn-observe saw up to 58 % in another sample.
- It is **not memory pressure at that moment**: MemAvailable 41–44 MB, flat.
- tailvision-01 has the same tailscale version, MTU, SoC and image class and is 6–50x faster through its
  tailnet path. So the cause is on the path to this one unit (its route, its peers, loss or RTT jitter on
  the direct path), **not in main's code**. This is the strongest conclusion the data allows; it does not
  name the hop (section 5).

## 3. Load, memory and versions

| | tailvision-imx8mn | tailvision-01 |
|---|---|---|
| Load average | 3.0–3.8, idle | 3.05–3.8, idle |
| Why | kernel threads in `D` state (`cvitask_isp_*`), plus the Wi-Fi bus RX thread at ~8 % CPU; not CPU saturation (83–90 % idle in `top`) | same kind of load (`D` threads); one `top` sample only |
| MemTotal / swap | 130868 kB, none | 130868 kB, none |
| MemAvailable, idle | ~41–54 MB | 40.9–48 MB |
| `tailscaled` RSS | 42–53 MB (VmHWM 53.6 MB) | 42–47 MB (VmHWM 52.6–54.2 MB) |
| `tailvision` RSS | idle 1.5–5.6 MB; VmHWM 31 MB (old binary) | idle 1.8–4.6 MB; VmHWM 26–29 MB |
| `MemAvailable` vs real headroom | at the first OOM only ~60 kB of file pages were left: "Cached" 47 MB is not droppable, so MemAvailable overstates the headroom by about that amount | same layout |
| OOM kills | the two large-region kills of imx8mn-observe (anon-rss 55.6 / 55.2 MB); none after the fix (dmesg checked, session A) | the large-region kill (anon-rss 40.1 MB vs 40.9 MB available) plus an earlier kill of pid 1142 (anon-rss 46.7 MB) about 100 min before, cause unconfirmed |
| Swap / pressure files | none / `/proc/pressure` absent | none |

### Installed binaries against main

| Unit | When | Installed `/usr/bin/tailvision` | Against main |
|---|---|---|---|
| imx8mn | 2026-12-30 (observe) | sha256 `ec3a7adc…1670` (5 921 384 B, 2026-12-26), `--version` `tailvision 0.1.0` | not main's tip; commit unknown (`--version` has no commit) |
| imx8mn | after session A | `ddcd5b1f…dc51` (6 166 208 B), main `242aaa46751e`, with shot-progress2 and mem-fix | tip at that time; the old binary is `/usr/bin/tailvision.orig` (`ec3a7adc…1670`) |
| tailvision-01 | 2026-12-31 to 2027-01-01 | `8086f4f3…2149` (6 482 488 B), byte-identical to `/usr/bin/tailvision.orig` | not main's tip; has neither the memory guard nor the heartbeats; commit unknown |

`S96tailvision` on imx8mn was not edited. The unit stayed on the new build because nothing broke; a rollback
needs someone with ssh to the unit (task machines had no ssh path in session B).

## 4. Diagnosed causes

**A. Slow `/shot.jpg` and `take_screenshot` replies on imx8mn: the tailnet path to this unit.** Evidence:
service ttfb equals that of tailvision-01; the body is slow on imx8mn only (raw ssh throughput 6–50x lower,
with the same version of tailscaled and a clean, strong Wi-Fi link). Effect on the client: a 1.2–1.9 MB body
at 0.03–0.26 MB/s adds 5–13 s, and up to about 34 s in the worst call (39.8 s total against ttfb 5.9 s). The
30.8–68.7 s of plan #620 was reproduced once (39.8 s). The cause is outside tailvision's code, so no code
fix was made for it.

**B. Large region lost at ~124 s: the process ran out of memory.** On both units the 1080x990 region made the
kernel kill `tailvision` after 6.9–8.1 s and the client got an empty SSE stream with no JSON-RPC reply. The
host allocator profile (host-region-memory) attributes 47.25 MiB of the 55.79 MiB peak to `screen::detect_in`
resizing the whole 2304x1296 frame when the box's long side is over 960 px: a 40.50 MiB RGBA-f32 intermediate
plus a 6.75 MiB copy, on top of the 8.54 MiB frame. That fits the 55 MB anon on the unit; it is a host count,
not a board measurement, and the unit's musl allocator and page rounding were not measured. Other boxes peak
at 13–16 MiB. The region size does not explain a 124 s computation (host detect 0.43 s for this box; the host
to board ratio of 23–32x comes from tailvision-01's C906 and is not applied to imx8mn, which was not
measured). The 124 s itself was **not reproduced**: no call was cut at 124 s in any later session, so the
link from "killed after ~8 s" to "dropped after ~124 s" is a hypothesis: a client waiting on a stream that was
closed without an answer, possibly with queueing behind abandoned calls on the camera lock.

## 5. Fixes merged, and what they do on the board

| Fix | Where | Effect seen on the board |
|---|---|---|
| MCP progress heartbeats for `take_screenshot` and `capture_debug` (`with_heartbeat`) | `src/record_progress.rs`, used in `src/main.rs` | session A: `working 0 s` at once, then about every 5 s until the reply. They do not stop the OOM kill by themselves (observe: the process died at 8 s with no answer). |
| Memory guard for regions (`check_region_memory`, `REGION_DETECT_MARGIN` 8 MiB) | `src/pipeline.rs` | large region refused before detection with an error text ("needs about 56 MiB more ... only 45 MiB available; use a region of at most 960 px on its long side, or pass manual_corners"): reply in 4.9–5.4 s, VmHWM 15.9 MiB, no oom-kill, 3 of 3. |

mem-profile measured the guard's estimate (`fw*h*16 + fw*g*fh*g*3`, `g = min(960/max(rw,rh),1)`) against the
host counter: 42 467 328 + 7 077 888 bytes, equal to the byte.

Limits of the fix:

- With MemAvailable at 45–51 MiB on the unit, **any region whose long side is over 960 px is refused**. The
  client now gets an answer, but never an image for the large region. The success path at this size was
  **never run on the board** and `REGION_DETECT_MARGIN` is untested there.
- The real fix is to resize only the box (crop first, then resize) inside `detect_in`, which belongs to plan
  #472 and is described in handoff-472.md and host-region-memory.md §4. It would also remove the ~180 ms
  timing step seen on the host above 960 px.
- The tailnet slowness is not fixed by anything in this plan.

## 6. Not decided

- **Which hop of the tailnet path is slow.** What would narrow it: a transfer to the unit from a real tailnet
  peer on the same LAN; `ss -ti` retransmits during a transfer; a `tailscale ping` from the task machine's
  own gateway; tailvision-01's body-transfer speed per stream (tv01-observe gives ~300 KB/s per HTTP stream).
- **The 124 s.** Reproduction failed; only the 8 s death is measured. A cut by the forwarding layer cannot be
  excluded from the data.
- **The commit of the old installed binaries** (both units): `--version` has no commit.
- **The other caller** that polls each unit about every 11 minutes may hit the same memory limit on
  tailvision-01 (unconfirmed); `logread` does not exist on the image.
- **Detection**: on tailvision-01's current scene, the corners differ from call to call (fill 47–64 %), and
  the 640x480 box `[330,260,970,740]` finds no screen; the imx8mn unit shows a round screen and the region
  run detected a box, not the panel. These belong to plan #472; see **handoff-472.md** for the findings.

## 7. What ran on which board and what did not run

**Host results are not board results.** The host numbers (region timing at 0.05–0.45 s, the allocator profile
of 55.79 MiB, the 23–32x C906 ratio) were measured on an x86-64 task machine. They say where the memory goes
in the code; they do not say how either unit behaves, and no board behaviour in this report is claimed from
them.

Ran on tailvision-imx8mn (board):
- read-only ssh observation: `/proc`, `iw`, `ip`, `tailscale status/ping/netcheck`, dmesg, syslog, sha256;
  curl to `<unit-tailnet-ip>` for `/shot.jpg` and `/debug.jpg`; a 3 MB internet download; ssh `dd`;
  from the task machine `/shot.jpg`, `/debug.jpg`, `take_screenshot` (plain, small region, large region, the
  latter killing the process twice), pings (imx8mn-observe, tailnet-observe);
- install of main `242aaa46751e` and the large-region re-timing with progress tokens (imx8mn-verify, session A);
- re-timing through the MCP tools only, without ssh (session B).

Ran on tailvision-01 (board, shared observation): `/shot.jpg` and plain `take_screenshot` from the task
machine and on the unit, ssh `dd`, Wi-Fi, load, memory and version read-outs (tv01-observe); one large-region
call and one 640x480 call, plus a read-only re-check (tv01-large-region).

Host only: the riscv64 builds and their hashes; the region timing (host-region-timing); the allocator
profile (host-region-memory, mem-profile); the fix tests of mem-fix and shot-progress2.

**Did not run:**
- a bisect of older main builds, and any timing comparison with the build behind the 2.0–2.4 s figure
  (non-goal; the timings pointed to the network, not to a regression);
- `take_screenshot` with the large region from the unit itself (localhost/tailnet address);
- `tailscale ping` from the task machine (no tailscale binary there);
- on imx8mn after the fix: dmesg, VmHWM and sha256 in session B (no ssh path); the success path of a large
  region with enough free memory; musl allocator and per-call RSS sampling of the unit during a request;
- on tailvision-01: the fixed build (it still runs the old `.orig` binary), a second large-region call,
  `/debug.jpg`, regions other than the two above;
- ssh `dd` on tailvision-01 to the same hosts as on imx8mn, a transfer to the unit from a real tailnet peer,
  `ss -ti` retransmits;
- a reproduction of the ~124 s cut.
- Missing source docs: none. All of imx8mn-observe.md, tv01-observe.md, host-region-timing.md,
  host-region-memory.md, imx8mn-verify.md, tailnet-observe.md, tv01-large-region.md and handoff-472.md were
  present. tv01-observe.md is the merged retry (tv01-observe2); the earlier tv01-observe attempt left no doc.
- Not touched: tailvision-frdm-mcxn947, rt1170-01-tailvision.

## 8. Sources

`docs/tailvision-imx8mn-check.md`, `docs/lichee-pipeline-timing.md`, and in `docs/tailvision-imx8mn-latency/`:
`imx8mn-observe.md`, `tv01-observe.md`, `host-region-timing.md`, `host-region-memory.md`, `imx8mn-verify.md`,
`tailnet-observe.md`, `tv01-large-region.md`, `handoff-472.md`.
