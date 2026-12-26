# tailvision-01 install of current main, board log line, ttyGS0 console

Date: 2026-12-26, 13:05–13:15 UTC. Unit: tailvision-01 (LicheeRV Nano W, SG2002).
Commit: `ff36125366b22241dcfee3f5237bf0db61918c77e` (main tip when the item started).
Build: `cargo build --release --target riscv64gc-unknown-linux-musl` (rust-lld, 2m56s).
Not rebooted or power-cycled. tailvision-02 untouched. No password typed on the console.

## Binary

| File | md5 |
|---|---|
| unit `/usr/bin/tailvision` before | `c3998036f12f11ec8f3f20c7742059ea` |
| built binary = unit `/usr/bin/tailvision` after | `c954e132fc7b241dcfb70080d6f8b5c9` (5883616 B) |
| `/usr/bin/tailvision.orig` (already present, kept, not overwritten; Jan 1 1970 mtime) | `9c9afa0a88e71cf17d54ac9cd89e4d4e` |

`.orig` already existed, so it was kept as it is. It is therefore **not** the binary that ran just before
this install (that was `c3998036…`, which was not saved under a new name; the unit also holds other older
`tailvision.pre-*` copies, e.g. `.pre-tip` from Dec 25). Rolling back to `.orig` goes back a long way.
Install: `scp` to `/usr/bin/tailvision.new`, `chmod 755`, `mv` over `/usr/bin/tailvision`, md5 checked,
`/etc/init.d/S96tailvision restart`.

## 1. Install and restart

**PASS.** tailvision came back as pid 3499 (+ `logger`), S96tailvision loop alive, USB gadget and
usb0 (10.42.1.1/24) up again in the log at 13:13:54. `/etc/init.d/S96tailvision` was not changed.
- MCP `http://tailvision-01/mcp`: `take_screenshot raw=true` through the unit's MCP server answered
  (`raw 2304x1296 CSI? frame, 2067991 bytes JPEG`) after the restart.
- `/shot.jpg`: **from the unit itself `wget http://127.0.0.1/shot.jpg` answers `401 Unauthorized`**
  (same as in lichee-main-check.md), and the host name does not resolve on the task machine, so a
  plain unauthenticated GET of /shot.jpg was not possible. The 401 shows the HTTP server is up;
  the JPEG frame came through the MCP take_screenshot (the same capture path). Verdict: PASS for
  the MCP path, `/shot.jpg` JPEG body **not fetched directly** (needs credentials).

## 2. Board log line

**PASS.** `/var/log/messages` after the restart:

```
Dec 26 13:13:53 tailvision-01 user.notice tailvision: 2026-12-26T13:13:53.516276Z  INFO tailvision::board: board = LicheeRvNano (model "LicheeRv Nano", from device tree)
```

(The two earlier starts, 10:34:21 and 1970-01-01 00:00:09, logged the same line.)

## 3. ttyGS0_handler.sh

**PASS (already in place).** `/etc/ttyGS0_handler.sh` on the unit was already byte-identical to
`deploy/lichee/ttyGS0_handler.sh` of this tree (md5 `006bf39c29dfde01618aa9d723af33ca`, mode 0755
root:root, mtime Dec 22 12:44), ending in `exec /bin/login -- "$1"`. So nothing was copied.
The old copy `/etc/ttyGS0_handler.sh.orig` (63 B, md5 `26833de1224f890463279d2d5df7ac94`) is
still there. `/etc/inittab` has the `acm::respawn:… getty -L ttyGS0 0 vt100 -l /etc/ttyGS0_handler.sh`
line, `/boot/usb-console` exists, and the log says
`tailvision::gadget: USB console on /dev/ttyGS0 (login from inittab)`.
The unit starts tailvision with no arguments on the command line (`/proc/<pid>/cmdline` is
`/usr/bin/tailvision`); the USB console is switched on by `/boot/usb-console`, as in the image.

## 4. Console login prompt, no shell

**PASS.** Through `tailvision-01-console` (adapter, 115200 8N1): one Enter, then the user name
`root` only (to see that the handler reaches login), then Ctrl-C. No password was typed.

```
> \r
\r\r\nWelcome to Linux\r\n\rtailvision-01 login: 
> root\r
root\r\nPassword: 
> ^C
\r\nLogin incorrect\r\ntailvision-01 login: 
```

No `#`/`$` prompt appeared at any point; after Ctrl-C a fresh `login:` came back. The gadget did not
need a re-spawn (getty pid 448 was already running on ttyGS0); `ps` showed `getty -L ttyGS0` and,
while at the password prompt, `/bin/login -- --`.

Observation (not acted on): `ps` showed `login -- --` after the aborted session, i.e. `$1` was `--` for
the second spawn. It still ended at login, not a shell.

## Not run

- Touch and keyboard (the adapter is the device on the USB port).
- A login with a password (root's password is not in the farm).
- An unauthenticated `/shot.jpg` JPEG download (401 from the unit; host name not resolvable here).
- Rolling back: not needed, nothing failed. The old running binary (`c3998036…`) was not saved as
  a separate file.

## Outside-client hotspot check

NOT RUN yet (next item).
