# ttyGS0 hand-over check (F5)

Finding F5: with `/boot/usb-console` moved aside, a getty (or a login it
handed to `/etc/ttyGS0_handler.sh`) could still read `ttyGS0` while tailvision
serves its setup console on it, splitting typed bytes between the two.

## Change

`deploy/lichee/ttyGS0_wait.sh` stays a single `while` line:
`tests/image_lichee_console.rs` (held by #604, not editable) asserts that it is
the script's only command, so the hand-over could not go there. It is in
`deploy/lichee/S96tailvision` instead: before every tailvision run, when
`/boot/usb-console` is absent and `/dev/ttyGS0` exists, every process whose
stdin is the tty gets TERM and, if its stdin is still the tty a second later,
KILL. The scan is one `ls -l /proc/[0-9]*/fd/0` (no fork per process) and
returns at once without the tty. The loop re-checks the stop file after the
hand-over, before launching tailvision.

## Run

- `cargo test --test lichee_init`: 12 runs in a row, 26 of 26 passing each
  (including the two new hand-over tests and the `stubs_ignore_a_foreign_*`
  tests the first attempt made flaky).

## Not run

- The board check on tailvision-01 (getty on TCP 35934, `fuser` on ttyGS0 with
  the marker moved aside, restore, ssh and `/mcp`): not run in this session;
  no board access was used. It remains to be done.
- The Pi path: no Pi Zero on the farm.
