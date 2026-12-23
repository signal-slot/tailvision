<!-- SPDX-License-Identifier: MIT -->
# native-test-run

`run.sh` runs every libtest executable in a directory twice (once with
`--test-threads=1`, once with default threads) and prints a markdown table
per mode, totals and two `VERDICT` lines. POSIX sh; works under BusyBox ash
(no bash, GNU `time` optional). It only writes to the output and scratch
directories.

## Host build and copy

```sh
# on the host: build, do not run (rust-lld, no cross GCC)
cargo test --no-run --release --target riscv64gc-unknown-linux-musl
cargo test --no-run --release --target arm-unknown-linux-musleabihf

# list the executables (cargo names them <name>-<hash>)
cargo test --no-run --release --target <target> --message-format json |
    grep -o '"executable":"[^"]*"' | cut -d'"' -f4 | sort -u > list

# copy to a scratch directory on the board; install nothing
ssh root@<board> mkdir -p /root/ntr/exes
scp $(cat list) root@<board>:/root/ntr/exes/
scp tools/native-test-run/run.sh root@<board>:/root/ntr/
```

Keep `run.sh` outside the executable directory: it would be run as a test.

## Usage

```sh
sh run.sh [-s NAMES] [-t SECS] [-w SCRATCH] EXEDIR OUTDIR
```

- `-s NAMES` comma-separated skip list, e.g. `-s lichee_init`. Names match
  with or without the `-<hash>` suffix.
- `-t SECS` per-run timeout (needs `timeout` when `time -v` is used,
  otherwise the poll loop enforces it). A timed-out run has rc 124.
- `-w DIR` scratch directory (default `OUTDIR/scratch`).

Each run gets a fresh `TMPDIR` and working directory under the scratch
directory, removed after the run. Output goes to stdout (the report) and
`OUTDIR/logs/<exe>.<t1|def>.log` (full test output). Progress goes to
stderr: `sh run.sh ... > report.md`.

## What is recorded

Per executable and mode: passed/failed/ignored (summed over its
`test result:` lines), exit code, wall time (from `/proc/uptime`), peak RSS,
the number of entries left in its `TMPDIR` (leaks) and the names of the
failed tests. Peak RSS uses `/usr/bin/time -v` when it works, else polls
`/proc/<pid>/status` VmHWM every 0.1 s (1 s without fractional `sleep`);
a very short run can then under-report. The method is printed in the report.
`NATIVE_TEST_RUN_NO_TIME=1` forces polling.

An executable that prints no `test result:` line (crash, timeout, a binary
that is not a test harness) shows status `NORESULT`/`TIMEOUT` and counts as
1 failed.

```
VERDICT threads=1 passed=N failed=N ignored=N leaks=N
VERDICT threads=default passed=N failed=N ignored=N leaks=N
```

Remember that the test executables may start real services or touch device
files (e.g. LEDs); skip those that must not run on a given board.
