#!/bin/bash
# Serves the real setup console (src/setup_console.rs, host-built unit-test
# binary) on the pty slave $1, with the fakes first on PATH and state in $2.
# $3 = "nonet": run it in an empty network namespace (no route to the
# Internet, so a join answers "internet": false), dropped back to this uid.
set -eu
tty="$1"; state="$2"; mode="${3:-net}"
here="$(cd "$(dirname "$0")" && pwd)"
: "${TV_TEST_BIN:?path of the tailvision unit-test binary}"
envs=(env -i "HOME=$HOME" "TMPDIR=$TMPDIR" "TV_STATE=$state" "TV_SETUP_TTY=$tty"
      "TAILVISION_NETMGR_SHIM_DNS_CONF=$state/dns.conf" "RUST_LOG=info"
      "PATH=$here/fakes:/usr/local/bin:/usr/bin:/bin")
cmd=("$TV_TEST_BIN" setup_console::tests::serve_on_external_pty --exact --ignored --nocapture)
if [ "$mode" = nonet ]; then
  exec sudo -n unshare -n /usr/bin/setpriv --reuid="$(id -u)" --regid="$(id -g)" --clear-groups \
    "${envs[@]}" "${cmd[@]}"
fi
exec "${envs[@]}" "${cmd[@]}"
