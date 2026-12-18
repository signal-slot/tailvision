# Mutation testing: src/gadget.rs

Owner of the file: open plan **#520** (USB gadget, `src/gadget.rs` and `src/touch.rs`). Nothing was changed in code; this is a measurement.

## Run

- cargo-mutants **27.1.0** (`cargo install --locked cargo-mutants --root "$CONNECTED_DEPS_DIR/cargo-tools"`), x86_64 Linux host, no device.
- Command, from the repository root (no `CARGO_TARGET_DIR` set, so every worker builds in its own copy):

```
cargo mutants --file src/gadget.rs -j4 --output "$TMPDIR/mut" --timeout 60 -- --bin tailvision gadget
```

- Test scope: only the `gadget::` unit tests of the binary (`cargo test --bin tailvision gadget`, 17 tests). The full `cargo test` takes about 2.5 to 6 minutes per mutant here (the `screen` tests dominate), which was not affordable for 200 mutants. `src/gadget.rs` is only used by `src/main.rs` (MCP key/touch handlers) and `src/touch.rs` (`TOUCH_MAX`); the integration tests mention the gadget only as script text. So a mutant caught only by a test outside `gadget::` is reported as missed here; none of the handlers in `main.rs` has such a test in the unit-test list, so the effect is expected to be nil, but it is not proven.
- Unmutated baseline: passes (36 s build, under 1 s test).
- Two earlier attempts with a shared `CARGO_TARGET_DIR` produced only lock timeouts (166 bogus "timeouts") and were discarded.

## Totals

| generated | caught | missed | timeout | unviable |
|---:|---:|---:|---:|---:|
| 200 | 64 | 131 | 0 | 5 |

Mutation score (caught / (caught + missed)) = 64 / 195 = 33 %.

Unviable (do not compile): `load_udc` 108:13 `&&`→`||`; `Gadget::setup` 502:9 `Ok(Some(Default::default()))`; `Gadget::setup` 503:13 `&&`→`||`; `Gadget::swipe` 565:41 `/`→`%`; `key_name_to_usage` 685:17 `&&`→`||`.

## Classification summary

| class | mutants | meaning |
|---|---:|---|
| real gap | 91 | reachable on the host, no test fails |
| real gap after a small extraction | 17 | needs a pure helper to be testable (G3) |
| device-only | 17 | configfs/sysfs/`/dev/hidg*`/systemctl, no host seam |
| equivalent / log-only | 6 | only changes a log line |

(91 + 17 + 17 + 6 = 131. No mutant in pure code was found to be strictly equivalent; the log-only ones are the nearest. G6 is "low": the rebuilt tree is identical, so only a marker file reveals it.)

## Surviving mutants

Group ids (G = real gap, D = device-only or log-only) refer to the sketches below.

| line | function | mutation | class | reason |
|---:|---|---|---|---|
| 91 | `None` | replace unbind -> Result<()> with Ok(()) | real gap (G1) | no test reads `UDC` after `unbind`; the following rebind overwrites it |
| 102 | `None` | replace load_udc -> Option<String> with None | device-only (D2) | board detection, `/sys/class/udc`, OTG role and `modprobe` have no test seam; needs a UDC |
| 102 | `None` | replace load_udc -> Option<String> with Some("xyzzy".into()) | device-only (D2) | board detection, `/sys/class/udc`, OTG role and `modprobe` have no test seam; needs a UDC |
| 102 | `None` | replace load_udc -> Option<String> with Some(String::new()) | device-only (D2) | board detection, `/sys/class/udc`, OTG role and `modprobe` have no test seam; needs a UDC |
| 102 | `load_udc` | replace == with != | device-only (D2) | board detection, `/sys/class/udc`, OTG role and `modprobe` have no test seam; needs a UDC |
| 107 | `load_udc` | replace != with == | device-only (D2) | board detection, `/sys/class/udc`, OTG role and `modprobe` have no test seam; needs a UDC |
| 124 | `load_udc` | delete ! | device-only (log-only) (D1) | only changes whether a modprobe failure is logged; no observable result |
| 124 | `load_udc` | replace match guard !o.status.success() with false | device-only (log-only) (D1) | only changes whether a modprobe failure is logged; no observable result |
| 124 | `load_udc` | replace match guard !o.status.success() with true | device-only (log-only) (D1) | only changes whether a modprobe failure is logged; no observable result |
| 130 | `load_udc` | delete match arm Err(e) | device-only (log-only) (D1) | only changes whether a modprobe failure is logged; no observable result |
| 144 | `None` | replace udc_name -> Option<String> with None | device-only (D2) | board detection, `/sys/class/udc`, OTG role and `modprobe` have no test seam; needs a UDC |
| 144 | `None` | replace udc_name -> Option<String> with Some("xyzzy".into()) | device-only (D2) | board detection, `/sys/class/udc`, OTG role and `modprobe` have no test seam; needs a UDC |
| 144 | `None` | replace udc_name -> Option<String> with Some(String::new()) | device-only (D2) | board detection, `/sys/class/udc`, OTG role and `modprobe` have no test seam; needs a UDC |
| 159 | `mac_pair` | replace ^= with &= | real gap (G2) | the only test of `mac_pair` checks the `02:70:` prefix and that the two MACs differ; the FNV hash bytes are unpinned |
| 159 | `mac_pair` | replace ^= with \|= | real gap (G2) | the only test of `mac_pair` checks the `02:70:` prefix and that the two MACs differ; the FNV hash bytes are unpinned |
| 185 | `None` | replace hidg_node -> Result<PathBuf> with Ok(Default::default()) | device-only (D3) | needs a real `/dev/hidgN` char device (mknod, root) |
| 195 | `hidg_node` | delete ! | device-only (D3) | needs a real `/dev/hidgN` char device (mknod, root) |
| 203 | `hidg_node` | replace >> with << | real gap (after extraction) (G3) | dev_t decode is pure but inline in `hidg_node`; extract `decode_dev(rdev)` to test |
| 203 | `hidg_node` | replace & with ^ | real gap (after extraction) (G3) | dev_t decode is pure but inline in `hidg_node`; extract `decode_dev(rdev)` to test |
| 203 | `hidg_node` | replace & with \| | real gap (after extraction) (G3) | dev_t decode is pure but inline in `hidg_node`; extract `decode_dev(rdev)` to test |
| 203 | `hidg_node` | replace \| with & | real gap (after extraction) (G3) | dev_t decode is pure but inline in `hidg_node`; extract `decode_dev(rdev)` to test |
| 203 | `hidg_node` | replace \| with ^ | real gap (after extraction) (G3) | dev_t decode is pure but inline in `hidg_node`; extract `decode_dev(rdev)` to test |
| 203 | `hidg_node` | replace >> with << | real gap (after extraction) (G3) | dev_t decode is pure but inline in `hidg_node`; extract `decode_dev(rdev)` to test |
| 203 | `hidg_node` | replace & with ^ | real gap (after extraction) (G3) | dev_t decode is pure but inline in `hidg_node`; extract `decode_dev(rdev)` to test |
| 203 | `hidg_node` | replace & with \| | real gap (after extraction) (G3) | dev_t decode is pure but inline in `hidg_node`; extract `decode_dev(rdev)` to test |
| 203 | `hidg_node` | delete ! | real gap (after extraction) (G3) | dev_t decode is pure but inline in `hidg_node`; extract `decode_dev(rdev)` to test |
| 204 | `hidg_node` | replace & with ^ | real gap (after extraction) (G3) | dev_t decode is pure but inline in `hidg_node`; extract `decode_dev(rdev)` to test |
| 204 | `hidg_node` | replace & with \| | real gap (after extraction) (G3) | dev_t decode is pure but inline in `hidg_node`; extract `decode_dev(rdev)` to test |
| 204 | `hidg_node` | replace \| with & | real gap (after extraction) (G3) | dev_t decode is pure but inline in `hidg_node`; extract `decode_dev(rdev)` to test |
| 204 | `hidg_node` | replace \| with ^ | real gap (after extraction) (G3) | dev_t decode is pure but inline in `hidg_node`; extract `decode_dev(rdev)` to test |
| 204 | `hidg_node` | replace >> with << | real gap (after extraction) (G3) | dev_t decode is pure but inline in `hidg_node`; extract `decode_dev(rdev)` to test |
| 204 | `hidg_node` | replace & with ^ | real gap (after extraction) (G3) | dev_t decode is pure but inline in `hidg_node`; extract `decode_dev(rdev)` to test |
| 204 | `hidg_node` | replace & with \| | real gap (after extraction) (G3) | dev_t decode is pure but inline in `hidg_node`; extract `decode_dev(rdev)` to test |
| 204 | `hidg_node` | delete ! | real gap (after extraction) (G3) | dev_t decode is pure but inline in `hidg_node`; extract `decode_dev(rdev)` to test |
| 206 | `hidg_node` | replace == with != | device-only (D3) | needs a real `/dev/hidgN` char device (mknod, root) |
| 206 | `hidg_node` | replace && with \|\| | device-only (D3) | needs a real `/dev/hidgN` char device (mknod, root) |
| 206 | `hidg_node` | replace == with != | device-only (D3) | needs a real `/dev/hidgN` char device (mknod, root) |
| 243 | `None` | replace start_console_login with () | device-only (D4) | async wait for `/dev/ttyGS0` and `systemctl`; effects are logs and a process spawn |
| 250 | `start_console_login` | delete ! | device-only (D4) | async wait for `/dev/ttyGS0` and `systemctl`; effects are logs and a process spawn |
| 254 | `start_console_login` | delete ! | device-only (D4) | async wait for `/dev/ttyGS0` and `systemctl`; effects are logs and a process spawn |
| 263 | `start_console_login` | replace match guard st.success() with false | device-only (log-only) (D1) | both arms only choose a log line |
| 263 | `start_console_login` | replace match guard st.success() with true | device-only (log-only) (D1) | both arms only choose a log line |
| 275 | `rmdir` | replace match guard e.kind() == std::io::ErrorKind::NotFound with false | real gap (G4) | nothing calls `rmdir` on a missing directory (must be Ok) |
| 276 | `rmdir` | replace match guard p.is_dir() with true | real gap (G5) | nothing calls `rmdir` on a regular file / non-removable path (must stay Err) |
| 324 | `None` | replace is_complete -> bool with false | real gap (low) (G6) | an unbound but complete gadget is rebuilt instead of kept; the rebuilt tree is identical, so only a marker file shows it |
| 387 | `configure` | replace && with \|\| | real gap (low) (G6) | same: complete+unbound gadget (or absent one) takes the rebuild path; teardown of a missing tree is a no-op |
| 502 | `None` | replace Gadget::setup -> Result<Option<Gadget>> with Ok(None) | device-only (D5) | `Gadget::setup` needs a UDC and `/dev/hidg*` |
| 529 | `None` | replace Gadget::send -> Result<()> with Ok(()) | real gap (G7) | `Gadget` report encoding is never run: no test builds a `Gadget` over temp files |
| 542 | `None` | replace Gadget::touch_report -> Result<()> with Ok(()) | real gap (G7) | `Gadget` report encoding is never run: no test builds a `Gadget` over temp files |
| 550 | `None` | replace Gadget::tap -> Result<()> with Ok(()) | real gap (G7) | `Gadget` report encoding is never run: no test builds a `Gadget` over temp files |
| 558 | `None` | replace Gadget::swipe -> Result<()> with Ok(()) | real gap (G7) | `Gadget` report encoding is never run: no test builds a `Gadget` over temp files |
| 559 | `Gadget::swipe` | replace / with % | real gap (G7) | `Gadget` report encoding is never run: no test builds a `Gadget` over temp files |
| 559 | `Gadget::swipe` | replace / with * | real gap (G7) | `Gadget` report encoding is never run: no test builds a `Gadget` over temp files |
| 562 | `Gadget::swipe` | replace / with % | real gap (G7) | `Gadget` report encoding is never run: no test builds a `Gadget` over temp files |
| 562 | `Gadget::swipe` | replace / with * | real gap (G7) | `Gadget` report encoding is never run: no test builds a `Gadget` over temp files |
| 563 | `Gadget::swipe` | replace + with * | real gap (G7) | `Gadget` report encoding is never run: no test builds a `Gadget` over temp files |
| 563 | `Gadget::swipe` | replace + with - | real gap (G7) | `Gadget` report encoding is never run: no test builds a `Gadget` over temp files |
| 563 | `Gadget::swipe` | replace - with + | real gap (G7) | `Gadget` report encoding is never run: no test builds a `Gadget` over temp files |
| 563 | `Gadget::swipe` | replace - with / | real gap (G7) | `Gadget` report encoding is never run: no test builds a `Gadget` over temp files |
| 563 | `Gadget::swipe` | replace * with + | real gap (G7) | `Gadget` report encoding is never run: no test builds a `Gadget` over temp files |
| 563 | `Gadget::swipe` | replace * with / | real gap (G7) | `Gadget` report encoding is never run: no test builds a `Gadget` over temp files |
| 564 | `Gadget::swipe` | replace + with * | real gap (G7) | `Gadget` report encoding is never run: no test builds a `Gadget` over temp files |
| 564 | `Gadget::swipe` | replace + with - | real gap (G7) | `Gadget` report encoding is never run: no test builds a `Gadget` over temp files |
| 564 | `Gadget::swipe` | replace - with + | real gap (G7) | `Gadget` report encoding is never run: no test builds a `Gadget` over temp files |
| 564 | `Gadget::swipe` | replace - with / | real gap (G7) | `Gadget` report encoding is never run: no test builds a `Gadget` over temp files |
| 564 | `Gadget::swipe` | replace * with + | real gap (G7) | `Gadget` report encoding is never run: no test builds a `Gadget` over temp files |
| 564 | `Gadget::swipe` | replace * with / | real gap (G7) | `Gadget` report encoding is never run: no test builds a `Gadget` over temp files |
| 565 | `Gadget::swipe` | replace / with * | real gap (G7) | `Gadget` report encoding is never run: no test builds a `Gadget` over temp files |
| 573 | `None` | replace Gadget::key_report -> Result<()> with Ok(()) | real gap (G7) | `Gadget` report encoding is never run: no test builds a `Gadget` over temp files |
| 576 | `Gadget::key_report` | replace + with * | real gap (G7) | `Gadget` report encoding is never run: no test builds a `Gadget` over temp files |
| 576 | `Gadget::key_report` | replace + with - | real gap (G7) | `Gadget` report encoding is never run: no test builds a `Gadget` over temp files |
| 583 | `None` | replace Gadget::key -> Result<()> with Ok(()) | real gap (G7) | `Gadget` report encoding is never run: no test builds a `Gadget` over temp files |
| 591 | `None` | replace Gadget::type_text -> Result<usize> with Ok(0) | real gap (G7) | `Gadget` report encoding is never run: no test builds a `Gadget` over temp files |
| 591 | `None` | replace Gadget::type_text -> Result<usize> with Ok(1) | real gap (G7) | `Gadget` report encoding is never run: no test builds a `Gadget` over temp files |
| 601 | `Gadget::type_text` | replace += with *= | real gap (G7) | `Gadget` report encoding is never run: no test builds a `Gadget` over temp files |
| 601 | `Gadget::type_text` | replace += with -= | real gap (G7) | `Gadget` report encoding is never run: no test builds a `Gadget` over temp files |
| 619 | `ascii_to_usage` | delete match arm '1'..= '9' | real gap (G8) | `ascii_to_usage` is only checked for letters/`0`/`!`; other characters unpinned |
| 619 | `ascii_to_usage` | replace + with * | real gap (G8) | `ascii_to_usage` is only checked for letters/`0`/`!`; other characters unpinned |
| 619 | `ascii_to_usage` | replace + with - | real gap (G8) | `ascii_to_usage` is only checked for letters/`0`/`!`; other characters unpinned |
| 619 | `ascii_to_usage` | replace - with + | real gap (G8) | `ascii_to_usage` is only checked for letters/`0`/`!`; other characters unpinned |
| 619 | `ascii_to_usage` | replace - with / | real gap (G8) | `ascii_to_usage` is only checked for letters/`0`/`!`; other characters unpinned |
| 621 | `ascii_to_usage` | delete match arm '\n' | real gap (G8) | `ascii_to_usage` is only checked for letters/`0`/`!`; other characters unpinned |
| 622 | `ascii_to_usage` | delete match arm '\t' | real gap (G8) | `ascii_to_usage` is only checked for letters/`0`/`!`; other characters unpinned |
| 623 | `ascii_to_usage` | delete match arm ' ' | real gap (G8) | `ascii_to_usage` is only checked for letters/`0`/`!`; other characters unpinned |
| 624 | `ascii_to_usage` | delete match arm '-' | real gap (G8) | `ascii_to_usage` is only checked for letters/`0`/`!`; other characters unpinned |
| 625 | `ascii_to_usage` | delete match arm '_' | real gap (G8) | `ascii_to_usage` is only checked for letters/`0`/`!`; other characters unpinned |
| 626 | `ascii_to_usage` | delete match arm '=' | real gap (G8) | `ascii_to_usage` is only checked for letters/`0`/`!`; other characters unpinned |
| 627 | `ascii_to_usage` | delete match arm '+' | real gap (G8) | `ascii_to_usage` is only checked for letters/`0`/`!`; other characters unpinned |
| 628 | `ascii_to_usage` | delete match arm '[' | real gap (G8) | `ascii_to_usage` is only checked for letters/`0`/`!`; other characters unpinned |
| 629 | `ascii_to_usage` | delete match arm '{' | real gap (G8) | `ascii_to_usage` is only checked for letters/`0`/`!`; other characters unpinned |
| 630 | `ascii_to_usage` | delete match arm ']' | real gap (G8) | `ascii_to_usage` is only checked for letters/`0`/`!`; other characters unpinned |
| 631 | `ascii_to_usage` | delete match arm '}' | real gap (G8) | `ascii_to_usage` is only checked for letters/`0`/`!`; other characters unpinned |
| 632 | `ascii_to_usage` | delete match arm '\\' | real gap (G8) | `ascii_to_usage` is only checked for letters/`0`/`!`; other characters unpinned |
| 633 | `ascii_to_usage` | delete match arm '\|' | real gap (G8) | `ascii_to_usage` is only checked for letters/`0`/`!`; other characters unpinned |
| 634 | `ascii_to_usage` | delete match arm ';' | real gap (G8) | `ascii_to_usage` is only checked for letters/`0`/`!`; other characters unpinned |
| 635 | `ascii_to_usage` | delete match arm ':' | real gap (G8) | `ascii_to_usage` is only checked for letters/`0`/`!`; other characters unpinned |
| 636 | `ascii_to_usage` | delete match arm '\'' | real gap (G8) | `ascii_to_usage` is only checked for letters/`0`/`!`; other characters unpinned |
| 637 | `ascii_to_usage` | delete match arm '"' | real gap (G8) | `ascii_to_usage` is only checked for letters/`0`/`!`; other characters unpinned |
| 638 | `ascii_to_usage` | delete match arm '`' | real gap (G8) | `ascii_to_usage` is only checked for letters/`0`/`!`; other characters unpinned |
| 639 | `ascii_to_usage` | delete match arm '~' | real gap (G8) | `ascii_to_usage` is only checked for letters/`0`/`!`; other characters unpinned |
| 640 | `ascii_to_usage` | delete match arm ',' | real gap (G8) | `ascii_to_usage` is only checked for letters/`0`/`!`; other characters unpinned |
| 641 | `ascii_to_usage` | delete match arm '<' | real gap (G8) | `ascii_to_usage` is only checked for letters/`0`/`!`; other characters unpinned |
| 642 | `ascii_to_usage` | delete match arm '.' | real gap (G8) | `ascii_to_usage` is only checked for letters/`0`/`!`; other characters unpinned |
| 643 | `ascii_to_usage` | delete match arm '>' | real gap (G8) | `ascii_to_usage` is only checked for letters/`0`/`!`; other characters unpinned |
| 644 | `ascii_to_usage` | delete match arm '/' | real gap (G8) | `ascii_to_usage` is only checked for letters/`0`/`!`; other characters unpinned |
| 645 | `ascii_to_usage` | delete match arm '?' | real gap (G8) | `ascii_to_usage` is only checked for letters/`0`/`!`; other characters unpinned |
| 647 | `ascii_to_usage` | delete match arm '@' | real gap (G8) | `ascii_to_usage` is only checked for letters/`0`/`!`; other characters unpinned |
| 648 | `ascii_to_usage` | delete match arm '#' | real gap (G8) | `ascii_to_usage` is only checked for letters/`0`/`!`; other characters unpinned |
| 649 | `ascii_to_usage` | delete match arm '$' | real gap (G8) | `ascii_to_usage` is only checked for letters/`0`/`!`; other characters unpinned |
| 650 | `ascii_to_usage` | delete match arm '%' | real gap (G8) | `ascii_to_usage` is only checked for letters/`0`/`!`; other characters unpinned |
| 651 | `ascii_to_usage` | delete match arm '^' | real gap (G8) | `ascii_to_usage` is only checked for letters/`0`/`!`; other characters unpinned |
| 652 | `ascii_to_usage` | delete match arm '&' | real gap (G8) | `ascii_to_usage` is only checked for letters/`0`/`!`; other characters unpinned |
| 653 | `ascii_to_usage` | delete match arm '*' | real gap (G8) | `ascii_to_usage` is only checked for letters/`0`/`!`; other characters unpinned |
| 654 | `ascii_to_usage` | delete match arm '(' | real gap (G8) | `ascii_to_usage` is only checked for letters/`0`/`!`; other characters unpinned |
| 655 | `ascii_to_usage` | delete match arm ')' | real gap (G8) | `ascii_to_usage` is only checked for letters/`0`/`!`; other characters unpinned |
| 667 | `key_name_to_usage` | delete match arm "esc" \| "escape" | real gap (G9) | `key_name_to_usage` named keys other than enter/f-keys unpinned |
| 668 | `key_name_to_usage` | delete match arm "backspace" | real gap (G9) | `key_name_to_usage` named keys other than enter/f-keys unpinned |
| 669 | `key_name_to_usage` | delete match arm "tab" | real gap (G9) | `key_name_to_usage` named keys other than enter/f-keys unpinned |
| 670 | `key_name_to_usage` | delete match arm "space" | real gap (G9) | `key_name_to_usage` named keys other than enter/f-keys unpinned |
| 671 | `key_name_to_usage` | delete match arm "capslock" | real gap (G9) | `key_name_to_usage` named keys other than enter/f-keys unpinned |
| 672 | `key_name_to_usage` | delete match arm "printscreen" | real gap (G9) | `key_name_to_usage` named keys other than enter/f-keys unpinned |
| 673 | `key_name_to_usage` | delete match arm "insert" | real gap (G9) | `key_name_to_usage` named keys other than enter/f-keys unpinned |
| 674 | `key_name_to_usage` | delete match arm "home" | real gap (G9) | `key_name_to_usage` named keys other than enter/f-keys unpinned |
| 675 | `key_name_to_usage` | delete match arm "pageup" | real gap (G9) | `key_name_to_usage` named keys other than enter/f-keys unpinned |
| 676 | `key_name_to_usage` | delete match arm "delete" \| "del" | real gap (G9) | `key_name_to_usage` named keys other than enter/f-keys unpinned |
| 677 | `key_name_to_usage` | delete match arm "end" | real gap (G9) | `key_name_to_usage` named keys other than enter/f-keys unpinned |
| 678 | `key_name_to_usage` | delete match arm "pagedown" | real gap (G9) | `key_name_to_usage` named keys other than enter/f-keys unpinned |
| 679 | `key_name_to_usage` | delete match arm "right" | real gap (G9) | `key_name_to_usage` named keys other than enter/f-keys unpinned |
| 680 | `key_name_to_usage` | delete match arm "left" | real gap (G9) | `key_name_to_usage` named keys other than enter/f-keys unpinned |
| 681 | `key_name_to_usage` | delete match arm "down" | real gap (G9) | `key_name_to_usage` named keys other than enter/f-keys unpinned |
| 682 | `key_name_to_usage` | delete match arm "up" | real gap (G9) | `key_name_to_usage` named keys other than enter/f-keys unpinned |

## Test sketches for the real gaps

The gadget tests already have a fake configfs tree (`configure` over a temp dir). Group G7 needs `Gadget { touch, keyboard, lock }` built directly over two temp files (the fields are private to the module, so the test sits in `gadget::tests`).

- **G1 `unbind_writes_a_newline_to_udc`**: make a temp gadget dir with `UDC` containing `fake.udc`; call `unbind(&dir)`. Assert `fs::read_to_string(dir/UDC) == "\n"`. (Mutant `Ok(())` leaves `fake.udc`.)
- **G2 `mac_pair_is_pinned`**: split the hash out of `mac_pair` as `mac_from_id(&str) -> (String, String)`, or point it at a fixture. Assert for id `"0123456789abcdef"` the exact pair (FNV-1a 64 bits, little-endian bytes 0..3, host MAC last byte `^ 1`), and that two different ids give different MACs. (`^=`→`|=`/`&=` changes the digest.)
- **G3 `dev_t_decode_matches_libc`**: extract `decode_dev(rdev: u64) -> (u64, u64)` from `hidg_node`. Assert `decode_dev(makedev(240, 3)) == (240, 3)` and a large case such as major `0x1234_5`, minor `0x123_45` (libc `makedev` encoding: `major<<8 | minor&0xff | (minor&!0xff)<<12 | (major&!0xfff)<<32`). Any shift or mask mutation fails.
- **G4 `rmdir_of_a_missing_directory_is_ok`**: `rmdir(&tmp.join("nope"))` is `Ok(())`. (Mutant `false` turns it into `Err(NotFound)`.)
- **G5 `rmdir_of_a_file_is_an_error`**: create a regular file `f`; `rmdir(&f)` must be `Err` and `f` must still exist. (Mutant `true` deletes it through `remove_dir_all`.)
- **G6 `complete_unbound_gadget_is_kept`**: build a complete gadget with an empty `UDC`, drop a marker file `g/marker`; call `configure` with the same options. Assert `marker` still exists (no teardown), then repeat with the options changed or a missing `hid.keyboard` link and assert the marker is gone.
- **G7 report encoding** (`Gadget` over temp files `t` and `k`, read back the bytes after each call):
  - `touch_tap_sends_down_then_up`: `tap(100, 200, 0ms)` writes the 5-byte report `[1,100,0,200,0]` then `[0,100,0,200,0]`; `x` above `TOUCH_MAX` is clamped. `send` opens the path write-only without append, so a plain temp file keeps only the last report; to see the sequence use a FIFO read by a helper thread, or give `send` a small recording seam.
  - `swipe_moves_in_steps`: `swipe((0,0),(3000,6000),64ms)` gives 4 steps; assert the report sequence: down at `(0,0)`, `(750,1500)`, `(1500,3000)`, `(2250,4500)`, `(3000,6000)`, then up at `(3000,6000)`. Fails every arithmetic mutant on lines 559 to 565.
  - `key_report_places_keys_from_byte_2`: `key(MOD_CTRL, 0x06)` writes `[1,0,6,0,0,0,0,0]` then all zero; `key_report(0, &[1,2,3,4,5,6,7])` writes only six keys at bytes 2..8 (`+`→`*`/`-` on line 576).
  - `type_text_counts_typed_characters`: `type_text("a\u{3042}B")` returns `2`, writes `[0,0,4,..]`, release, `[2,0,0x05,..]`, release (`+=` mutants, `Ok(0)`/`Ok(1)`).
  - `setup_failures_are_not_swallowed` is device-only (see D5).
- **G8 `ascii_table_is_complete`**: loop over a literal table of all 95 printable ASCII characters with `(modifiers, usage)` per the HID Usage Tables (for example `'1'`→`(0,0x1E)`, `'9'`→`(0,0x26)`, `'\n'`→`(0,0x28)`, `'\t'`→`(0,0x2B)`, `' '`→`(0,0x2C)`, `'_'`→`(SHIFT,0x2D)`, `'?'`→`(SHIFT,0x38)`, `'('`→`(SHIFT,0x26)`) and `assert_eq!` each. One table test kills all 39 mutants of this group.
- **G9 `named_keys_table`**: assert `key_name_to_usage` for `esc`/`escape` 0x29, `backspace` 0x2A, `tab` 0x2B, `space` 0x2C, `capslock` 0x39, `printscreen` 0x46, `insert` 0x49, `home` 0x4A, `pageup` 0x4B, `delete`/`del` 0x4C, `end` 0x4D, `pagedown` 0x4E, `right` 0x4F, `left` 0x50, `down` 0x51, `up` 0x52, and `f1` 0x3A, each as `Some((0, code))`. Also `"  UP "` (trim and case folding).

## Device-only and log-only mutants

- **D2** (`load_udc`, `udc_name`): board detection (`board::current()`), `/sys/class/udc`, the OTG role switch, the 30 x 100 ms wait. A fixture root for the sysfs path and the role file (constants today) would make `udc_name` and the role logic testable; otherwise leave to the device run.
- **D3** (`hidg_node`): needs `mknod` of a char device. Only the pure decode (G3) can be tested on the host.
- **D4** (`start_console_login`): async wait for `/dev/ttyGS0` and `systemctl start`; effects are log lines and a spawned process.
- **D5** (`Gadget::setup`): requires a UDC and the `/dev/hidg*` nodes.
- **D1**: `modprobe` failure warning (lines 124, 130) and the `systemctl` status guard (line 263) only select a log line.

## Handoff

Owner: **#520** (`src/gadget.rs`, with `src/touch.rs`). Once #520 has landed, the highest-value tests are, in order: G7 (the whole report-encoding path has no test; needs a small seam so `send` can write to a temp file or pipe), G8 and G9 (two table-driven tests kill 55 of the 131 survivors), G3 and G2 (extract two pure helpers), then G1, G4, G5, G6 (fake-tree tests in the existing style). D-class mutants stay for the device run. Rerun the same command after adding tests to check the score.
