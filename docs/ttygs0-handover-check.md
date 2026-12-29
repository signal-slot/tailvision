# ttyGS0 hand-over check (F5), board run

Date: 2026-12-29. Unit: tailvision-01 (LicheeRV Nano W, console adapter
tailvision-01-console on TCP 35934). Commit under test: 3a7bf31 (`lichee:
S96tailvision ends whatever reads ttyGS0 once /boot/usb-console is gone`).

Note: on this commit the hand-over lives in `deploy/lichee/S96tailvision`
(`hand_over_usb_console`, run before every tailvision start), not in
`ttyGS0_wait.sh`, which is still the single `while` line (md5 2107f0d6..., the
same as the file already on the board). So the file installed for the test was
`S96tailvision`; `/etc/ttyGS0_wait.sh` and the inittab line were not changed.

## Start state (ssh)

- `/boot/usb-console` present (0 bytes); inittab:
  `acm::respawn:/bin/sh -c "/etc/ttyGS0_wait.sh; exec /sbin/getty -L ttyGS0 0 vt100 -l /etc/ttyGS0_handler.sh"`
- getty pid 3243 had ttyGS0 as fd 0; tailvision (pid 3450) held no ttyGS0 fd;
  S96tailvision loop running. `/etc/default/tailvision` absent.
- Originals kept in `/root/ttygs0-check/` (outside /etc/init.d):
  `S96tailvision.orig` (md5 f00207a3..., = main before 3a7bf31),
  `ttyGS0_wait.sh.orig`, later also the moved `usb-console`.

## Step 3: login with the marker present

Only a CR was sent on the console; the reply was
`\r\nWelcome to Linux\r\n\rtailvision-01 login:`. Nothing else typed.

**Step 3: PASS**

## Step 4: marker moved aside

`cp S96tailvision.new /etc/init.d/S96tailvision; mv /boot/usb-console
/root/ttygs0-check/; /etc/init.d/S96tailvision restart`, then 8 s later:

- `ls -l /proc/[0-9]*/fd/0 | grep ttyGS0` before the restart: `/proc/3243/fd/0`
  (the getty). After: none.
- `fuser /dev/ttyGS0` -> `4031` (= `/usr/bin/tailvision`, fds 12 and 13 on
  ttyGS0). No getty process; init had respawned the acm line and
  `ttyGS0_wait.sh` (pid 4028) waits without any ttyGS0 fd.
- Console: sent `{"cmd":"status"}` (read-only). Reply, complete and in one
  piece: `{"ok":true,"state":{"hostname":"tailvision-01",...,"wifi":{"hotspot":false,
  "ip":"192.168.1.132","ssid":"ORBI47","state":"connected"}}}`. No login or
  shell text interleaved. No join/rename/login/logout, no passwords.

**Step 4 (only tailvision holds ttyGS0): PASS**

## Step 5: restore

- `S96tailvision` restored from `.orig` (md5 f00207a3..., as at the start),
  `/boot/usb-console` moved back, S96tailvision restarted. The waiting
  `ttyGS0_wait.sh` returned by itself within seconds and `exec`ed the getty
  (pid 4027, fd 0 on ttyGS0; `fuser` -> 4027, tailvision pid 583 holds none).
  `/etc/ttyGS0_wait.sh` md5 2107f0d6... unchanged.
- Console after a CR: `Welcome to Linux ... tailvision-01 login:`.
- `ssh root@tailvision-01` answers.
- MCP: `list_formats` through the tailvision-01 MCP server returned the camera
  (`imx708_wide`); a plain POST to `http://127.0.0.1/mcp` on the board answers
  `401 Unauthorized` (the server is up; no token was used). The task machine
  could not resolve `tailvision-01` for curl, so no direct curl from here.
- `/root/ttygs0-check` removed afterwards.

**Step 5 (restore, ssh, mcp): PASS**

## Not run

- The Pi path (Pi Zero, systemd `serial-getty@ttyGS0`): no Pi Zero on the farm.
- A logged-in shell on ttyGS0 being killed by the hand-over: that needs a
  password login, which was not done on purpose (the getty was only at the
  login prompt).
- A reboot with the marker absent; only `S96tailvision restart` was run.
- `{"cmd":"scan"}` and the `help` line were not sent.
- The 'wait up to 3 s before restarting' watcher variant mentioned in the item
  notes does not exist on this commit; the restart alone did the hand-over.
