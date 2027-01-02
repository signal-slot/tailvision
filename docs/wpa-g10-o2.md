# wpa.rs G10 and O2 (plan #637)

**Nothing ran on a board.** Everything below was measured on an x86_64 Linux host with cargo-mutants 27.1.0.

## G10

G10 is rows 74-76 of `docs/mutants/wpa.md`: the mutants 490:22 `>=` -> `<`, 490:27 `&&` -> `||` and
490:47 `==` -> `!=` in `network_id` (src/netmgr/wpa.rs). They survived because the `list_networks` parsing was
buried in the async `network_id`. Commit `bbc91f9` ("wpa.rs: tests for PSK/SSID handling mutation gaps G4, G5,
G6, G10") has since moved the parsing into the pure `fn network_id_from(list: &str, ssid: &str) -> Result<String>`
and added `network_id_from_picks_the_row` and `network_id_asks_the_supplicant`. This item only measures; it changed
no code.

### Commits measured

- before: `0f963e9` (= `bbc91f9^`, parse still inline in `network_id`)
- after: `242aaa4` (tip of this branch, `network_id_from` next to `network_id`)

### Commands

Each commit in its own git worktree, one after the other, started with `setsid nohup`:

```
RE='(replace (network_id|network_id_from)\b| in (network_id|network_id_from)$)'
CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER=$CONNECTED_DEPS_DIR/cm/runner/aslimit.sh \
  $CONNECTED_DEPS_DIR/cm/bin/cargo-mutants mutants --file src/netmgr/wpa.rs --re "$RE" \
  -C --bin=tailvision --timeout 120 -j 3 -o "$TMPDIR/mut-<before|tip>" -- netmgr::wpa
```

`aslimit.sh` is `exec prlimit --as=2147483648 -- "$@"` (2 GiB address-space cap per test process).

### Results

Before, `0f963e9`: 7 mutants in 2 minutes, 2 caught, 5 missed, 0 timeout, 0 unviable.

| Mutant (line:col at 0f963e9) | Outcome | Old row |
|---|---|---|
| 770:22 `>=` -> `<` in `network_id` | caught | 74 (490:22) |
| 770:27 `&&` -> `||` in `network_id` | **missed** | 75 (490:27) |
| 770:47 `==` -> `!=` in `network_id` | caught | 76 (490:47) |
| 765:5 `network_id` -> `Ok(String::new())` | **missed** | |
| 765:5 `network_id` -> `Ok("xyzzy".into())` | **missed** | |
| 603:13 delete field `state` in `wifi_status_in` | missed (not G10) | |
| 616:13 delete field `state` in `wifi_status_in` | missed (not G10) | |

At `0f963e9` only the `&&` mutant of the three G10 rows survives. The `>=` and `==` mutants are already caught
there, through other tests that go through `network_id` (`forget`/`connect` paths), which did not exist when the
old table was made. The two `Ok(..)` body replacements survive too, since nothing tested `network_id` itself.

After, `242aaa4`: 9 mutants in 5 minutes, **9 caught, 0 missed**, 0 timeout, 0 unviable.

| Mutant (line:col at 242aaa4) | Outcome | Old row |
|---|---|---|
| 858:22 `>=` -> `<` in `network_id_from` | caught | 74 |
| 858:27 `&&` -> `||` in `network_id_from` | caught | 75 |
| 858:47 `==` -> `!=` in `network_id_from` | caught | 76 |
| 854:5 `network_id_from` -> `Ok(String::new())` | caught | |
| 854:5 `network_id_from` -> `Ok("xyzzy".into())` | caught | |
| 847:5 `network_id` -> `Ok(String::new())` | caught | |
| 847:5 `network_id` -> `Ok("xyzzy".into())` | caught | |
| 658:13 delete field `state` in `wifi_status_in` | caught (not G10) | |
| 671:13 delete field `state` in `wifi_status_in` | caught (not G10) | |

(The `--re` also picks up the two `wifi_status_in` mutants; they are listed for completeness.)

Line mapping: the old 490:22/27/47 (an older tree) are 770:22/27/47 at `bbc91f9^` and 858:22/27/47 at the tip, now in
`network_id_from`. Line 490 at the tip is inside `write_conf_text`, so the old numbers in `docs/mutants/wpa.md` are stale.

### Tests added

None. No viable mutant of `network_id` or `network_id_from` is missed at the tip, so `src/netmgr/wpa.rs` is
unchanged by this item. The tests that kill them are the existing `network_id_from_picks_the_row` and
`network_id_asks_the_supplicant`.

### Replies unchanged

`git diff bbc91f9^ bbc91f9 -- src/netmgr/wpa.rs` for the non-test part is a pure move:

```
-    out.lines()
+    network_id_from(&out, ssid)
+}
+
+/// The id of `ssid` in `list_networks` output ...
+fn network_id_from(list: &str, ssid: &str) -> Result<String> {
+    list.lines()
```

The rest of the body (`.skip(1).find_map(..)` with `f.len() >= 2 && decode_cli(f[1]) == ssid`, and
`.ok_or_else(|| anyhow!("\"{ssid}\" is not a saved network"))`) is untouched. `network_id` passes the `wpa_cli`
output (`&out`) as `list`, so ids and the error text are the same as before the extraction. This is reasoning
from the diff; the old code was not re-run on the new test's inputs.

### docs/mutants/wpa.md

`docs/mutants/wpa.md` is not updated: plan #604 holds `docs/mutants/*`. Its G10 rows 74-76 are to be re-measured
there (using the table above) once #604 closes.

## O2

O2 (docs/lichee-wifi-board-check.md, docs/lichee-wifi-f3-check.md): `/etc/wpa_supplicant.conf` must not be
rewritten when nothing changes (same content, mtime, mode), because every write is a flash write.

### Host tests (through the `Sys` fake, `src/netmgr/wpa.rs`)

- `o2_forget_of_an_unsaved_ssid_keeps_the_config`: three saved networks written by `write_conf` (mode 0600);
  `forget_in` of an SSID that is not saved. Asserts bytes, inode, mtime (s and ns, after a 1.1 s sleep),
  mode 0600 unchanged and no `.tmp` left. Passed on the tip without a fix (`write_conf_text` skips identical
  content since 09a047c).
- `o2_connect_with_the_same_psk_keeps_the_config`: same three networks, `connect_in` with the PSK already saved
  for the first (not the last) block, then again with a `bring_up` that fails (the restore writes identical
  text). Asserts the same properties after each. The test now passes.

The existing `o2_an_unchanged_config_is_not_rewritten` stays as it was.

### wpa.rs needed a fix

The connect test failed before the fix: `connect_in` did `retain` (drop the SSID's block) then `push` (append
the new one), so a same-PSK connect of an SSID that was not the last block moved it to the end. The bytes
changed, and `write_conf_text` rewrote the file (new inode and mtime). The fix in `connect_in`: when a saved
network of that SSID already has text equal to `network_block(ssid, psk)`, the list is left as it is;
otherwise `retain` + `push` as before. 0600 tightening, the atomic tmp+rename write and the restore on failure
are untouched.

Known, not hidden: a saved block in another format (for example the image's own) differs from `network_block`'s
rendering, so the first connect of that SSID replaces it with ours and the file is legitimately rewritten
once; later same-PSK connects then leave it alone. A changed PSK also rewrites, as it should.

### Board check: NOT RUN

The O2 board check (forget of an unsaved SSID / connect with the same PSK from the setup page, comparing
content, mtime and mode on the unit) is **NOT RUN**. It needs a Wi-Fi client on the setup hotspot, and no board
session was run in plan #637. Nothing here says anything about a board.

## cargo-mutants on the O2 guard in `connect_in` and on `network_id`/`network_id_from` (tip `efb426f`)

Host only (x86_64 Linux, cargo-mutants 27.1.0). No board session, no board claim; the O2 board check stays
**NOT RUN** (see above). No production code and no test changed: nothing was missed, so no new test was needed.

Commit measured: `efb426f` (includes `f52f1f4`, the O2 guard `n.ssid == ssid && n.text == block`).

### Commands

`cargo-mutants` and `aslimit.sh` were absent on this machine; installed with
`cargo install cargo-mutants --version 27.1.0 --locked --root $CONNECTED_DEPS_DIR/cm` and the runner recreated
as described above. Run detached with `setsid nohup`:

```
RE='(in (connect_in|network_id|network_id_from)$|replace (connect_in|network_id|network_id_from)\b)'
CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER=$CONNECTED_DEPS_DIR/cm/runner/aslimit.sh \
  $CONNECTED_DEPS_DIR/cm/bin/cargo-mutants mutants --file src/netmgr/wpa.rs --re "$RE" \
  --exclude-re wifi_status_in -C --bin=tailvision --timeout 120 -j 3 -o "$TMPDIR/mut-tip" -- netmgr::wpa
```

### Results

15 mutants in 4 min (baseline 73 s build + 1 s test): **15 caught, 0 missed, 0 timeout, 0 unviable.**

| Function | Mutants | Caught | Missed | Unviable |
|---|---|---|---|---|
| `network_id` | 2 (return `""`, `"xyzzy"`) | 2 | 0 | 0 |
| `network_id_from` | 5 (2 return values, `>=`->`<`, `&&`->`||`, `==`->`!=`) | 5 | 0 | 0 |
| `connect_in` | 6 (`Ok(())`, delete `!` at 906:8, `&&`->`||` at 906:48, `==`->`!=` at 906:40 and 906:58, `!=`->`==` at 907:36) | 6 | 0 | 0 |
| `wifi_status_in` (not asked for) | 2 (delete field `state`) | 2 | 0 | 0 |

The two `wifi_status_in` mutants matched the `--re` through the `in ...` part of their name although
`--exclude-re wifi_status_in` was given (cargo-mutants 27.1.0 applied it to neither); they are outside this
record's scope and only listed so the 15 adds up.

`network_id`/`network_id_from` still have 0 missed at this tip (the G10 result above holds). Every mutant of the
O2 guard is caught, so no equivalent-mutant explanation is needed.
