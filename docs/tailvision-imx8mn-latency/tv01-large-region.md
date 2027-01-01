# tailvision-01: large-region take_screenshot (plan #635, item tv01-large-region)

Board: **tailvision-01** (LicheeRV Nano W, SG2002, riscv64, MemTotal 130868 kB, no swap). Shared observation
only: nothing installed, restarted, reconfigured or tapped, and no code change. The only side effect is the
one the large call caused itself (see below). Every board statement here comes from ssh and curl on the unit,
not from host results. The unit's tailnet address is written `<unit-ip>`. Farm host names, addresses and
accounts are left out.

Two sessions:

- **Run A, 2026-12-31 18:48–18:51 UTC** (attempt 1 of this item). This session sent the one large-region
  call and the 640x480 comparison. Its result was not merged, only because the first draft of this note
  gave the unit's tailnet address. The measurements below are those of run A.
- **Run B, 2027-01-01 22:08 UTC** (this attempt). Read-only re-check: memory, pids, binary hash, dmesg and
  one `GET /shot.jpg`. Run A had already killed tailvision with the large call. So, following the item
  ("if it was killed, do not repeat") and its non-goal ("more than one large-region call"), run B did
  **not** send the large region again.

## Verdict

**The large region killed tailvision on tailvision-01.** `take_screenshot` with `region=[330,260,1410,1250]`
was sent once. After 6.9 s it gave **an empty reply**: no image and no JSON-RPC error. The kernel OOM-killed
tailvision (pid 500) and the supervisor started a new one (pid 498). With the binary it runs today,
tailvision-01 has the same limit as tailvision-imx8mn (imx8mn-observe.md). **MemAvailable just before the
call: 40940 kB** (48032 kB at the first reading, 18:48:42).

## Binary

`/usr/bin/tailvision`: 6482488 bytes, sha256
`8086f4f33418410d23082755cffc6de17d0d59ae38496c1a2a56dd5f17932149`, byte-identical to
`/usr/bin/tailvision.orig` (sha256 checked in run B; run A checked the size only). This is the same binary
as in tv01-observe.md section 5. It is not main's tip and has neither the mem-fix nor the shot-progress2
change.

## Memory state before the call (run A)

`/proc/meminfo` and `/proc/<pid>/status` at 18:48:42:

```
MemTotal 130868 kB  MemFree 2836  MemAvailable 48032  Buffers 1000  Cached 49292
SwapTotal 0  CommitLimit 65432  Committed_AS 216832 (past the limit; no swap)
tailvision  pid 500   VmRSS  3976 kB   VmHWM 29192 kB
tailscaled  pid 403   VmRSS 44128 kB   VmHWM 52584 kB   (its ssh child for my session: 20344 kB)
load average 3.13 3.10 3.08, uptime 5 d 10 h
```

At 18:49:55, just before the call: MemFree 2508 kB, **MemAvailable 40940 kB**, tailvision VmRSS 1768 kB,
VmHWM 29192 kB. tailscaled alone holds about 44 MB (34 % of RAM).

## The one large call (run A)

The call went from the unit to its own tailnet address, `http://<unit-ip>/mcp`. Loopback answers 401, and
`tailvision-01` does not resolve for curl on the task machine (as in tv01-observe.md). The sequence was MCP
`initialize`, `notifications/initialized`, then one `tools/call` of `take_screenshot` with
`{"region":[330,260,1410,1250]}` and `curl --max-time 200`, all under `timeout`.

| Item | Value |
|---|---|
| Start / end | 18:50:01 / 18:50:08 UTC |
| curl | HTTP 200 (SSE headers at 0.006 s), `time_total` **6.94 s**, 28 bytes, rc 0 |
| Reply | `data: ` / `id: 0/0` / `retry: 3000`, then end of stream. No JSON-RPC result, no error. Kind: **empty** |
| tailvision pid before / after | 500 / none right away; **498** at 18:50:17 (new pid, started by the supervisor) |
| MemAvailable before / after | 40940 kB / 42012 kB (after the kill) |
| dmesg | `[469025.673644] tokio-rt-worker invoked oom-killer`, `Out of memory: Killed process 500 (tailvision) total-vm:69852kB, anon-rss:40056kB`, `oom_reaper: reaped process 500` |

The killed process reached anon-rss 40056 kB during the call, above its earlier VmHWM of 29192 kB.

## Recovery

- **Run A, 18:50:17:** the new tailvision (pid 498) was running. `GET /shot.jpg` on the unit
  (`--max-time 60`) returned HTTP 200, 2056224 bytes, in **7.5 s**. The service came back without manual
  action.
- **Run B, 2027-01-01 22:08:34:** still pid 498 (parent: the `S96tailvision restart` shell, pid 1140).
  `GET /shot.jpg` on the unit (`--max-time 60`) returned HTTP 200, 2060517 bytes, ttfb 5.24 s, total
  **5.30 s**.

## Comparison: 640x480 region `[330,260,970,740]` (run A, 18:50:54)

The reply was HTTP 200 after 9.90 s, 199 bytes, JSON-RPC **error** -32603: `no screen found in the region;
make it a little larger than the screen, or pass manual_corners`. That box holds no whole screen in this
scene, so no image came back either. There was no kill: the pid stayed 498, MemAvailable went from 41364 to
38648 kB, VmHWM from 4828 to 26300 kB, and dmesg had no new oom line. So the process peaked near 26 MB with
the small region, while with the large one it went past 40 MB anon and was killed.

## Run B state (2027-01-01 22:08 UTC, read-only)

```
up 6 days 13:34, load average 3.05 3.08 3.08
MemTotal 130868 kB  MemFree 1948  MemAvailable 47048  Cached 49588  AnonPages 38968
SwapTotal 0  CommitLimit 65432  Committed_AS 221392
tailvision  pid 498  State S  VmRSS  4368 kB  VmHWM 26300 kB  RssAnon 696 kB
tailscaled  pid 403  State S  VmRSS 41928 kB  VmHWM 54152 kB  RssAnon 28968 kB
```

tailvision's VmHWM is still 26300 kB, exactly the value after the 640x480 call in run A. Since run A, no
call pushed that process higher and nothing killed it. dmesg no longer holds the run A oom lines: its ring
now starts at kernel time 511829 s, after the kill at 469025 s. No oom line is in the current ring.

## Other findings (for the planner)

- In run A, dmesg also held an **earlier** OOM kill of tailvision that I did not cause: pid 1142,
  anon-rss 46744 kB, kernel time 462925 s, about 100 min before run A. That is the pid tv01-observe.md saw.
  The other caller that polls the unit about every 11 minutes may have triggered it (unconfirmed).
- `logread` does not exist on this image, so the kernel ring buffer was the evidence source.
- For imx8mn-verify and later: re-time the large region with the mem-fix binary only on a unit that may be
  restarted. On tailvision-01, with its current binary, a second large call would again kill the live
  service.

## What did not run

- A second large-region call (non-goal; the first one killed the service).
- Any install, restart, calibrate, tap or input; other devices.
- A 640x480 call in run B (run A's comparison stands).

## Gate (task machine, host only)

This note changes no code. These results are from the host, not the board.

| Command | Result |
|---|---|
| `cargo fmt --check` | PASS (exit 0) |
| `cargo clippy --all-targets -- -D warnings` | PASS (exit 0) |
| `cargo test` | PASS: 5318 passed, 0 failed, 28 ignored |
| `cargo build --release --target arm-unknown-linux-musleabihf` | PASS (exit 0) |
| `cargo build --release --target riscv64gc-unknown-linux-musl` | PASS (exit 0) |
