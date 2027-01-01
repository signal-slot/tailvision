# imx8mn-verify: shot-progress2 and mem-fix on tailvision-imx8mn

Two sessions on the LicheeRV Nano unit `tailvision-imx8mn` (riscv64, 128 MiB RAM):

- **Session A, 2026-12-31, 13:28–13:32 UTC** (first attempt of this item): it installed the build
  over ssh and took the timings with curl. Its report was never merged, because it named the
  unit's network address. The numbers below are copied from that report with the addresses
  removed. They were **not** measured again in session B.
- **Session B, 2027-01-01, 21:27:03–21:28:10 UTC** (this attempt). The task machine reached the
  unit **only through its MCP tools**, forwarded by connected. The unit's name did not resolve,
  and every farm node said the unit has no ssh path (it is a camera reached through its own
  tools). So session B could not install anything, run curl against the unit, read dmesg or
  `/proc`, or compute a sha256 on the unit. It re-timed the calls through MCP, and the reply text
  shows which build is running.

All numbers are from the board. None are host results.

## Build and install (session A)

- The build was main `242aaa46751e`. It contains shot-progress2 (`with_heartbeat`, commit
  `2d02f26`) and mem-fix (`check_region_memory`/`MemProbe` in `src/pipeline.rs`, commit
  `f637ac2`). `git merge-base --is-ancestor` confirms that both are ancestors of it.
- Build command: `cargo build --release --target riscv64gc-unknown-linux-musl`. It took 2 m 47 s
  and made a 6 166 208-byte binary.
- Install log:
  1. Before: `/usr/bin/tailvision` had sha256 `ec3a7adca59cff98dd329ed5c6712f88b5ccf4d039c6a3bb69567abf71001670`
     (5 921 384 bytes, dated 2026-12-26), running as pid 408. No `.orig` existed, so it ran
     `cp -p /usr/bin/tailvision /usr/bin/tailvision.orig`.
  2. It sent the new binary over ssh into `/usr/bin/tailvision.new`, checked its sha256 on the
     unit, and `mv`'d it over `/usr/bin/tailvision`.
  3. It ran `/etc/init.d/S96tailvision restart`. The script was not edited. The new pid was 2158
     and stayed the same for the whole session.
  4. No config or init script was changed.

## Large region, `take_screenshot region=[330,260,1410,1250]`

### Session A (curl, progressToken, SSE)

Procedure: JSON-RPC `initialize`, then `notifications/initialized`, then `tools/call` with
`_meta.progressToken`, header `Accept: application/json, text/event-stream`, and
`curl -N --max-time 200`. Times count from when the request was sent.

| call | MemAvailable before | first progress | reply | reply kind | VmHWM after | dmesg oom-kill |
|---|---|---|---|---|---|---|
| large 1 | 51 268 kB | 0.3 s (`working 0 s`) | 5.1 s | error text, `isError: true` | 15 892 kB | none |
| large 2 | 51 112 kB | 2.1 s (slow connection setup) | 5.4 s | error text | 15 892 kB | none |
| large 3 | 50 460 kB | 0.6 s | 4.9 s | error text | 15 892 kB | none |

The `oom-kill`/`Out of memory` line count in dmesg was 0 before and after every call. The process
never restarted.

### Session B (MCP tool through connected, no progressToken visible)

| call | start → end (UTC) | bracket | reply kind |
|---|---|---|---|
| large 0 | 21:27:03 (ran in parallel with the clock reads, so not timed) | – | error text |
| large 1 | 21:27:12.599 → 21:27:21.228 | ≤ 8.6 s | error text |
| large 2 | ran in parallel with the clock reads, so not timed | – | error text |
| large 3 | 21:27:30.951 → 21:27:39.661 | ≤ 8.7 s | error text |

The brackets are clock reads taken before and after each tool call. They include the agent's own
turn time, so they are upper bounds on the service time. The forwarded MCP tool does not expose
progress notifications, so session B gives no time to first progress. It also could not read
dmesg or VmHWM. The service answered every call, the next call was answered normally, and the
`take_screenshot` calls that followed returned images. So the service was running after each call.
Session B cannot tell whether that was the same pid.

Error text (the same each time in session B): "region [330, 260, 1410, 1250] on the 2304x1296 frame
needs about 56 MiB more for detection but only 45 MiB of memory are available; use a region of at
most 960 px on its long side, or pass manual_corners". This string exists only from mem-fix
(`src/pipeline.rs:256`, commit `f637ac2` of 2026-12-30). The unit's SD image is from 2026-12-27,
so the build from session A is still the one running.

### Result for the large region on the unit

- **Time to first progress:** 0.3–2.1 s (session A, with a progressToken).
- **Reply before ~124 s:** yes, every time. It came in 4.9–5.4 s in session A and ≤ 8.7 s in
  session B. It was always the memory-guard error text, never an image.
- **oom-kill in dmesg:** none (session A, checked after each call). Session B could not check.
- **Caveat:** MemAvailable was about 45–51 MiB in both sessions, below the ~56 MiB this region
  needs. So only the refusal path was exercised. Neither session shows whether the call would
  survive with more free memory, so `REGION_DETECT_MARGIN` is still untested on the board.
  Nobody freed memory on the unit, because that would change it.

## Comparison (no regression)

| session | call | first progress | reply | kind | VmHWM after |
|---|---|---|---|---|---|
| A | small region [600,500,900,800] | 0.2 s | 6.1 s (`working 5 s` at 5.2 s) | image | 15 892 kB |
| A | no region | 0.7 s | 10.6 s (`working 5 s` at 6.3 s) | image | 17 152 kB |
| A | small region (2nd) | 4.1 s (slow connection setup) | 7.9 s | image | 17 152 kB |
| B | small region [600,500,900,800], output_width 800 | – | ≤ 12.2 s (21:27:42.215 → 21:27:54.397) | image 800x903, corners Auto | – |
| B | no region, output_width 800 | – | ≤ 14.1 s (21:27:56.012 → 21:28:10.149) | image 800x633, Auto, fills 56 % | – |

- The heartbeats behaved as designed in session A: `working 0 s` at once, then one about every
  5 s, then the reply.
- Plan #620 measured 18–21 s for small boxes and 30.8–68.7 s for `/shot.jpg`. These calls are
  faster, but they come from two short sessions on a link whose speed varies. This doc does not
  claim the build caused the difference.

**Observer overlap:**

- Session A saw no other request during its 4 minutes. The service log was not checked.
- Session B held the exclusive lease from 21:26:26 UTC until it gave the device back after
  21:28:10, so the ~11-minute observers could not overlap with it.

## Final binary state

- `/usr/bin/tailvision` is the **new build** (main `242aaa46751e`, shot-progress2 + mem-fix),
  sha256 `ddcd5b1f6da00457b3d2105c954da5cc6c415e378d459b0f3dd0daaf3408dc51`, 6 166 208 bytes.
  Session A measured that hash on the unit. Session B could not hash the file; its replies show
  that a build containing mem-fix is still the one running.
- `/usr/bin/tailvision.orig` is the old binary, sha256
  `ec3a7adca59cff98dd329ed5c6712f88b5ccf4d039c6a3bb69567abf71001670` (session A).
- Neither change was broken on the board, so the `.orig` was not restored.

Not done: ssh `dd` or localhost curl timings (other items' work). Nothing was run on any other
device.
