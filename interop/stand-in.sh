#!/usr/bin/env bash
# The whole program with a stand-in for Stremio whose page is in a real browser, without a window: docs/adr/stand-in-for-stremio.md.
#   interop/stand-in.sh             everything
#   interop/stand-in.sh cameras     only this one of interop/stand-in/
# It needs no screen, no Stremio and no network. It says nothing about speed, nor about the real Stremio.
set -euo pipefail
cd "$(dirname "$0")"
here=$PWD
if [ $# = 0 ]; then set -- cameras; fi
browser=$(stand-in/browser.sh)
target=$(cargo metadata --format-version 1 --no-deps | sed 's/.*"target_directory":"\([^"]*\)".*/\1/')
# Alone, as people get it: built together with our tests it would get features of theirs.
cargo build --quiet --package wt-app
shots=$target/stand-in
rm -rf "$shots"
mkdir -p "$shots"

work=
# If only this script is stopped, the others end first: the first process of the sandbox takes all of them with it.
sandbox=
trap '[ -z "$sandbox" ] || pkill -KILL -P "$sandbox" || kill -KILL "$sandbox" 2>/dev/null || true; wait; rm -rf "$work"' EXIT
failed=0
for test; do
  [ -f "stand-in/$test.mjs" ] || { echo "no such test: $test" >&2; exit 2; }
  # With a short name, because a socket's path has to be short.
  work=$(mktemp -d /var/tmp/stremiowt-stand-in.XXXXXX)
  mkdir "$work/home"
  mkdir -m 700 "$work/run"
  strip -o "$work/stremiowt-rs" "$target/debug/stremiowt-rs"
  printf '#!/bin/sh\nexec node "%s/stand-in/call.mjs" "$@"\n' "$here" >"$work/stremiowt-rs-call"
  chmod +x "$work/stremiowt-rs-call"
  echo "== $test"
  # Nothing of the person's session gets in, their screen least of all.
  nice timeout -k 5 180 ./sandbox.sh env -i PATH="$here/stand-in:$PATH" HOME="$work/home" XDG_RUNTIME_DIR="$work/run" T="$work" \
    HERE="$here/native" LANG=en_US.UTF-8 WT_STAND_IN=1 WT_BROWSER="$browser" SHOTS="$shots" node "stand-in/$test.mjs" 2>"$shots/$test.err" &
  sandbox=$!
  wait "$sandbox" || { failed=1; echo "== $test failed: see $shots"; cp "$work"/*.log "$shots" 2>/dev/null || true; tail -n 20 "$shots/$test.err"; }
  sandbox=
  rm -rf "$work"
done
exit "$failed"
