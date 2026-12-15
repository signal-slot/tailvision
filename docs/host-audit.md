# Host audit

Date: 2026-12-13
Commit: `2df4f03` (main, "LicheeRV Nano: autofocus that finds the focus")
rustc: 1.100.1 (20ddd0171 2026-11-25)

**NOTHING ran on a board.** Every result here is static analysis on the
host, a code reading, or emulation under qemu user mode (qemu 8.2.2 on an
x86_64 Linux host). Emulation is not a board result. No camera, no screen,
no radio, no USB gadget and no real clock behaviour was tested. No device
of the farm was used.

Where this file says "recorded", the figure comes from the report of an
earlier item of plan #725 and was not repeated here. Where it says
"re-run", it was repeated on the writing machine for this file.

## 1. ISA check (riscv64gc-unknown-linux-musl, for the C906)

The SG2002's C906 core is RV64GC with the old vector extension 0.7.1.
Anything newer than that would trap as an illegal instruction.

What ran (static, re-run):

```
cargo build --release --target riscv64gc-unknown-linux-musl
sha256sum target/riscv64gc-unknown-linux-musl/release/tailvision
readelf -A -h <binary>
llvm-objdump -d --no-show-raw-insn <binary>      # rustup component llvm-tools
```

Results:

- sha256: `173adb94cc757f0ee87a29f0ef1231b34f9cfa68cd9fdea8728dfe894d3f22c1`
  (depends on this exact toolchain and commit).
- ELF flags `0x5` (RVC, double-float ABI).
- `Tag_RISCV_arch`: `rv64i2p1_m2p0_a2p1_f2p2_d2p2_c2p0_zicsr2p0_zifencei2p0_zmmul1p0_zaamo1p0_zalrsc1p0_zca1p0_zcd1p0`.
  That is RV64IMAFDC plus Zicsr and Zifencei. The rest are sub-extension
  names of M, A and C. There is no V, no Zba, Zbb, Zbs, Zicond or Zfh.
- Disassembly: 1,534,662 instructions, 180 distinct mnemonics. A search
  for vector mnemonics (`v*`, `vsetvli`), Zba/Zbb/Zbs (`sh1add`, `andn`,
  `clz`, `ctz`, `cpop`, `rev8`, `zext.h`, `min`, `max`, `rol`, `ror`,
  `bset`, `bclr` and friends) and Zicond (`czero.*`) found none.
- One `csrr <reg>, vlenb` pattern appears in a small function (about
  seven sites in the listing). It sits in a register-number switch that
  returns a saved register value. It reads like unwinder or debug
  register access, not vector code. It was not traced to a named
  function: the release binary has no symbols. `vlenb` is also a CSR in
  vector 0.7.1, so the instruction would not trap there. It would only
  run if that code path is reached.
- `unimp` appears 1,642 times. It is the trap instruction after
  `panic`/`unreachable`, not normal flow.

Verdict: **pass.** No instruction outside RV64GC was found.

Did not run:

- The binary never ran on a C906. qemu's default CPU is not a C906
  and does not model its quirks (for example its non-standard cache and
  page-table bits).
- The optional run with `-cpu rv64,v=off` was not done.
- The `vlenb` function was not named (needs a build with symbols).
- Host GNU objdump cannot disassemble RISC-V, so `llvm-objdump` was used.

For comparison, the arm build's `readelf -A` (re-run) reports
`Tag_CPU_arch: v6`, `Thumb-1`, `VFPv2`. That matches the Pi Zero's
ARM1176. Plan #718's `armv6-isa-check` covers the full arm scan.
Its sha256 here is `ac569bc1812050e52e7562838250bd6d1a33fd81b71fa67f332b4ca2853bbaf5`.

## 2. qemu smoke run (emulation)

**This is emulation (qemu 8.2.2 user mode), not a board result.**

Tools: `qemu-riscv64-static` and `qemu-arm-static`, 8.2.2
(Debian `1:8.2.2+ds-0ubuntu1.20`), unpacked into
`$CONNECTED_DEPS_DIR/qemu`.

Re-run on the writing machine:

| Run | Command | Result |
| --- | --- | --- |
| `--version` | `qemu-riscv64-static tailvision --version` | `tailvision 0.1.0` |
| `--help` | same with `--help` | usage printed, includes `--usb-console` and `--usb-console-file` |
| `--version` (arm) | `qemu-arm-static tailvision --version` | `tailvision 0.1.0` |
| startup | `--state-dir <tmp> --bind 127.0.0.1:18080 --no-hotspot --status-file ''` with `RUST_LOG=info` | access key generated, camera backend `V4l2`, "no USB device controller", "listening", then a clean "shutting down" on SIGTERM. Both builds. |
| HTTP, loopback, no key | `/` and `/shot.jpg` | 403 and 401. Both builds. |

The startup runs report the board as `Board::Other`: the host has no
`/proc/device-tree/model`, so the V4L2 path was taken, not the LicheeRV
one.

- `--usb-console` was checked only as help text. Its gadget code could
  not run: there is no USB device controller, so the log says gadget mode
  is off.
- **Fake LicheeRV model run.** Re-run here: **not run.** The fake
  `/proc/device-tree/model` needs a bind mount, which needs a user
  namespace. `unshare -Urm` fails with `uid_map: Operation not permitted`
  (`kernel.apparmor_restrict_unprivileged_userns = 1`), and `proot` and
  `bwrap` are not installed on this machine.
- Recorded (item `qemu-fake-model-retry`, a different machine): the run
  was done there with qemu 8.2.2 under proot 5.5.0, the model file bound
  to `/proc/device-tree/model`. This file reports it as a recorded
  emulation result only. Its log lines were not kept in this file's
  inputs, so the exact output is **not recorded** here. It noted that the
  log never names the detected board.
- The first attempt (item `qemu-smoke`, Run 3) was **not run** for the
  same AppArmor reason.

Did not run: camera capture, libcamera, the LicheeRV still-capture path,
the screen, the touch gadget, the hotspot (`--no-hotspot` was used), and
the tailnet. Nothing was run as root.

## 3. Dependency audit

Tools, fetched into `$CONNECTED_DEPS_DIR/cargo-tools/bin` (not on PATH):
`cargo-audit` 0.23.0 and `cargo-deny` 0.22.3. Advisory DB: 1,641
advisories, 261 crates in `Cargo.lock` (re-run on 2026-12-13; the DB
moves daily).

### RustSec (`cargo audit`, re-run)

Six vulnerabilities:

| ID | Crate | Version | Patched |
| --- | --- | --- | --- |
| RUSTSEC-2026-0462 | rmcp | 3.5.0 | >=3.9.0 (HTTP client buffering) |
| RUSTSEC-2026-0461 | rmcp | 3.5.0 | >=3.6.0 (unbounded tool schema cache in the Streamable HTTP **server**) |
| RUSTSEC-2026-0457 | rmcp | 3.5.0 | >=3.7.0 (OAuth client SSRF filter) |
| RUSTSEC-2026-0650 | serde_json | 1.0.151 | >=1.0.157 (stack overflow on untrusted `Value`) |
| RUSTSEC-2026-0659 | serde_json | 1.0.151 | >=1.0.156 |
| RUSTSEC-2026-0649 | serde_json | 1.0.151 | >=1.0.157 (`RawValue` skips validation) |

Warnings: unmaintained `chrono` (RUSTSEC-2026-0543), `paste`
(RUSTSEC-2024-0436), `ttf-parser` (RUSTSEC-2026-0192); unsound `tokio`
1.53.2 (RUSTSEC-2026-0386, patched in >=1.53.3); yanked
`owned_ttf_parser`, `pin-project-lite`, `serde`, `serde_core`,
`serde_derive`.

Which apply to tailvision: RUSTSEC-2026-0461 applies to the open MCP
endpoint. The two other rmcp ones are client-side and tailvision is a
server. The serde_json ones apply wherever untrusted JSON is parsed
(the web actions and MCP bodies). The tokio one concerns `AsyncFd::new`
and is a patch-level bump.

This item changed **no** `Cargo.lock`. See Open items.

### Licences (`cargo deny check licenses`, re-run)

The project is MIT. With no config, cargo-deny rejects every licence.
With an allow-list of the licences actually present, the check passes:
MIT, Apache-2.0 (also with LLVM-exception), BSD-2/3-Clause, BSL-1.0,
CC0-1.0, Zlib, Unicode-3.0, Unlicense, 0BSD, IJG, NCSA, LGPL-2.1-or-later.

- The only LGPL entry is `r-efi` (5.3.0 and 6.0.0). Its licence is a
  choice of MIT, Apache-2.0 or LGPL-2.1-or-later. It is a UEFI crate:
  it does not appear in the normal dependency tree of either release
  target, so it is not linked.
- `jpeg-encoder` is IJG. If the project quotes licences, IJG needs its
  attribution.
- NCSA is `libfuzzer-sys`, which is not linked in a release build.
- No GPL or AGPL crate is in the lock file or the normal tree of either
  target.
- The imx708 register data is `lichee/cvi-still/imx708.regs`, a runtime
  data file in the repository. It is not compiled into the binary (no
  `include_str!`/`include_bytes!` of it found in `src/`). That keeps
  the binary free of the GPL-licensed register data.

Verdict: licences fit MIT. Advisories: **fail** until the Cargo.lock
bumps and the rmcp decision are done.

Did not run: the built ELF files were not scanned for statically linked
GPL libraries (the musl link line has none by inspection, not by scan).
`cargo deny check bans` and `sources` were not run. No `deny.toml` is in
the repository (not added: out of scope).

## 4. Network security review

Method: code reading and upstream source, plus a local namespace run on
an x86_64 debug build by the `net-security-review` item. In this file
only the loopback checks in section 2 were repeated. The review of the
IPv6 link-local and tailnet paths was **not** emulated. **No result is
from a board.**

What a client can reach, from the code (`web.rs:38-78`, recorded) and the
loopback runs (re-run, section 2):

| Path | Access |
| --- | --- |
| `/`, `/api/state` | 403 from loopback; served to hotspot and LAN clients (the setup page) |
| `/mcp` | Bearer `mcp_key` |
| `/shot.jpg` | Bearer, or `?key=` in the URL (which can leak into logs) |
| `/debug.jpg`, `/screen.jpg` | Bearer only |
| setup JSON actions | POST from hotspot or LAN clients |

The `mcp_key` is generated on first start and stored in
`<state-dir>/config.json`.

Findings recorded from the review (full text, severities and the
detailed evidence are in the item's report and are **not recorded**
here; labels are the report's own):

- F1: the hotspot is WPA2 with a public default password (open only if
  the password file is empty). It carries the PSK, the auth key and the
  access key in cleartext on that link. An evil twin can read them.
- F2: leave the key out of `/api/state` for hotspot clients.
- F3: body-less POSTs need a JSON or custom header requirement, `Host`
  needs an allow-list against DNS rebinding, and responses need
  `X-Frame-Options` or CSP `frame-ancestors` and `Referrer-Policy`.
- F7: the expensive parts of `api_state` should be cached.
- The MCP endpoint has an unbounded tool-schema cache (RUSTSEC-2026-0461
  above). It is a known issue.
- `--usb-console`: the console on the USB cable needs an account with a
  password. The review raised the `ttyGS0` handler (it should end in
  `login`) and the image side of it. See Handoffs.
- F1, F3, F4 and F5 meet in the `require_key` / `classify` gate. Plans
  #712 and #714 should agree who makes that change.

### Setup page (client side)

Method: static read of `src/setup.html` plus jsdom emulation (Node 22).
**Nothing ran on a board or in a real browser.** This review did not
start from the net-security-review's conclusions.

Recorded: the page has client-side points (F4 and F5 in that report,
about rendering SSIDs, hostnames and state, and the handling of the key
and PSK fields). The minimal F4+F5 subset and a diff against `2df4f03`
exist in the item's report. Their exact text is **not recorded** here.
This item did not apply them. See Open items.

Related, from that report: use `autocomplete="new-password"` on the PSK
and auth-key fields; allow `https:` only for Tailscale login links
(a custom plain-http control server would show as text).

The MCP endpoint, the HTTP router and the parsers are fuzzed on the host
with cargo-fuzz. See [fuzzing.md](fuzzing.md) for the targets, run times
and findings. These are host-only results. They say nothing about
behaviour on a board.

Did not run: any real browser, any external pen-test tool, any run on the
hotspot or tailnet path.

## 5. Size and startup RSS (emulation)

**RSS below is emulation (qemu 8.2.2 user mode). It is the qemu
process's own RSS, so it includes qemu's overhead. Treat it as an upper
bound for the board, not a board measurement.**

Binary size (re-run, release, `Cargo.toml` profile as committed):

| Build | Bytes | MiB |
| --- | --- | --- |
| riscv64gc-unknown-linux-musl | 6,484,920 | 6.18 |
| arm-unknown-linux-musleabihf | 6,897,248 | 6.58 |

Startup RSS (re-run: one sample at 8 s after start, idle, loopback bind,
`--no-hotspot`, the qemu process):

| Build | VmRSS | VmHWM | VmSize |
| --- | --- | --- | --- |
| riscv64 | 14.3 MB | 14.3 MB | 0.77 GB |
| arm | 15.7 MB | 15.7 MB | 4.9 GB |

Recorded (earlier items, other machines): about 14.5 MB for riscv64
(item `qemu-smoke`), and about 17.5 MB with VSZ about 0.8 GB under proot
(item `qemu-fake-model-retry`). The figures agree within a few MB.

Against RAM (board figures are the vendor's published numbers, not
measured here): the LicheeRV Nano has 256 MB; the Pi Zero has 512 MB.
Both startup figures are under 7% of the smaller one. Binary and idle
RSS look comfortable. That is **not** a statement about load.

Did not run: RSS while capturing, encoding JPEG, serving MCP or the setup
page; RSS on a board; the LicheeRV's reserved ION/camera memory (not
found, so the free RAM for userland is **not recorded**). The arm VSZ
is a qemu mapping figure and means little.

## Handoffs

Faults found in files owned by other plans. Line numbers were not kept in
the reports given to this item, so only the file is given. A failing-test
sketch follows each.

- **Plan #714** (`web.rs`, `netmgr*`, `capture.rs`, `deploy/lichee/**`,
  `deploy/install-lichee.sh`):
  - F1/F2: key in `/api/state` and cleartext over the hotspot. Test:
    call `api_state` with a hotspot-classified peer and assert the
    response has no `mcp_key`, `psk` or auth-key field.
  - F3: add `Host` allow-list, `X-Frame-Options`/`frame-ancestors`,
    `Referrer-Policy`. Test: GET `/` with `Host: evil.example` is
    rejected; the response carries `X-Frame-Options: DENY`.
  - F7: cache `api_state` parts. Test: two quick requests do not run the
    expensive probes twice.
  - Also: F4, F6 (`install-lichee.sh`), F8 (`capture.rs`), F11, F12.
  - `/shot.jpg?key=` can leak the key into logs. Test: the request
    logger does not print the query string.
  - Nits: trailing-dot `DNSName` in `urls.tailnet`; a stale toast.
- **Plan #712** (`main.rs`, `screen*`): F2 (`main.rs`), F5, F8
  (`main.rs`, `screen.rs`), F9. A header/`Host` middleware on the router
  is a `main.rs` change. Test: as the F3 sketch above, through the
  router.
- **Plan #718** (`board.rs`, `build-image.sh`, `tailscale.rs`,
  `config.rs`): F2 (`build-image.sh`), F7 (NOPASSWD), F13. Suggestion:
  let an env var such as `TAILVISION_DT_MODEL` or a `--board` flag
  override the model path in `board.rs`, so CI can fake a LicheeRV
  without a namespace. Test: set it to `"LicheeRV Nano"` and assert
  `current() == Board::LicheeRvNano`. Optional: filter `AuthURL` to
  `https://` in `tailscale.rs`.
- **Plan #724** (`deploy/build-image-lichee.sh`, `tests/image_lichee_*.rs`):
  F2. Add an image test that the `ttyGS0` handler ends in `login`.
- **Plan #714 / #718** (observation, not a fault): the startup log does
  not name the detected board. A `board = LicheeRvNano` line would make
  fake-model checks direct.
- **Plan #722** (`README*.md`) and **plan #714** (`lichee/README.md`): a
  GPL aggregation note for the imx708 register data belongs in one of
  them. If licences are quoted, `jpeg-encoder` needs IJG attribution.
- **Plan #723**: nothing found.

## Open items

For this plan to fix itself:

1. `Cargo.lock` advisory bump (patch level only, must pass the full
   gate): `cargo update -p serde_json --precise 1.0.157` and
   `cargo update -p tokio --precise 1.53.3`. The yanked crates
   (`serde*` 1.0.229, `pin-project-lite`, `owned_ttf_parser`) can go in
   the same item if the gate passes. Not done here: it is outside this
   item's one-file contract.
2. `src/setup.html`: apply the F4+F5 subset from the setup-page review
   and run the full gate. Re-check the diff if another plan edits the
   page first. The jsdom harness needs `npm install jsdom@25` again.

For the planner, not this plan:

- rmcp >= 3.6.0 (RUSTSEC-2026-0461) is a minor bump. It touches
  `Cargo.toml` and possibly `src/main.rs` (plan #712). It needs its own
  plan.
- A real board check of everything above: ISA on a C906, LicheeRV
  detection, USB console, and RSS under load.
