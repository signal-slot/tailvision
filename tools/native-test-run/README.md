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

## Checkout pack (tests that read the checkout or spawn the binaries)

Many tests read files of the checkout and spawn the server binary, paths baked
in at compile time that do not exist on the board. Ship a pack instead:

```sh
# on the host, from the repository root; build the release binaries first
cargo build --release --bins --target arm-unknown-linux-musleabihf
sh tools/native-test-run/pack.sh arm-unknown-linux-musleabihf
# -> target/native-test-pack-arm-unknown-linux-musleabihf.tar.gz (size is printed)
scp target/native-test-pack-*.tar.gz root@<board>:/root/ntr/pack.tar.gz
```

`pack.sh TRIPLE` (`-b BINDIR` takes the binaries from another directory, `host`
means `target/release`, `-o FILE` names the output) packs the tracked files of
the `PACK_PATHS` list at the top of the script (deploy/, README*.md,
lichee/README.md and lichee/*.sh, tests/fixtures, fuzz/seeds,
THIRD-PARTY-NOTICES.md, src/gadget.rs, src/main.rs, Cargo.toml,
lichee/cvi-still/imx708.regs, src/web.rs, src/netmgr.rs) plus
`bin/tailvision` and `bin/fake_cvi_still`. Add paths to that variable. It fails
if a binary is missing.

Run with `-r`:

```sh
sh run.sh -r /root/ntr/pack.tar.gz exes out > report.md
```

`-r PACK` (a tarball, or a directory laid out the same way) is unpacked to
`SCRATCH/checkout` and these are exported to every test:

| Variable | Value |
| --- | --- |
| `TAILVISION_TEST_ROOT` | `SCRATCH/checkout` (set only with `-r`) |
| `TAILVISION_BIN` | `SCRATCH/checkout/bin/tailvision` (only with `-r`) |
| `TAILVISION_FAKE_CVI_STILL` | `SCRATCH/checkout/bin/fake_cvi_still` (only with `-r`) |
| `TAILVISION_SCREEN_TEST_DIR` | `SCRATCH/screen`, with or without `-r`; kept if the caller already set it |

The report header lists the pack and the variables. Without `-r` only
`TAILVISION_SCREEN_TEST_DIR` is added.

`-r` unpacks a `.tar.gz` with `tar -xzf`. If that tar has no `-z` (BusyBox on
tailvision-01) it falls back to `gzip -dc PACK | tar -xf -`, and a plain `.tar`
still works. The checkout dir is emptied between attempts.

**Warning: the scratch dir (`-w`) must not be on tmpfs.** Put it on the SD card,
not under `/tmp` or `/run`. The recorder refuses a recordings dir in RAM, and a
run with its scratch on tmpfs timed out both unit-test executables
(docs/native-test-run-3.md section 5.1).

**Board runs on BusyBox meet class F and G failures.** These are limits of the
BusyBox environment, not product failures; a Raspberry Pi OS board does not meet
them. The classes are defined in docs/native-test-run-3.md section 6 and
docs/native-test-run-c906.md section 5:

- Class F: BusyBox dispatches on `argv[0]` and `sleep` is an ash builtin, so
  rigs that count processes by cmdline, such as `tests/lichee_init.rs`, miscount
  (docs/native-test-run-c906.md, "Class F").
- Class G: the BusyBox userland lacks GNU options (`tar czf`,
  `cp --reflink=auto`, ...) that tests of host-side build scripts use
  (docs/native-test-run-c906.md, "Class G").

Everything the run writes is under the scratch directory (`-w`, default
`OUTDIR/scratch`), so afterwards `rm -rf` of that directory (and the copied
pack and executables) leaves the board as it was:

```sh
rm -rf /root/ntr
```

## Staged run (checkout files and the server binary)

Copied as above, every test that reads a compile-time host path fails on
the board: `env!("CARGO_MANIFEST_DIR")/...` (deploy and lichee scripts,
README files, unit files, `tests/fixtures`, `fuzz/seeds`),
`CARGO_BIN_EXE_tailvision` / `CARGO_BIN_EXE_fake_cvi_still` and
`CARGO_TARGET_TMPDIR`. `stage.sh` (host) and `run.sh -b` (board) make
those paths resolve inside the scratch directory, without any change to
the tests and without `TAILVISION_BIN` (the S96 init script's variable):

```sh
# on the host, in the checkout; BOARD_SCRATCH is the board's -w directory
sh tools/native-test-run/stage.sh -t riscv64gc-unknown-linux-musl \
    -w /root/ntr/s bundle
scp -r bundle root@<board>:/root/ntr/
# on the board
mkdir -p /root/ntr/s
sh /root/ntr/bundle/run.sh -b /root/ntr/bundle -w /root/ntr/s \
    /root/ntr/bundle/exes /root/ntr/out > report.md
rm -rf /root/ntr   # afterwards: the bundle, scratch and output
```

How it works:

- `stage.sh` runs `cargo test --no-run --release --target TARGET`, copies
  each test executable into `bundle/exes/` and replaces, byte for byte,
  every occurrence of the checkout path (and of the target directory when
  it is outside the checkout) with a path of the **same length** under the
  board scratch dir: `BOARD_SCRATCH/stage-m` padded with `x`, e.g.
  `/home/orion/connected-work/task` becomes `/root/ntr/s/stage-mxxxxxxxxxxxx`.
  Rust string literals carry their length in the code, so the length must
  not change; a scratch path too long for the host path is refused. Any
  string that starts with a root names a path under `BOARD_SCRATCH/`, so
  the screen-test PNGs, `CARGO_TARGET_TMPDIR` and the binary paths all
  move into the scratch dir. The cargo build output is not modified.
  `bundle/stage.patched` lists the number of rewritten strings per
  executable.
- `bundle/stage.tar` holds the tracked files of the checkout (`git
  ls-files`, working-tree contents) and the `[[bin]]` executables
  (`tailvision`, `fake_cvi_still`, ..., rewritten the same way) at
  `target/TARGET/release/`, all under the root name. `bundle/stage.info`
  names the scratch dir it was made for and the roots.
- `run.sh -b BUNDLE` refuses a scratch dir other than the one in
  `stage.info` (compare `cd DIR && pwd`), checks that every tar member lies
  under a root (no `..`), unpacks it into the scratch dir before the first
  run and removes the roots at the end (also on exit, INT, TERM). The
  report gets a `Staged bundle (-b)` line.
- Nothing is written under the board's `/usr`, `/etc` or the host paths;
  the scratch dir itself is left (empty of stage roots) for you to remove.

Needs on the host: `python3`, GNU `tar`, `git`. On the board: `tar -x`
(BusyBox is enough). `stage.tar` is about 42 MB (riscv64) and goes on top
of the executables.

What staging cannot cover: `lichee_s25_patch::script_header_and_git_mode`
runs `git ls-files` in the checkout (the stage has no `.git`); tests that
spawn the server or re-exec themselves need the board's CPU (under
qemu-user without binfmt_misc they fail with `Exec format error`); the
BusyBox `argv[0]` cases stay as they are.

Host rehearsal under qemu-user (no binfmt_misc): build from a copy of the
checkout, run `stage.sh` there, move the copy away so its paths are gone
as on a board, and give `run.sh` an executable directory of wrappers
`exec qemu-riscv64 BUNDLE/exes/<name> "$@"` (same names).

## Usage

```sh
sh run.sh [-b BUNDLE] [-s NAMES] [-S EXE=FILTER]... [-t SECS] [-w SCRATCH] EXEDIR OUTDIR
```

- `-s NAMES` comma-separated skip list, e.g. `-s lichee_init`. Names match
  with or without the `-<hash>` suffix.
- `-S EXE=FILTER` repeatable. Appends libtest `--skip FILTER` to the runs of
  every executable whose name (with hash) starts with `EXE`, e.g.
  `-S web=camera_line -S web=other`. Other executables are unaffected. The
  report gets a `Skip filters (-S)` line when it is used.
- `-t SECS` per-run timeout; a timed-out run has rc 124 and status `TIMEOUT`.
  With `timeout(1)` and `time -v` available the run is wrapped in
  `timeout -s KILL`. Without `timeout` (e.g. a BusyBox build lacking the
  applet) `-t` forces the poll loop, which kills the test process with
  SIGKILL after SECS (checked every 0.1 s, 1 s without fractional `sleep`);
  the method line then reads `poll /proc/PID/status VmHWM`. Only the
  executable itself is killed, not children it started.

SIGINT: tests start with SIGINT at its default. A non-interactive shell
starts a `&` job with SIGINT ignored, the job's children inherit that, and
`set -m` / `trap - INT` cannot undo it (no tty). So the poll loop runs the
test in the foreground and puts only its monitor (RSS sampling, timeout
kill) in the background. This holds as long as `run.sh` itself was not
started with SIGINT ignored (for example from a `nohup` or `&` job);
check `SigIgn` in `/proc/PID/status` if SIGINT tests fail.
- `-w DIR` scratch directory (default `OUTDIR/scratch`).

Each run gets a fresh `TMPDIR` and working directory under the scratch
directory, removed after the run. Output goes to stdout (the report) and
`OUTDIR/logs/<exe>.<t1|def>.log` (full test output). Progress goes to
stderr: `sh run.sh ... > report.md`.

## What is recorded

Per executable and mode: passed/failed/ignored (summed over its
`test result:` lines), exit code, wall time (from `/proc/uptime`), peak RSS,
the number of entries left in its `TMPDIR` (leaks) and the names of the
failed tests. Failed names are read from the libtest `failures:` summary
list, so a test whose own output shares its `test x ... ` line is still
named (with `... FAILED` lines as a fallback). Peak RSS uses
`/usr/bin/time -v` when it works, else polls
`/proc/<pid>/status` VmHWM every 0.1 s (1 s without fractional `sleep`);
a very short run can then under-report. The method is printed in the report.
`NATIVE_TEST_RUN_NO_TIME=1` forces polling. A shell starts `cmd &` with
SIGINT ignored and the test would inherit that (tests whose fake programs
`trap ... INT` then fail), so the poll path launches the test through a
launcher that resets SIGINT and execs in place, keeping `$!` the test's own
pid. Probe order: GNU `env --default-signal=INT`, `python3`, `perl`; the
method line names the one used, or carries a WARNING when none exists (the
test then runs with SIGINT ignored). The `time -v`/`timeout` path is
unchanged. BusyBox `time -v` reports
ru_maxrss (already kB) times the page size in kB, 4 times too high on 4 KiB
pages; `run.sh` detects BusyBox (`time --help` mentions it) and divides by
pagesize/1024, and the method line says `/ 4 (BusyBox ...)`.
`NATIVE_TEST_RUN_TIME=PATH` names an extra `time` candidate (tried first).

An executable that prints no `test result:` line (crash, timeout, a binary
that is not a test harness) shows status `NORESULT`/`TIMEOUT` and counts as
1 failed.

```
VERDICT threads=1 passed=N failed=N ignored=N leaks=N
VERDICT threads=default passed=N failed=N ignored=N leaks=N
```

Remember that the test executables may start real services or touch device
files (e.g. LEDs); skip those that must not run on a given board.
