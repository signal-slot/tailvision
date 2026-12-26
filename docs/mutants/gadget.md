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

## Re-measured at 80c7f79 (plan #600)

Plan **#600**, item mut-gadget. #520 is closed and no open plan edits `src/gadget.rs`. Host only: nothing ran on a board, and the dummy_udc qemu harness was not used.

### Run

- cargo-mutants **27.1.0** (`$CONNECTED_DEPS_DIR/cm/bin/cargo-mutants`), x86_64 Linux host (8 cores, 7 GiB, a slow virtual disk), no device.
- Command, from the repository root, with no `CARGO_TARGET_DIR` (every worker builds in its own copy):

```
CARGO_PROFILE_DEV_DEBUG=0 cargo-mutants mutants --file src/gadget.rs -j4 --timeout 120 \
  -C --bin=tailvision --output "$TMPDIR/mut-before" -- --bin tailvision gadget::
```

- Test scope: the binary's `gadget::` tests (`gadget::tests`, `gadget::sequence_tests`, `gadget::hid_tests`, `gadget::hidg_node_tests`; the dummy_udc end-to-end test is `#[ignore]`d). This is the plan's command plus two settings that save disk I/O and leave the tests the same:
  - `-C --bin=tailvision` limits cargo-mutants' build phase (`cargo test --no-run`) to the binary. Without it, every mutant built all 93 integration-test targets, about 350 s per mutant.
  - `CARGO_PROFILE_DEV_DEBUG=0` drops debuginfo. Each mutant build had been writing about 450 MB (a 216 MB test binary plus incremental caches), and the disk was the bottleneck at 50 to 60 % iowait.
- `tests/lichee_init.rs` is not in the scope (no `--test` target is built or run).
- Before, at **80c7f79** (the tip of `main`, in a clean worktree): the first pass was stopped at 183/262 by the 2-hour limit on one command. The other 119 mutants were run with `--iterate` into the same output directory, which tests again the ones missed in the first pass.
- After, at **d3458da** (80c7f79 plus the tests below): `--shard 0/2` and `--shard 1/2`, run one after the other.
- Unmutated baseline passes in both runs (about 24 s of tests).

### Totals

| run | generated | caught | missed | timeout | unviable | caught / (caught + missed) |
|---|---:|---:|---:|---:|---:|---:|
| b1dd22d (above) | 200 | 64 | 131 | 0 | 5 | 33 % |
| before, 80c7f79 | 262 | 211 | 37 | 3 | 11 | 85 % |
| after, d3458da | 266 | 229 | 23 | 3 | 11 | 91 % |

The 23 that are left are all device-only (21) or equivalent (2), so no real gap remains. Not counting those, the score is 229 / 229 = 100 %. There are 4 more mutants after the change because splitting `mac_pair` gives a new function, `mac_pair_from`, with its own return-value mutants.

At 80c7f79, G3, G7, G8 and G9 were already caught. The tests that catch them were added after b1dd22d: `hidg_node_tests.rs` (`dev_major_minor`, the extraction G3 asked for), `sequence_tests.rs` (FIFO-backed `Gadget`, the G7 send seam), and `hid_tests.rs` (the US-layout and named-key tables of G8 and G9). The survivors at 80c7f79 were G1, G2, G4, G5, G6, the D-class mutants, and seven mutants in code written after b1dd22d (`key_report`'s held state, `send_within`'s poll check, `write_report`'s error arms, `hidg_node`'s host-reachable paths).

Timeouts, in both runs: `Gadget::swipe` `/`→`*` (`duration * steps` sleeps for minutes), and `write_report` `Interrupted` guard →`true` and `==`→`!=` (an EAGAIN is retried forever with no deadline). The test run hangs, so each is detected, not missed.

### Production code

Only one change: the FNV-1a digest in `mac_pair` is split out as `mac_pair_from(id: &str)`, and `mac_pair` now reads the id and calls it. Behaviour is the same (the existing `fresh_tree_for_each_option_combination` test still compares the written `dev_addr`/`host_addr` against `mac_pair()`). No test exposed a fault, and nothing else changed.

### Every survivor at 80c7f79 and its verdict

Line numbers are at 80c7f79 (after, at d3458da, add 7 from `mac_pair` on).

| line | function | mutation | verdict | caught by / reason |
|---:|---|---|---|---|
| 128 | `unbind` | replace with `Ok(())` | **caught** (G1) | `tests::unbind_writes_a_newline_to_udc` |
| 196 | `mac_pair` | `^=` → `&=` | **caught** (G2) | `tests::mac_pair_is_fnv1a_of_the_trimmed_id` (FNV-1a of `""`, `"a"`, `"0123456789abcdef"`) |
| 196 | `mac_pair` | `^=` → `\|=` | **caught** (G2) | same |
| 324 | `rmdir` | NotFound guard → `false` | **caught** (G4) | `tests::rmdir_of_a_missing_directory_is_ok` |
| 325 | `rmdir` | `p.is_dir()` guard → `true` | **caught** (G5) | `tests::rmdir_of_a_file_is_an_error_and_keeps_it`. A regular file alone does not catch it, because `remove_dir_all` on a file also fails and leaves the file. A symlink to a file does: `remove_dir_all` deletes the link. |
| 373 | `is_complete` | replace with `false` | **caught** (G6) | `tests::complete_unbound_gadget_is_kept_not_rebuilt` (marker file) |
| 436 | `configure` | second `&&` → `\|\|` | **caught** (G6) | same test |
| 242 | `hidg_node` | replace with `Ok(Default::default())` | **caught** | `tests::hidg_node_without_a_dev_file_is_an_error` |
| 248 | `hidg_node` | delete `!` (name filter) | **caught** | `tests::hidg_node_only_considers_hidg_nodes` (a `dev` of `1:3` must not pick `/dev/null`) |
| 591 | `Gadget::key_report` | `\|\|` → `&&` | **caught** | `tests::held_state_follows_the_written_reports` (keys alone, modifiers alone) |
| 729 | `send_within` | `<` → `>` (poll result) | **caught** | `tests::hid_write_waits_for_a_host_that_reads_late` (full FIFO drained after 100 ms) |
| 768 | `write_report` | Interrupted guard → `false` | **caught** | `tests::interrupted_write_is_retried_at_once` |
| 769 | `write_report` | WouldBlock guard → `true` | **caught** | `tests::other_write_errors_fail_at_once` (ESHUTDOWN fails at once, not after a timeout) |
| 782 | `write_report` | `!=` → `==` (poll error) | **caught** | `tests::failed_pollout_wait_is_an_error`, `tests::interrupted_pollout_wait_is_retried` |
| 235 | `dev_major_minor` | `\|` → `^` (major) | **equivalent** | `(rdev >> 8) & 0xfff` (bits 0..11) and `(rdev >> 32) & !0xfff` (bits 12..) never overlap, so `\|` and `^` give the same value |
| 236 | `dev_major_minor` | `\|` → `^` (minor) | **equivalent** | `rdev & 0xff` (bits 0..7) and `(rdev >> 12) & 0xffff_ff00` (bits 8..31) never overlap |
| 139 | `load_udc` | replace with `None` | device-only (D2) | `board::current()`, `/sys/class/udc`, the OTG role and `modprobe` have no test seam (constant paths); needs a UDC |
| 139 | `load_udc` | replace with `Some(String::new())` | device-only (D2) | same |
| 139 | `load_udc` | replace with `Some("xyzzy".into())` | device-only (D2) | same |
| 139 | `load_udc` | `==` → `!=` (board check) | device-only (D2) | same |
| 144 | `load_udc` | `!=` → `==` (OTG role) | device-only (D2) | same; writes `/proc/cviusb/otg_role` |
| 161 | `load_udc` | delete `!` | device-only, log-only (D1) | only decides whether a `modprobe` failure is logged |
| 161 | `load_udc` | guard → `true` | device-only, log-only (D1) | same |
| 161 | `load_udc` | guard → `false` | device-only, log-only (D1) | same |
| 167 | `load_udc` | delete arm `Err(e)` | device-only, log-only (D1) | same (falls into `_ => {}`) |
| 181 | `udc_name` | replace with `None` | device-only (D2) | reads the fixed `/sys/class/udc` |
| 181 | `udc_name` | replace with `Some(String::new())` | device-only (D2) | same |
| 181 | `udc_name` | replace with `Some("xyzzy".into())` | device-only (D2) | same |
| 255 | `hidg_node` | `==` → `!=` (major) | device-only (D3) | the comparison is only reached for a `/dev/hidg*` char device; the host has none and `mknod` needs root |
| 255 | `hidg_node` | `&&` → `\|\|` | device-only (D3) | same |
| 255 | `hidg_node` | `==` → `!=` (minor) | device-only (D3) | same |
| 292 | `start_console_login` | replace with `()` | device-only (D4) | waits for `/dev/ttyGS0`, runs `systemctl`; effects are logs and a process |
| 299 | `start_console_login` | delete `!` | device-only (D4) | same |
| 303 | `start_console_login` | delete `!` | device-only (D4) | same |
| 312 | `start_console_login` | guard → `true` | device-only, log-only (D1) | both arms only pick a log line |
| 312 | `start_console_login` | guard → `false` | device-only, log-only (D1) | same |
| 551 | `Gadget::setup` | replace with `Ok(None)` | device-only (D5) | on a host without a UDC `setup` returns `Ok(None)` itself (after running `modprobe dwc2`, which a test must not do) |

After the change, the 23 survivors are exactly the last 23 rows (2 equivalent, 21 device-only). The 14 rows marked **caught** were all missed at 80c7f79 and caught at d3458da, which is the failing-first evidence for each new test. The G5 symlink case was also checked by hand: with `p.is_dir()` replaced by `true`, `rmdir_of_a_file_is_an_error_and_keeps_it` fails.

### Left for a device run

D1 to D5 as described above. A fixture root for `/sys/class/udc` and `OTG_ROLE` would make `udc_name` and the LicheeRV role logic testable on the host, but that is a production seam beyond this item. The dummy_udc qemu harness (docs/hid-gadget-emulation.md, `gadget_end_to_end_on_dummy_udc`) exercises `setup`, `hidg_node` and the real configfs, but it is not part of a cargo-mutants run.

## Re-measured 2026-12-25 (tip 9b2e5fc plus the gadget-gaps change)

Host only; nothing ran on a board, and no USB gadget behaviour is claimed.
cargo-mutants 27.1.0, `CARGO_PROFILE_DEV_DEBUG=0`, `-C --bin=tailvision`, `-j 2`, scope
`-- --bin tailvision gadget::`, files `src/gadget.rs` and `src/gadget/*.rs`. The tables above
are from b1dd22d and are obsolete: the file has since grown (hid tests, configure/rebind tests,
the e2e and sequence suites) and almost all of those 131 survivors are now caught.

### Before (tip, full run, 72 min)

| generated | caught | missed | timeout | unviable |
|---:|---:|---:|---:|---:|
| 266 | 229 | 23 | 3 | 11 |

Score caught / (caught + missed + timeout) = 229 / 255 = 90 %. (All mutants are in `src/gadget.rs`;
the `src/gadget/*.rs` test files have none worth mutating.)

### After

Not a second full run. The seams below changed only the functions touched, so I re-ran every
mutant in `first_udc|udc_name|rdev_matches|dev_major_minor|hidg_node|console_login|
start_console_login|Gadget::swipe|Gadget::setup|load_udc|write_report` (87 mutants: 60 caught,
17 missed, 3 timeout, 7 unviable) and, after a last tweak to `rdev_matches`, `rdev_matches|hidg_node`
again (6 of 6 caught). Everything outside those functions was caught or unviable before and is not
touched. Derived whole-file result: 16 missed, 3 timeout, every other mutant caught or unviable
(the seams add a few mutants, all caught, so the generated count is a little above 266).
The 7 new tests all pass and fail first against the survivors named below.

### Production changes (seams, no behaviour change)

- `first_udc(dir)`: `udc_name` reads `/sys/class/udc` through it.
- `rdev_matches(is_char, rdev, major, minor)`: the node test inside `hidg_node`.
- `console_login(tty, tries, delay, systemctl, on_path)`: the body of `start_console_login`, which
  now only passes the real `/dev/ttyGS0`, 20 x 500 ms, `systemctl` and `libcamera::on_path`.
No fault was found in production code.

### Verdict per survivor

| function (mutants) | verdict | reason / test |
|---|---|---|
| `hidg_node` `==`/`&&` on the rdev match (3 before, 1 after the first seam) | caught | `rdev_match_needs_both_major_and_minor` (also the `is_char` operand) |
| `udc_name` -> `Some("xyzzy")` / `Some("")` | caught | `first_udc_names_an_entry_of_the_directory`, `udc_name_reads_sys_class_udc` |
| `udc_name` -> `None` | device-only | equals the real answer on a host with no UDC; needs `/sys/class/udc` populated |
| `console_login`: `delete !` at both existence/PATH checks (2) | caught | `console_login_starts_the_getty_when_the_tty_exists`, `..._without_systemctl`, `..._when_the_tty_never_appears`, `..._waits_for_a_late_tty` (fake systemctl records its args) |
| `console_login` guard `st.success()` -> true/false (2) | equivalent | both arms only choose between `info!` and `warn!` |
| `start_console_login` -> `()` (1) | device-only | the wrapper only supplies `/dev/ttyGS0`, 500 ms and the real PATH; no board has the node on the host |
| `dev_major_minor` `\|` -> `^` (2) | equivalent | the operands have disjoint bits (`>>8 & 0xfff` vs `>>32 & !0xfff`; `& 0xff` vs `>>12 & 0xffffff00`), so `\|` and `^` agree for every input |
| `load_udc` -> `None` / `Some("")` / `Some("xyzzy")`, `==`→`!=` (board check), `!=`→`==` (OTG role), `&&`→`\|\|`, delete `Err` arm, three `modprobe` guards (9 missed, 1 unviable) | device-only | board detection, `/sys/class/udc`, the OTG role file, a 3 s wait and `modprobe dwc2` have no seam; needs a UDC |
| `Gadget::setup` -> `Ok(None)` | device-only | on a host without a UDC the real result is already `Ok(None)` |
| `Gadget::swipe` `/` -> `*` (1) | caught by timeout | the mutant sleeps `duration * steps`, the run hangs and is killed; `swipe_sleeps_one_step_not_the_whole_duration_per_step` documents the intent but cannot fail before the sleep ends |
| `write_report` guard `Interrupted` -> true, `==`→`!=` (2) | caught by timeout | a `WouldBlock` is swallowed in a tight loop, so the existing write tests hang |
| `load_udc` `&&`→`\|\|` (1), `Gadget::setup` `Ok(Some(Default))`, `&&`→`\|\|` (2), `swipe` `/`→`%`, `write_report` arithmetic (3) | unviable | do not compile |

Open after this change: 16 missed (9 `load_udc`, 1 `udc_name`, 1 `start_console_login`, 1 `setup`, 2
`console_login` log-only, 2 `dev_major_minor` equivalent), of which none is host-testable without a
larger refactor of `load_udc` (board and sysfs access plus sleeps).

### After 2026-12-26 (gadget-load-udc)

Production change for testability, not tried on a board: `load_udc` is now a wrapper over
`load_udc_with(board, otg_role, udc, modprobe, tries, pause)`. The wrapper passes
`board::current()`, `/proc/cviusb/otg_role`, `udc_name`, the real `modprobe dwc2`, 30 polls and
100 ms; the body, logging and call site (`Gadget::setup`) are unchanged. No fault was found.
Eight host tests in `gadget/gap_tests.rs::load_udc_tests` (temp dir for the role file, counting
closures): Lichee `host` -> `device` written; `device` -> no write; unwritable role file survives;
UDC after N polls; never appears (budget and sleeps honoured); non-Lichee skips modprobe when a UDC
exists, runs it exactly once otherwise, also when it fails or cannot start.

Re-measured with cargo-mutants 27.1.0, `-f src/gadget.rs --re load_udc -j 1`: 13 mutants, 5 caught,
1 unviable, 7 missed (before: 9 missed, 1 unviable).

| mutant | verdict |
|---|---|
| `load_udc` -> `None` / `Some("")` / `Some("xyzzy")` (3) | device-only: the wrapper only supplies the real board, `/proc/cviusb/otg_role`, 30 x 100 ms and `modprobe`; on a host without a UDC `None` is also the real answer |
| `load_udc_with` delete `Err(e)` arm (1) | equivalent: only a `warn!` is skipped |
| guard `!o.status.success()` -> true / false / delete `!` (3) | equivalent: the arm only chooses between a `warn!` and nothing |

Nothing ran on a board.
