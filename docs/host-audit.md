# Host audit

Date: 2026-12-14
Commit: `0d55972` (tip of main when this update was written). The first
version of this file was written at `2df4f03`; this update re-runs the
checks at the tip, after the lock fix `9d72320` and the setup page fix
`1b93433` (plan #479) and the setup page fixes `255930d` (plan #725, not
this plan) were merged.
rustc: 1.100.1 (20ddd0171 2026-11-25)

**Plan #479 ran NOTHING on a board.** Its results here are static analysis on the
host, a code reading, or emulation under qemu user mode (qemu 8.2.2 on an
x86_64 Linux host). Emulation is not a board result. No camera, no screen,
no radio, no USB gadget and no real clock behaviour was tested. No device
of the farm was used by plan #479. Board results of later plans
(tailvision-01 tailnet checks for F2/F3/F7 and the AIC8800 log,
tailvision-02 checks) are marked as such below; the hotspot side is
**not run**.

Where this file says "recorded", the figure comes from the report of an
earlier item of plan #725 and was not repeated here. Where it says
"re-run", it was repeated at the tip (`0d55972`) for this update, on a
machine with rustc 1.100.1, llvm 23.1.5-rust-1.100.1 (llvm-objdump from
`rustup component add llvm-tools`), GNU readelf, qemu 8.2.2,
cargo-audit 0.23.0 and cargo-deny 0.22.3.

## 1. ISA check (riscv64gc-unknown-linux-musl, for the C906)

The SG2002's C906 core is RV64GC with the old vector extension 0.7.1.
Anything newer than that would trap as an illegal instruction.

What ran (static, re-run):

```
cargo build --release --target riscv64gc-unknown-linux-musl
sha256sum target/riscv64gc-unknown-linux-musl/release/tailvision
readelf -A -h <binary>
llvm-objdump -d --mattr=+v,+zba,+zbb,+zbs --no-show-raw-insn <binary>
```

`--mattr` makes llvm-objdump decode RVV 1.0 and the bit-manipulation
extensions, so any such opcode would show up by name instead of as
`<unknown>`. The disassembly was reduced to a mnemonic histogram and
searched for `v*`, `sh1add`/`sh2add`/`sh3add`, `andn`, `orn`, `clz`,
`ctz`, `cpop`, `rev8`, `bset`, `bclr`, `binv`, `bext` (and `xnor`, `min`,
`max`, `rol`, `ror`, `zext.h`, `sext.b/h`, `czero.*`, `add.uw`,
`slli.uw`).

Results:

- sha256 at the tip: `d2197340c7b89b6ab59653fe2751efa32916e40b581a346ba940405c0d943601`
  (depends on this exact toolchain and commit; the first version of this
  file had `173adb94...` at `2df4f03`).
- ELF flags `0x5` (RVC, double-float ABI).
- `Tag_RISCV_arch`: `rv64i2p1_m2p0_a2p1_f2p2_d2p2_c2p0_zicsr2p0_zifencei2p0_zmmul1p0_zaamo1p0_zalrsc1p0_zca1p0_zcd1p0`.
  That is RV64IMAFDC plus Zicsr and Zifencei. The rest are sub-extension
  names of M, A and C. There is no V, no Zba, Zbb, Zbs, Zicond or Zfh.
- Disassembly at the tip: 1,536,314 instructions, 183 distinct mnemonics.
  The search above found **no** match: zero vector, Zba, Zbb, Zbs or
  Zicond mnemonics. (First version at `2df4f03`: 1,534,662 and 180,
  also no match.)
- One `csrr <reg>, vlenb` pattern appears in a small function: seven
  sites at `.text` addresses `5d9ec2`, `5db104`, `5db1b0`, `5df96a`,
  `5dfa4a`, `5e3dfc` and `5e415c`. These are CSR reads, not vector
  opcodes, so `--mattr=+v` decodes them by name. It sits in a register-number switch that
  returns a saved register value. It reads like unwinder or debug
  register access, not vector code. It was not traced to a named
  function: the release binary has no symbols. `vlenb` is also a CSR in
  vector 0.7.1, so the instruction would not trap there. It would only
  run if that code path is reached.
- `unimp` appears 1,683 times. It is the trap instruction after
  `panic`/`unreachable`, not normal flow.

Tip re-check after the rmcp 3.9.0 bump (commit `7a9f278`), host emulation
and static analysis only. Built at `575e900`
(`cargo build --release --target riscv64gc-unknown-linux-musl`):

- sha256 `46f40a17d8d800392c551214fb7058dcd7b80e3e076af02859868a0277c27e34`,
  6,805,504 bytes.
- `readelf -A`: arch `rv64i2p1_m2p0_a2p1_f2p2_d2p2_c2p0_zicsr2p0_zifencei2p0_zmmul1p0_zaamo1p0_zalrsc1p0_zca1p0_zcd1p0`
  (rv64imafdc with zicsr/zifencei/zca/zcd). No V, no Zb*.
- `llvm-objdump -d --mattr=+v,+zba,+zbb,+zbs`: about 1.62 million
  instructions (the earlier `tip-isa-recheck` counted 1,618,638; this
  run's line count was 1,618,639, 183 mnemonics), **zero hits**. The only
  name match was `zext.b` x2536, which is a base-ISA alias, not Zbb.
- The binary is stripped, so a future hit could not be named by function
  without an unstripped build (not made: it would change the profile).

Verdict: **pass.** No instruction outside RV64GC was found at the tip.
Nothing needs an address list beyond the `vlenb` sites above.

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
Its sha256 at the tip is `c7fc7097814d4dba1094a9be916835dd19173a1e5756ab40472cf8dc9934b4c6`.

## 2. qemu smoke run (emulation)

**This is emulation (qemu 8.2.2 user mode), not a board result.**

Tools: `qemu-riscv64-static` and `qemu-arm-static`, 8.2.2
(Debian `1:8.2.2+ds-0ubuntu1.20`), unpacked into
`$CONNECTED_DEPS_DIR/qemu-new` for this update.

Re-run at the tip (both release builds, rebuilt for this update):

| Run | Command | Result |
| --- | --- | --- |
| `--version` | `qemu-riscv64-static tailvision --version` | `tailvision 0.1.0` |
| `--help` | same with `--help` | usage printed, includes `--usb-console` and `--usb-console-file` |
| `--version` (arm) | `qemu-arm-static tailvision --version` | `tailvision 0.1.0` |
| startup | `--state-dir <tmp> --bind 127.0.0.1:18080 --no-hotspot --status-file ''` with `RUST_LOG=info` | "listening", "no status LED found", then a clean "shutting down" on SIGTERM. Both builds. (The first version also recorded the generated access key, camera backend `V4l2` and "no USB device controller"; those lines were not re-read at the tip.) |
| HTTP, loopback, no key | `/` and `/shot.jpg` | 403 and 401. Both builds. |

The plain startup runs above (no fake model) report the board as
`Board::Other`: the host has no `/proc/device-tree/model`, so the V4L2
path was taken, not the LicheeRV one.

- `--usb-console` was checked only as help text in those runs. Its gadget
  code could not run: there is no USB device controller, so the log says
  gadget mode is off.
- **Fake LicheeRV model run (emulation, not a board).** Done at the tip
  with qemu 8.2.2 and proot 5.1.0 (tools in `$CONNECTED_DEPS_DIR/qemu`
  and `$CONNECTED_DEPS_DIR/proot-x`): the model file bound to
  `/proc/device-tree/model`, run as
  `LD_LIBRARY_PATH=.../proot-x/usr/lib/x86_64-linux-gnu proot -b model:/proc/device-tree/model qemu-riscv64-static tailvision ...`.
  The log names the board: `board = LicheeRvNano`. The
  `/proc/cviusb/otg_role` WARN and "gadget mode off" are expected in
  emulation (no such file, no controller). The model string in the log
  carries a trailing newline; that is cosmetic and lives in
  `src/board.rs`, owned by plan #718 (handoff, not changed here).
- An earlier attempt with `unshare -Urm` failed (`uid_map: Operation not
  permitted`, `kernel.apparmor_restrict_unprivileged_userns = 1`), which
  is why proot is used.

Did not run: camera capture, libcamera, the LicheeRV still-capture path,
the screen, the touch gadget, the hotspot (`--no-hotspot` was used), and
the tailnet. Nothing was run as root.

## 3. Dependency audit

Tools, installed with `cargo install --locked --root
$CONNECTED_DEPS_DIR/cargo-tools cargo-audit cargo-deny` (not on PATH, in
`$CONNECTED_DEPS_DIR/cargo-tools/bin`): `cargo-audit` 0.23.0 and
`cargo-deny` 0.22.3. Latest re-run 2026-12-20 at the tip `df27f50`
(includes `7a9f278`, rmcp 3.5.0 -> 3.9.0): advisory DB 1,663 advisories,
last-updated 2026-12-19 (`c5d0516`), 267 crates in `Cargo.lock`.
`Cargo.lock` is unchanged since `c24e56c`, where the first pass of this
close re-ran the same tools the same day with the same numbers. An
earlier re-run was 2026-12-14 at `0d55972` (DB 1,641 advisories, 261
crates); the DB moves daily.

### Cargo.lock changes (commit `9d72320`)

Lock file only, patch/minor level inside the existing `Cargo.toml`
requirements. The host gate passed for it.

| Crate | Old -> new | Why |
| --- | --- | --- |
| serde_json | 1.0.151 -> 1.0.157 | RUSTSEC-2026-0650, -0659, -0649 |
| tokio | 1.53.2 -> 1.54.2 | RUSTSEC-2026-0386 |
| owned_ttf_parser | 0.25.1 -> 0.25.3 | yanked |
| pin-project-lite | 0.2.17 -> 0.2.19 | yanked |
| serde, serde_core, serde_derive | 1.0.229 -> 1.0.230 | yanked |
| ab_glyph | 0.2.32 -> 0.2.33 | needed so owned_ttf_parser 0.25.3 compiles |

### RustSec at the tip (`cargo audit`, re-run at `df27f50`)

Command: `$CONNECTED_DEPS_DIR/cargo-tools/bin/cargo-audit audit`, run
2026-12-20 at the tip `df27f50` (which includes `7a9f278`, rmcp 3.5.0 ->
3.9.0). It **exits 0 with no vulnerability reported**, 3 allowed
warnings. Advisory DB 1,663 advisories, last-updated 2026-12-19;
`Cargo.lock` has 267 crate dependencies. No new advisory appears, and
`rmcp` is not mentioned in the output.

The three rmcp advisories that the `0d55972` re-run (rmcp 3.5.0) left
open are **closed** by `7a9f278`:

| ID | Crate | Was | Patched in | State at `df27f50` |
| --- | --- | --- | --- | --- |
| RUSTSEC-2026-0461 | rmcp | 3.5.0 | >=3.6.0 (unbounded tool schema cache in the Streamable HTTP **server**) | gone (rmcp 3.9.0) |
| RUSTSEC-2026-0457 | rmcp | 3.5.0 | >=3.7.0 (OAuth client SSRF filter) | gone (rmcp 3.9.0) |
| RUSTSEC-2026-0462 | rmcp | 3.5.0 | >=3.9.0 (HTTP client buffering) | gone (rmcp 3.9.0) |

rmcp 3.9.0 is at or above every fix version (0461 >=3.6.0, 0457 >=3.7.0,
0462 >=3.9.0), so `cargo audit` no longer reports any of them; the handoff
to plan #712 is **closed** by this re-run (see Handoffs and Open items).
The earlier fixes remain: serde_json (0650, 0659, 0649) and tokio (0386)
by `9d72320`; the yanked-crate warnings stay gone.

Warnings (no fix upstream): unmaintained `chrono` 0.4.45
(RUSTSEC-2026-0543), `paste` 1.0.15 (RUSTSEC-2024-0436), `ttf-parser`
0.25.1 (RUSTSEC-2026-0192). They are listed as explicit handoffs below
("no action possible now").

### cargo-deny (re-run at the tip `df27f50`, 2026-12-20)

Commands (global options go before `check`; the config lives in
`$TMPDIR/deny.toml`, not in the repository; the allow-list adds IJG for
`jpeg-encoder`):

```
cargo-deny --manifest-path Cargo.toml --config $TMPDIR/deny.toml check advisories licenses  # advisories ok, licenses ok
```

Pass (cargo-deny 0.22.3): `advisories ok, licenses ok`, exit 0.
`advisories FAILED` at the earlier `0d55972` re-run listed exactly
RUSTSEC-2026-0457, -0461 and -0462; at `df27f50` none of the three
appears, matching `cargo audit`. The licence census (`list`) was not
re-run in this pass.

### Licences (`cargo deny check licenses`, re-run)

The project is MIT. With no config, cargo-deny rejects every licence.
With an allow-list (MIT, Apache-2.0 and the others below, in `$TMPDIR/deny.toml`) the check passes (`licenses ok`):
MIT, Apache-2.0 (also with LLVM-exception), BSD-2/3-Clause, BSL-1.0,
CC0-1.0, Zlib, Unicode-3.0, Unlicense, 0BSD, IJG, NCSA, LGPL-2.1-or-later.

- The only LGPL entry is `r-efi` (5.3.0 and 6.0.0). Its licence is a
  choice of MIT, Apache-2.0 or LGPL-2.1-or-later, so MIT or Apache-2.0
  can be taken. It is a UEFI crate: `cargo tree --target <t> -e normal`
  shows no `r-efi` for either release target, so it is not linked.
- `jpeg-encoder` is IJG. If the project quotes licences, IJG needs its
  attribution.
- NCSA is `libfuzzer-sys`, which is not linked in a release build.
- No GPL or AGPL crate is in the lock file or the normal tree of either
  target.
- The imx708 register data is `lichee/cvi-still/imx708.regs`, a runtime
  data file in the repository (re-checked at the tip). It is not
  compiled into the binary: `grep -rn imx708 src | grep -E
  'include_(str|bytes)'` finds nothing. That keeps the binary free of the
  GPL-licensed register data.

Verdict: licences fit MIT, no GPL linked. Advisories at `df27f50`:
**none open** — the three rmcp ones are closed by `7a9f278` (rmcp 3.9.0,
confirmed by the 2026-12-20 re-run); every other advisory is fixed or an
unmaintained warning with no upstream fix.

Done 2026-12-15 (plan #507): the built ELF files were scanned for
statically linked GPL libraries; the result is in `docs/licensing.md`.
`cargo deny check bans` and `sources` were not run. No `deny.toml` is in
the repository (not added: out of scope).

### GPL imx708 register scan and licence re-check at the tip

**GPL register scan** (item `gpl-regs-scan`, code reading and host tool
run): no GPL imx708 register data is inlined in code. `imx708.c` holds no
register tables, and `lichee/cvi-still/imx708.regs` is the only
GPL-tagged file. The riscv64 release binary (6,805,392 bytes) and
`cvi-still` (284,864 bytes) contain no register strings and no register
sequences. Informational: 70 own files lack an SPDX header; the licence
is covered by `LICENSE` and `Cargo.toml`.

**cargo-deny licence re-check after the rmcp bump** (item
`tip-deny-licenses`, host tool run): the allow-list above still passes
(`licenses ok`); the six crates the bump added carry licences from that
list, no GPL/AGPL is in the lock file, and the three unmaintained
warnings (`chrono`, `paste`, `ttf-parser`) are unchanged. The tool
versions, DB commit and date are in that item's report and are not
repeated here. The deny config is not in the repository: re-create it
from the allow-list above and put `$CONNECTED_DEPS_DIR/cargo-tools/bin` on
PATH. Verdict: licences fit MIT, no GPL linked.

### Gate status at the tip

Item `tip-gate-check` (host tool run): fmt, clippy `-D warnings`, cargo
test and both release cross builds were re-run at the tip; its result is
the reference for this commit, which changes only this file.
`tests/pi_touch_hid.rs::touch_report_layout_matches_descriptor_order`
had failed earlier; the item found no change to the code needed for the
gate, and a re-run of `cargo test --test pi_touch_hid` on this item's
checkout passed (7 of 7). The test matches the **source text** of the
report body in `src/gadget.rs`, so it is fragile, not wrong.
Optional handoffs, nothing is open for the gate:

- **Plan #714** (`src/gadget.rs`): add a byte-level unit test in `mod tests`:
  `assert_eq!(touch_report_bytes(true, 0x1234, 0x0567), [1, 0x34, 0x12, 0x67, 0x05]);`
  `assert_eq!(touch_report_bytes(false, 0, 0), [0; 5]);` clamp to
  `TOUCH_MAX` (`u16::MAX` gives `[1, 0xFF, 0x7F, 0xFF, 0x7F]`) and
  `len() == TOUCH_REPORT_LEN`. Failing-test sketch: swapping `xl, xh` for
  `xh, xl` in `touch_report_bytes` fails the first assert; the
  text-matching test cannot see such a rewrite. A `key_report_bytes` test
  would protect the keyboard report likewise.
- **Plan #718** (`tests/pi_*.rs`): once that exists, cut
  `touch_report_layout_matches_descriptor_order` down to the
  descriptor-order check. Also: strip the trailing newline of the board
  model string in `src/board.rs`.

Plan #479 ran nothing on a board.

## 4. Network security review

Method: code reading and upstream source, plus a local namespace run on
an x86_64 debug build by the `net-security-review` item. In this file
only the loopback checks in section 2 were repeated. The review of the
IPv6 link-local and tailnet paths was **not** emulated. **No result of
this review itself is from a board**; later board results are marked below.

What a client can reach, from the code (`web.rs:38-78`, recorded) and the
loopback runs (re-run, section 2):

| Path | Access |
| --- | --- |
| `/`, `/api/state` | 403 from loopback; served to hotspot and LAN clients (the setup page) |
| `/mcp` | No key for hotspot and tailnet clients (`Client != Other` returns before the key check); Bearer `mcp_key` for everyone else |
| `/shot.jpg` | Same key rule as `/mcp`: no key from hotspot and tailnet; everyone else needs Bearer, or `?key=` in the URL (only this path takes `?key=`). The query is redacted in logs (`web::redact_uri`; log finding closed, `a443c7c`) |
| `/debug.jpg`, `/screen.jpg` | Same key rule; Bearer only for everyone else (any path ending `.jpg`) |
| setup JSON actions | POST from hotspot or LAN clients |

(Table corrected by item `tip-security-doc`. **Code reading** of
`src/web.rs` `gate()`: `classify` gives Hotspot, Tailnet or Other; for
Hotspot and Tailnet `next.run` is called before any key check, and only
`Other` clients reach the `/mcp` / `*.jpg` Bearer test. The previous
table said Bearer for everyone; that was wrong. `src/main.rs` was read
for the routes only.)

The `mcp_key` is generated on first start and stored in
`<state-dir>/config.json`.

Findings recorded from the review (full text, severities and the
detailed evidence are in the item's report and are **not recorded**
here; labels are the report's own):

- F1: the hotspot is WPA2 with a public default password (open only if
  the password file is empty). It carries the PSK, the auth key and the
  access key in cleartext on that link. An evil twin can read them.
- F2: **closed** at `44bdfcb`. `/api/state` leaves `mcp_key` (and the
  PSK and auth-key fields) out for hotspot clients; `web::redact_for` is
  the one place that decides this. Tests: `api_state_hotspot_has_no_key_psk_or_auth_key`,
  `api_state_hotspot_other_clients_get_no_key_either`,
  `api_state_hotspot_tailnet_peer_keeps_the_key`,
  `api_state_hotspot_handler_omits_the_key`. The Tailscale login link
  (`auth_url`) is still shown to hotspot clients by design.
- F3: **closed** at `a443c7c`, except the `Host` allow-list (see below).
  The `web::harden` middleware requires `Content-Type: application/json`
  or `X-Tailvision: 1` on POSTs to `/api/*`, so a web page on the LAN
  cannot fire the body-less actions cross-site. Every response carries
  `X-Frame-Options: DENY`, `Content-Security-Policy: frame-ancestors 'none'`
  and `Referrer-Policy: no-referrer`. Tests: `harden_rejects_bodyless_posts_without_json_or_marker`,
  `harden_lets_json_or_marked_posts_through`, `harden_headers_on_every_response`,
  `harden_keeps_a_handlers_own_headers`, `harden_wired_and_no_host_allow_list`.
  The `Host` allow-list part was first declined (clients reach the unit
  under many names) and is now **closed** at `baa37dd`, see the next
  entry.
- F2, F3 (`Host` allow-list, headers, body-less POSTs) and F7: **fixed in
  `src/web.rs` at `baa37dd`** (gate in `web::require_key`; `src/main.rs`
  is untouched, so the middleware handoff to plan #712 is no longer
  needed). A `Host` that is not the unit's (hostname, `hostname.local`,
  the tailnet DNS name and its short label, localhost, loopback,
  10.42.0.1, local interface addresses, the Tailscale and Wi-Fi IPs) gets
  421 before the key check, `/mcp` included; a missing `Host` is allowed.
  `/api/state` leaves `key` out for hotspot clients and adds `key_set`.
  The gate adds `X-Frame-Options: DENY`, CSP `frame-ancestors 'none'` and
  `Referrer-Policy: no-referrer`; non-GET `/api/*` needs
  `application/json` or `X-Tailvision: 1`. F7: hostname, Wi-Fi status,
  saved networks, Tailscale status and the camera line are probed at
  most once per 3 s. Tests are in `src/web.rs`, `tests/http_surface.rs`
  and `tests/setup_page.rs`. Names not on the list are now refused
  (for example a LAN DNS name such as `unit.lan`), and a tab left open on
  an old `oldname.local` gets 421 after a hostname change.
  **Board (tailvision-01, over the tailnet, real wlan0 and tailscale
  interfaces, ssh only):** the item "board-web" reported that, with a
  foreign `Host` (`evil.example`), `/mcp`, `/shot.jpg` and `/api/state`
  give 421 with the three headers; that the hostname, `hostname.local`,
  the `*.example.invalid` name (with and without trailing dot) and the 100.x IP
  pass; that `/api/state` from the tailnet still carries `key`; and that
  setup POSTs from the page still work. The item "board01-accept" (plan
  #486) repeated the check on tailvision-01 over the tailnet, by its
  100.x IP, because the name `tailvision-01` does not resolve for HTTP
  from the task machines (ssh by name works). With
  `-H 'Host: evil.example'`, `/mcp`, `/shot.jpg` and `/api/state` were
  rejected (421 per board-web); without the foreign `Host` they answered
  normally. The unit was left in its start state and no `*.orig` needed
  restoring. Only the status results above are recorded here; the full curl
  transcripts are **not recorded**. **Not run:** hotspot-side behaviour (no `key` for
  hotspot clients, captive-portal redirect), which cannot be reached from
  the tailnet; any real browser.
- `/shot.jpg?key=` in logs: **closed** at `a443c7c`. Anything that logs
  a request URI goes through `web::redact_uri`, which redacts `?key=`.
  Test: `shot_key_not_logged`.
- **Host tests** cover all of the above (the body-less POST rule, the
  headers, `?key=` redaction, the F7 cache, `key` withheld from hotspot
  clients). **On a board** (tailvision-01, over the tailnet) only the
  `Host` allow-list and `key` still present for tailnet clients were
  checked. **Not run:** hotspot-side behaviour (no `key` for 10.42.0.x
  hotspot clients, the hotspot-address `Host` entry, captive-portal
  redirect), which cannot be checked from the tailnet; any real browser;
  the Raspberry Pi Zero boards.
- F7: **closed** at `baa37dd` (see above).
- AIC8800 boot-log flood (LicheeRV Nano): `grep -c AICWFDBG
  /var/log/messages` on tailvision-01 was 784 at first and 10 after one
  reboot with `aic8800_fdrv` loaded at `aicwf_dbg_level=1` (S24, S26 and
  S96 no longer write 3). The 10 lines left come from `aic8800_bsp` and
  the Bluetooth patch load, which the fdrv parameter does not control.
  History in `docs/lichee-unit-compare.md`.
- The MCP endpoint had an unbounded tool-schema cache
  (RUSTSEC-2026-0461, rmcp 3.5.0): **closed** by `7a9f278` (rmcp 3.9.0,
  fixed in >=3.6.0); the re-run at `df27f50` (2026-12-20) confirms
  `cargo audit` no longer reports it.
- `--usb-console`: the console on the USB cable needs an account with a
  password. The review raised the `ttyGS0` handler (it should end in
  `login`) and the image side of it. See Handoffs.
- F1, F4 and F5 meet in the `require_key` / `classify` gate. F3 was
  made inside `web::require_key` (`baa37dd`); plans #712 and #714 should
  agree who makes any further change there.

### `/mcp` re-review at the tip with rmcp 3.9.0

Item `mcp-rmcp39-review`, tip `f0b8b6e` (contains `7a9f278`, rmcp 3.9.0).
Method: **code reading** of `src/web.rs` and `src/main.rs` plus the
rmcp 3.9.0 server source, and **host emulation**: a debug build on
loopback with curl (not the release binary, and not a board). Paths
covered: the `require_key` / `gate` / `classify` / `host_verdict` chain in
`web.rs`, the `/mcp` route mounting and the Streamable HTTP service in
`main.rs`, and the key check for `/mcp`, `/shot.jpg` and `/debug.jpg`.
Not done: the Hotspot and Tailnet classification paths (they need a
network namespace with the hotspot subnet, or tailscaled) and any real
browser test.

Advisories (**host tool run**, DB text from `rustsec/advisory-db` HEAD):

- RUSTSEC-2026-0461 (unbounded tool schema cache, Streamable HTTP
  server): fixed in rmcp >=3.6.0, **applies** to `/mcp`; **closed** at
  3.9.0.
- RUSTSEC-2026-0457 (OAuth client SSRF filter) and RUSTSEC-2026-0462
  (HTTP client buffering): fixed in >=3.7.0 and >=3.9.0; the client code
  is **not compiled in**; **closed**.

Findings 1-4 (the item's report has the full text; only the points
handed to the owning plans are recorded here):

1. Medium: `/mcp`, `/shot.jpg` and `/debug.jpg` need no key from hotspot
   and tailnet clients; the key is only enforced for other clients. This
   is documented as intended in `web.rs`, so it is rated Medium, not
   High; the planner may raise it. It needs a design decision (key on the
   hotspot or not) from **plan #714**.
2. Handed to **plan #712 or #714**, who must agree on where the change
   goes (the gate is in `web.rs`, the route mounting in `main.rs`).
3. Handed to **plan #712** (`src/main.rs`).
4. Handed to **plan #714** (`src/web.rs`).

The report's per-finding text for 2-4 was not available to this item;
only the routing is recorded. The loopback curl table is **host
emulation**. **Nothing in this review ran on a board.**

### Setup page (client side)

Method: static read of `src/setup.html` plus jsdom emulation (Node 22).
**This review ran nothing on a board or in a real browser.** This review did not
start from the net-security-review's conclusions.

Status of the earlier findings: the client-side points F4 and F5 (rendering
SSIDs, hostnames and state; handling of the key and PSK fields) are
**fixed** by two merged setup-page commits. `1b93433` is plan #479's and
touches only `src/setup.html`. `255930d` is **plan #725's** commit (its
message: "Three client-side fixes from the plan #725 setup-page review"); it
changed `src/setup.html` and `tests/setup_page.rs`, so it is not one of this
plan's commits:

- `255930d` (plan #725, not #479): the Tailscale login link is built by `authLink()`, which
  parses `auth_url` with `new URL()` and makes an `<a>` only for
  `https:` (anything else shows plain text); `#psk` and `#authkey` use
  `autocomplete="new-password"`; `#psk` is cleared after
  `/api/wifi/join` succeeds.
- `1b93433` (plan #479): untrusted values (SSIDs, hostname, Tailscale and
  provisioning state) no longer go through `innerHTML`: `el()`/`fill()`
  add text nodes; the forget buttons keep the SSID in a closure, not a
  `data-` attribute; the scan list is compared by a JS signature, not
  HTML in `data-html`; the camera links drop `?key=`. The JSON request
  shapes are unchanged.

jsdom emulation (Node 22.12.0) of the fixed page: 20/20 checks pass. The
old page failed 4, all about the key and attribute storage. No live XSS
was found before or after. This is jsdom emulation, **not a real browser
and not a board**. The harness is not kept.

Still open and **handed off to plan #714** (`web.rs`, not fixable from
the page):

- F2: **closed** (`44bdfcb`): `/api/state` no longer sends `key` to
  hotspot clients. F1 (public hotspot password, cleartext link) stays open.
- F3: **closed** (`a443c7c`, `baa37dd`): `X-Frame-Options`,
  `frame-ancestors` and `Referrer-Policy` are set; the `Host` allow-list
  is in `web::require_key` since `baa37dd`. The script-hash CSP
  (`script-src`) is **closed** (`6415452`, `setup_page_csp`,
  `csp_with_script_hashes` in `web.rs`); it works because the page sets no
  `on*` attributes. Host tests only.
- `/shot.jpg?key=` in logs: **closed** (`a443c7c`).
- The stale toast in `web.rs` ("the browser will ask for it now"): **closed**
  (`6bcfc9f`).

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

Binary size (re-run at the tip, release, `Cargo.toml` profile as
committed):

| Build | Bytes | MiB |
| --- | --- | --- |
| riscv64gc-unknown-linux-musl | 6,805,392 | 6.49 |
| arm-unknown-linux-musleabihf | 7,233,944 | 6.90 |

(Tip after the rmcp 3.9.0 bump, `7a9f278`; item `tip-qemu-size-recheck`.
A rebuild at `575e900` for the ISA check gave 6,805,504 bytes for
riscv64, a 112-byte difference from later commits.)

Startup RSS (re-run at the tip: one sample at 5 s after start, idle,
loopback bind, `--no-hotspot`, the qemu process; host emulation):

| Build | VmRSS | VmHWM | VmSize |
| --- | --- | --- | --- |
| riscv64 | 14.7 MB | 14.7 MB | about 0.77 GB (barely changed) |
| arm | 15.9 MB | 15.9 MB | about 4.9 GB (barely changed) |

Recorded (earlier items, other machines): about 14.5 MB for riscv64
(item `qemu-smoke`), and about 17.5 MB with VSZ about 0.8 GB under proot
(item `qemu-fake-model-retry`). The figures agree within a few MB.

Against RAM (board figures are the vendor's published numbers, not
measured here): the LicheeRV Nano has 256 MB; the Pi Zero has 512 MB.
Both startup figures (upper bounds, qemu process RSS) are under 7% of the smaller one (15.9 of 256 MB is 6.2%). Binary and idle
RSS look comfortable. That is **not** a statement about load.

Did not run (here; RSS under load is now measured on tailvision-02, see
Handoffs): RSS while capturing, encoding JPEG, serving MCP or the setup
page; RSS on a board; the LicheeRV's reserved ION/camera memory (not
found, so the free RAM for userland is **not recorded**). The arm VSZ
is a qemu mapping figure and means little.

## Handoffs

Faults found in files owned by other plans. Line numbers were not kept in
the reports given to this item, so only the file is given. A failing-test
sketch follows each.

- **Plan #712** (`Cargo.toml`, `src/main.rs`): **closed** by `7a9f278`
  (rmcp 3.5.0 -> 3.9.0). The three rmcp advisories RUSTSEC-2026-0461
  (unbounded tool schema cache in the Streamable HTTP server, applies to
  `/mcp`), -0457 and -0462 (client side) no longer appear: `cargo audit`
  exits 0 with no vulnerability reported and `cargo deny check
  advisories` reports `advisories ok` at the tip `df27f50` (re-run
  2026-12-20; DB 1,663 advisories, dated 2026-12-19). rmcp 3.9.0 is at
  or above every
  fix version (0461 >=3.6.0, 0457 >=3.7.0, 0462 >=3.9.0). The
  failing-test sketch (`cargo audit` and `cargo deny check advisories`
  exit 0 on `Cargo.lock`) now passes.
- **`/mcp` re-review findings (rmcp 3.9.0, section 4):** finding 1 to
  **plan #714** (needs a design decision: key on the hotspot or not;
  `/mcp`, `/shot.jpg`, `/debug.jpg` are keyless for hotspot and tailnet
  clients today); finding 2 to **#712 or #714** (they agree on the
  place); finding 3 to **#712**; finding 4 to **#714**. The rmcp
  advisories themselves are closed.
- **Gate (section 3):** optional byte-layout test in `src/gadget.rs`
  (#714) and a slimmer `tests/pi_touch_hid.rs` test plus the `board.rs`
  trailing-newline fix (#718). No failing gate.
- **No action possible now:** unmaintained `chrono`, `paste`,
  `ttf-parser` (warnings only; no upstream fix).
- **Plan #714** (`web.rs`, `netmgr*`, `capture.rs`, `deploy/lichee/**`,
  `deploy/install-lichee.sh`):
  - F2: **closed** (`44bdfcb`; tests `api_state_hotspot*`): the key is
    withheld from hotspot clients. F1 (cleartext over the hotspot,
    public password) is **still open**.
  - F3: **closed** (`a443c7c`; tests `harden_*`): POSTs to `/api/*`
    need `application/json` or `X-Tailvision: 1`;
    `X-Frame-Options: DENY`, CSP `frame-ancestors 'none'` and
    `Referrer-Policy: no-referrer` on every response.
    **Update:** the `Host` allow-list is **closed** at `baa37dd`, in
    `web::require_key` (421 on a foreign `Host`, `/mcp` included).
    `disable_allowed_hosts` stays in the test router only.
  - F7: **closed** (`baa37dd`): `api_state` probes are cached for 3 s.
  - Board: confirmed on tailvision-01 over the tailnet by board-web (see
    section 4); hotspot side **not run**.
  - Also: F4, F6 (`install-lichee.sh`), F8 (`capture.rs`), F11, F12.
  - `/shot.jpg?key=` can leak the key into logs: **closed** (`a443c7c`;
    test `shot_key_not_logged`, `web::redact_uri`).
  - Nits: trailing-dot `DNSName` in `urls.tailnet` and the stale toast:
    both **closed** (`6bcfc9f`). Script-hash CSP: **closed** (`6415452`).
- **Plan #712** (`main.rs`, `screen*`): F2 (`main.rs`), F5, F8
  (`main.rs`, `screen.rs`), F9. The F3 header/`Host` middleware is **no
  longer needed from this plan**: it lives in `web::require_key`
  (`baa37dd`).
- **Plan #718** (`board.rs`, `build-image.sh`, `tailscale.rs`,
  `config.rs`): F2 (`build-image.sh`), F7 (NOPASSWD), F13. Suggestion:
  let an env var such as `TAILVISION_DT_MODEL` or a `--board` flag
  override the model path in `board.rs`, so CI can fake a LicheeRV
  without a namespace. Test: set it to `"LicheeRV Nano"` and assert
  `current() == Board::LicheeRvNano`. Optional: filter `AuthURL` to
  `https://` in `tailscale.rs`.
- **Plan #724** (`deploy/build-image-lichee.sh`, `tests/image_lichee_*.rs`):
  F2. Add an image test that the `ttyGS0` handler ends in `login`:
  **closed** (`d52782a`, `tests/image_lichee_ttygs0.rs`). It is a host test
  of the repository's handler and the image/install scripts. What the
  unit's console actually showed is under Open items (tailvision-02).
- **Plan #714 / #718** (observation, not a fault): the startup log does
  not name the detected board. A `board = LicheeRvNano` line would make
  fake-model checks direct. Done: the line is logged on tailvision-01
  (`docs/tailvision-01-check.md` §2).
- **Plan #722** (`README*.md`) and **plan #714** (`lichee/README.md`): a
  GPL aggregation note for the imx708 register data belongs in one of
  them. If licences are quoted, `jpeg-encoder` needs IJG attribution.
  Done 2026-12-15 (plan #507): `docs/licensing.md` and
  `THIRD-PARTY-NOTICES.md`.
- **Plan #723**: nothing found.

### Provenance of this plan's changes

Plan #479's commits in `e469f9da131a..HEAD`, each touching only
`docs/host-audit.md`, `Cargo.lock` or `src/setup.html`:

- `51c9a30`, `94546ac`, `a699974`, `63b1736`, `b01f253`, `e7e1d0e`:
  `docs/host-audit.md` only.
- `9d72320`: `Cargo.lock` only (patch-level `serde_json`/`tokio` and
  yanked-crate updates).
- `1b93433`: `src/setup.html` only.
- This provenance correction: `docs/host-audit.md` only.

Not this plan's, although they touch the same files in the range:

- `255930d`: plan #725 (`src/setup.html` + `tests/setup_page.rs`).
- `7a9f278`: rmcp bump (`Cargo.toml` + `Cargo.lock`), the plan #712 handoff.
- `44bdfcb`, `baa37dd`, `6415452`: plan #714 web/setup fixes (also touch
  `src/web.rs`, tests, `Cargo.toml`).
- `7a6dabc`, `c16c228`: plan #714's doc notes for those fixes
  (`docs/host-audit.md` only).
- `d3179eb` (plan #507, also `docs/licensing.md`), `ebcbc26` (fuzzing note),
  `86da432` (`file_serve`, also `Cargo.lock`, `Cargo.toml`, `src/*.rs`),
  `103ea11`, `63ac773` (RSS under load, tailvision-02): another plan.

Re-derive with:
`git log --format='%h %s' --stat e469f9da131a..HEAD -- docs/host-audit.md Cargo.lock src/setup.html`
and read each commit message and `git show --stat` for its plan.

`7a9f278` (rmcp 3.5.0 -> 3.9.0, `Cargo.toml` + `Cargo.lock`) is **not**
this plan's commit. It is the work of the rmcp handoff to plan #712 above.
`Cargo.lock` at the tip pins rmcp 3.9.0, which is at or above every fix
version listed for RUSTSEC-2026-0461, -0457 and -0462. **Confirmed by a
fresh run on 2026-12-20:** at the tip `df27f50` (`Cargo.lock` unchanged
since `c24e56c`), `cargo audit` 0.23.0 exits 0 with no vulnerability
reported (DB 1,663 advisories dated 2026-12-19) and `cargo deny check
advisories` 0.22.3 reports `advisories ok`. All three
rmcp advisories are closed by `7a9f278`; the handoff is closed.

Plan #479 ran nothing on a board. The qemu results in this file are
emulation; the board results above for F2/F3/F7 and AIC8800 (tailvision-01,
tailnet) and the tailvision-02 checks come from later plans. The hotspot
side is not run.

## Open items

Nothing is left that this plan can fix in the lock file or the setup page:
the lock bump is `9d72320` and the page fix is `1b93433`. (`255930d` is
plan #725's page fix, not this plan's.)

For the planner, not this plan:

- ~~rmcp >= 3.9.0 (RUSTSEC-2026-0461, -0457, -0462)~~ **closed** by
  `7a9f278` (rmcp 3.9.0), confirmed by the re-run at `df27f50`
  (2026-12-20): `cargo audit` exits 0, `cargo deny check advisories` ok.
  See Handoffs, plan #712.
- `/mcp` findings 1-4 (section 4) and the optional gate-robustness
  tests (section 3) are open handoffs to #714, #712 and #718. They are
  not rmcp advisories; those are all closed.
- Plan #714 items: none still open. The stale toast and the trailing-dot
  `urls.tailnet` nit are **closed** (`6bcfc9f`), the script-hash CSP is
  **closed** (`6415452`). F2, F3, F7 and `?key=` in logs are closed (`44bdfcb`, `a443c7c`,
  `baa37dd`). Host tests, plus the tailnet check on tailvision-01 for
  `baa37dd`; hotspot behaviour **not run**.
- Optional guard in an unowned test: `tests/setup_page.rs` could assert
  that `src/setup.html` contains no `.innerHTML =`, `insertAdjacentHTML`
  or `?key=`.
- A real board check of everything above: **done on tailvision-02** (a
  LicheeRV Nano W, 128 MB; over ssh and its console adapter; details in
  `usb-console-check.md`, `7710fcd`). These are board results.
  - ISA on the C906: **confirmed**. `/proc/cpuinfo` says
    `isa : rv64imafdvcsu`. The `v` is the C906's XTheadVector 0.7.1, not
    RVV 1.0. The installed binary and the host build both have
    `Tag_RISCV_arch` rv64gc (plus zicsr, zifencei and the implied z
    subsets), no `v`, no `zb*`, no XThead encodings. 0 SIGILL hits in the
    logs.
  - LicheeRV detection: **confirmed**. The device-tree model is
    `LicheeRv Nano` (mixed case), `compatible` is `cvitek,cv181x`.
    `board.rs` lowercases it and matches `licheerv nano`. Caveat: the
    installed `/usr/bin/tailvision` (Dec 15 build) has no `board = `
    string, so a `board = LicheeRvNano` log line is **not confirmed**; it
    needs a newer binary installed and restarted.
    **Confirmed on tailvision-01** (2026-12-26, main `ff36125` installed and
    restarted): `/var/log/messages` has `board = LicheeRvNano (model
    "LicheeRv Nano", from device tree)`. PASS in
    `docs/tailvision-01-check.md` §2.
  - USB console: **confirmed**. `/dev/ttyGS0` showed BusyBox getty's
    `tailvision-02 login:` prompt, with no root shell. The unit's
    `/etc/ttyGS0_handler.sh` runs `login` without `exec`, so it is the
    version before `d52782a`. The repository handler is not on that unit
    until a new image or install. The console of the new handler was
    **not run** on a board.
    **Run on tailvision-01** (2026-12-26): its `/etc/ttyGS0_handler.sh` is
    byte-identical to `deploy/lichee/ttyGS0_handler.sh` (`exec /bin/login`).
    Through `tailvision-01-console`: a `login:` prompt, `Password:`, and no
    shell prompt; no password was typed. PASS in
    `docs/tailvision-01-check.md` §3-4.
  - Not run: the hotspot side, the Raspberry Pi Zero boards, any real
    browser, any password login on the console.
- ~~RSS under load~~ **closed** (2026-12), measured on tailvision-02, a
  LicheeRV Nano W with 128 MB. Load: heavy capture load, repeated
  `/shot.jpg` and MCP screenshot requests. Peak tailvision VmRSS was about 19 MiB and
  MemAvailable never went below about 33 MiB. No code change is needed.
  **Not measured:** the Raspberry Pi Zero boards. Figures are the rounded ones from the item
  `rss-under-load` handoff; its raw samples are not in this repository.
