#!/usr/bin/env bash
# interop/sandbox.sh <command...>
# Runs a command without a network: only 127.0.0.1 exists, and it is empty. Everything of the original runs through here.
set -euo pipefail

# Even its data directory is out of reach, should this machine have one.
hide=()
real=${XDG_DATA_HOME:-$HOME/.local/share}/StremioWT
if [ -d "$real" ]; then hide=(--tmpfs "$real"); fi
# A folder to have in memory instead of on the disk.
if [ -n "${SANDBOX_MEMORY:-}" ]; then hide+=(--tmpfs "$SANDBOX_MEMORY"); fi

# Without /run too: the system's services listen there on file sockets, which need no network, and systemd-resolved would
# look up names outside for whoever asks.
# shellcheck disable=SC2016
exec bwrap --dev-bind / / --unshare-net --unshare-pid --proc /proc --die-with-parent --tmpfs /run "${hide[@]}" \
  --unsetenv XDG_RUNTIME_DIR --unsetenv DBUS_SESSION_BUS_ADDRESS bash -c '
  refuse() { echo "refusing: $1" >&2; exit 3; }
  [ "$(tail -n +3 /proc/net/dev | cut -d: -f1 | tr -d " ")" = lo ] || refuse "the sandbox has a network"
  [ -z "$(ls -A /run)" ] || refuse "the services of this computer are in reach"
  # 2 is "no such name". Anything else is an address, or a check that did not work.
  getent ahosts example.com >/dev/null; [ $? = 2 ] || refuse "names may be looked up outside"
  exec "$@"' sandbox "$@"
