#!/bin/bash
# interop/native/run.sh <command...>
# Runs a command inside Stremio's own Flatpak, sealed: private home, runtime directory, session bus and screen; no network, no
# sound, no shared memory. Nothing in there can reach the Stremio, the room or the profile of whoever uses this computer.
# The only way out is a file socket that leads to web.stremio.com, for Stremio's own page.
#   interop/native/run.sh bash /path/to/interop/native/check.sh     proves the isolation: run it first
#   interop/native/film.sh, interop/native/beside/run.sh            the real crate with the real app
#   interop/native/proof.sh                                         the whole program, in rooms with others
# WT_SHARE: a folder that the inside sees too, for several sandboxes that have to reach each other.
# WT_POLITE: empty for a run that must not wait behind the other programs of this computer, because it measures.
# Screenshots: write the wanted path to $T/shot.req, wait for <path>.done.
set -u
HERE=$(cd "$(dirname "$0")" && pwd)
export T=${WT_NATIVE_DIR:-/tmp/stremiowt-rs-native}
mkdir -p "$T"/{run,home,data,config,cache,shots} && chmod 700 "$T" "$T/run" && cd "$T" || exit 2
env -u DBUS_SESSION_BUS_ADDRESS XDG_RUNTIME_DIR="$T/run" XDG_DATA_HOME="$T/data" XDG_CONFIG_HOME="$T/config" XDG_CACHE_HOME="$T/cache" \
  FLATPAK_USER_DIR="$HOME/.local/share/flatpak" REALHOME="$HOME" HOME="$T/home" HERE="$HERE" \
  ${WT_POLITE-nice -n 15 ionice -c3} timeout "${LIMIT:-300}" dbus-run-session -- bash "$HERE/sealed.sh" "$@" 2>"$T/session.err"
