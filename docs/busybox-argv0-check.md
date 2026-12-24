# BusyBox argv[0] stand-in check on tailvision-01

Date: 2026-12-24.

**This is a CPU/BusyBox result on the C906 (SG2002, riscv64), not a recording
result.** Nothing was installed on the unit and the service was not restarted.

## What was checked

`record_cleanup::tests::kills_a_real_process` used to start `sh` under another
argv[0]. On BusyBox `sh` is a multicall applet that dispatches on argv[0], so it
answers `applet not found`. b-code made the test re-run its own test executable
under the wanted argv[0] instead.

- BEFORE: commit `30a9149` (git worktree, own `CARGO_TARGET_DIR`).
- AFTER: tip `3a4b538` (includes b-code).
- Unit: tailvision-01, LicheeRV Nano W, Linux 5.10.4 riscv64, BusyBox userland.

The tests only signal processes they started: the stand-in's name is
`tvtest-recorder-<test pid>`, and `kill` is only given the entries whose pid is
the spawned child's pid (`record_cleanup.rs` `kills_a_real_process`,
`tests/record_cleanup_cases.rs` `kills_only_matching_orphans_and_spares_the_rest`
and `kill_reports_gone_for_a_vanished_process`). The tailvision service and
cvi-still are never matched.

## Commands

On the task machine (in each tree; before in a worktree with its own target dir):

    cargo test --no-run --release --target riscv64gc-unknown-linux-musl

Executables used (same hashes in both trees: unit `8dc8c3fca5840c3f`, cases
`b7f3cda1b9f56688`). The unit-test binary is the bin target; there is no lib.

On the unit (`S=/tmp/tv-argv0-<pid>`; four executables copied there with scp):

    ssh root@tailvision-01 -- 'pidof tailvision; md5sum /usr/bin/tailvision'
    mkdir -p $S/tmp-<v>-<k>; cd $S
    TMPDIR=$S/tmp-<v>-<k> ./unit-<v>  record_cleanup::tests:: --test-threads=1
    TMPDIR=$S/tmp-<v>-<k> ./cases-<v> --test-threads=1
    ls -A $S/tmp-<v>-<k> | wc -l
    rm -rf $S

with `<v>` = before/after. Service before and after: `pidof tailvision` = 408,
`md5sum /usr/bin/tailvision` = `8b597df8b4e721f62a8a3a56a9f0ec32` (unchanged).

## Verdicts

### BEFORE (30a9149)

Unit executable, filter `record_cleanup::tests::` (exit 101):

    test record_cleanup::tests::kills_a_real_process ... tvtest-recorder-1583: applet not found
    FAILED
    test record_cleanup::tests::live_tailvision_parent_is_left_alone ... ok
    test record_cleanup::tests::log_messages_are_plain ... ok
    test record_cleanup::tests::marker_filter ... ok
    test record_cleanup::tests::own_pid_and_zombies_skipped ... ok
    test record_cleanup::tests::pids_that_are_not_a_single_process_are_never_probed ... ok
    test record_cleanup::tests::remove_partials_only_part_files ... ok
    panicked at src/record_cleanup.rs:408:9:  []
    test result: FAILED. 6 passed; 1 failed; 0 ignored; 0 measured; 912 filtered out; finished in 0.28s

record_cleanup_cases, whole (exit 101):

    test fake_proc_matches_only_recorders_in_video_mode ... ok
    test kill_reports_gone_for_a_vanished_process ... ok
    test kill_with_no_orphans_does_nothing ... ok
    test kills_only_matching_orphans_and_spares_the_rest ... ok
    test missing_or_file_dir_is_harmless ... ok
    test only_partials_are_removed ... ok
    test record_cleanup::tests::kills_a_real_process ... tvtest-recorder-1605: applet not found
    FAILED
    (other record_cleanup::tests::* ... ok)
    test standin_sleeper ... ok
    test symlinks_are_never_followed ... ok
    test young_partials_are_kept ... ok
    test result: FAILED. 15 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.79s

### AFTER (3a4b538)

Unit executable, filter `record_cleanup::tests::` (exit 0):

    test record_cleanup::tests::kills_a_real_process ... ok
    test record_cleanup::tests::live_tailvision_parent_is_left_alone ... ok
    test record_cleanup::tests::log_messages_are_plain ... ok
    test record_cleanup::tests::marker_filter ... ok
    test record_cleanup::tests::own_pid_and_zombies_skipped ... ok
    test record_cleanup::tests::pids_that_are_not_a_single_process_are_never_probed ... ok
    test record_cleanup::tests::remove_partials_only_part_files ... ok
    test record_cleanup::tests::standin_sleeper ... ok
    test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 935 filtered out; finished in 0.28s

record_cleanup_cases, whole (exit 0):

    test kill_reports_gone_for_a_vanished_process ... ok
    test kills_only_matching_orphans_and_spares_the_rest ... ok
    test record_cleanup::tests::kills_a_real_process ... ok
    test standin_sleeper ... ok
    (12 more ... ok)
    test result: ok. 17 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.84s

## Notes

- The integration tests that start processes
  (`kills_only_matching_orphans_and_spares_the_rest`,
  `kill_reports_gone_for_a_vanished_process`, `standin_sleeper`) already used a
  re-exec stand-in at 30a9149 and **passed before** as well as after. The only
  failing "before" test was `kills_a_real_process`.
- `record_cleanup_cases` includes `src/record_cleanup.rs` via `#[path]`, so it
  also runs the `record_cleanup::tests::*` tests; `kills_a_real_process` thus
  failed in both executables before and passed in both after.
- TMPDIR leak: 0 entries left in each of the four per-run TMPDIR
  subdirectories (before/after x unit/cases).
- Scratch dir `/tmp/tv-argv0-*` removed from the unit (checked: none remain).
