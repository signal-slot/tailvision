# c4 provenance: commits in 2e633bf..HEAD on c4's forbidden paths

Method: `git log 2e633bf..HEAD` restricted to `src/screen*` and
`deploy/lichee/S96tailvision`, then `git log` on `src/main.rs` with hunk
inspection (`git show <hash> -- src/main.rs`), then `git for-each-ref
--contains` over `refs/connected/origin/heads` to find the nearest branch
that holds each commit. History since 2e633bf is linear (49 commits, no merge
commits), so there is no merge commit to name. Hashes are the same on the
branches as on main, so the branches are the ones that were fast-forwarded or
picked into it.

## Table

| Commit | Subject | Author date | Paths | Originating branch / plan | plan #635: |
|---|---|---|---|---|---|
| 02199c7 | screen: faster detect_all with bit-identical results | 2026-12-30 | `src/screen*` (screen.rs and the screen/ modules; its message names multi::fast_canny, refine::best_ring, tv02_timing) | Branch not determinable: its own branch ref is not among the refs available here. Nearest refs holding it are later branches (for example `connected/01a2cb9b-4ef6-7527-b1c1-560902c6f047`, 6 commits after it), which only inherited it. Content is detection and tv02_timing speed work, the kind of screen work plan #472 owns. No plan number in the message. | no (probably; origin unknown) |
| 26ad393 | tv02_timing: judge the time budget only in release builds | 2026-12-29 | `src/screen/timing_tests.rs` (test code only) | Nearest branch: `connected/01a2c58a-27ed-729b-afc6-dc5e0b7a776b` (2 commits after it), which inherited it. Its own branch is not determinable. It comes from the tv02_timing work, the same screen line as 02199c7. No plan number in the message. | no (probably; origin unknown) |
| 532d74a | main: stop_getty takes the proc root, port and signal call; tests use a fake tree | 2026-12-30 | `src/main.rs` (stop_ttygs0_getty, stop_getty, usb_serial_role_tests) | Branch `connected/01a2c6f9-80b7-7461-bd8d-67ce0bc96f2a`. The commits beside it on that branch (`tests/image_lichee_ttygs0 ...`, `Setup page: ask for the setup code when the unit answers locked`) are USB-console/setup work, matching plans #613/#625. The branch's commit subjects carry no plan number, so the plan mapping comes from content only. | no |

No commit in 2e633bf..HEAD touches `deploy/lichee/S96tailvision`.
The only commits touching `src/main.rs` are 532d74a and 2d02f26 (below).

## shot-progress2 commit in src/main.rs

| Commit | Subject | Author date | Paths | Branch | USB-console hunks? |
|---|---|---|---|---|---|
| 2d02f26 | take_screenshot and capture_debug: MCP progress heartbeats while the camera works | 2026-12-30 | `src/main.rs` (+28/-5), `src/record_progress.rs` | Held by `connected/01a2c5c2-40dc-712d-8d4a-2e43a86a6c3b` (1 commit after it). The shot-progress2 branch (`connected/01a2c5d7-f3ab-70d1-8f7b-6e03d5958b70`) is not among the available refs, so the match to that branch is by subject and paths, not by ref. | none: a grep of its `src/main.rs` diff for getty, usb, ttyGS and console finds nothing |

The hunk text was inspected with `git show 2d02f26 -- src/main.rs`; it is
limited to the MCP progress heartbeat path.

## Verdict

- Plan #635's own `src/main.rs` commit (2d02f26, shot-progress2) touches no
  USB-console code and nothing under `src/screen*` or
  `deploy/lichee/S96tailvision`.
- 532d74a is the USB-console stop_getty change. By branch neighbours and
  content it belongs to the #613/#625 line, not to any plan #635 item.
- 02199c7 and 26ad393 are `src/screen*` changes from the screen-timing line
  (#472-style). Neither touches files of the #635 items (pipeline,
  mcp_content, region_peak_memory, Cargo.toml, record_progress, docs).
- So no plan #635 commit touches c4's forbidden paths. The literal check
  `git diff --stat 2e633bf -- 'src/screen*' deploy/lichee/S96tailvision`
  is non-empty only because other plans' work reached main in the same range.

## Not determined

- The originating branch of 02199c7 and 26ad393: their own branches are not
  among the available refs (277 refs were left out of this clone), and the
  messages name no plan. "Not plan #635" rests on subject, content and paths,
  not on a branch or trailer naming another plan.
- The shot-progress2 branch ref itself is not available; 2d02f26 is tied to
  it by subject and paths.
- The commit trailers are only a Co-Authored-By line; none names a plan or item.
