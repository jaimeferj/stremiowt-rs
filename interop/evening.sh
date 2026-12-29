#!/usr/bin/env bash
# The smoke test: two people spend an evening with the whole program, each with a Stremio that is not real.
#   interop/evening.sh              builds the program of this folder first
#   interop/evening.sh PROGRAM      takes one that is already built
# It needs no screen, no Stremio and no network, and says nothing about speed.
set -euo pipefail
program=
if [ $# -gt 0 ]; then program=$(realpath "$1"); fi
cd "$(dirname "$0")"
target=$(cargo metadata --format-version 1 --no-deps | sed 's/.*"target_directory":"\([^"]*\)".*/\1/')
if [ -z "$program" ]; then
  # Alone, as people get it: built together with our tests it would get features of theirs.
  cargo build --quiet --package wt-app
  program=$target/debug/stremiowt-rs
fi
cargo build --quiet --package wt-interop --bin evening

# With a short name, because a socket's path has to be short.
work=$(mktemp -d /var/tmp/stremiowt-evening.XXXXXX)
# If only this script is stopped, the others end first: the first process of their network takes all of them with it. Before there is one,
# the script that makes the network ends.
network=
trap '[ -z "$network" ] || pkill -KILL -P "$network" || kill -KILL "$network" 2>/dev/null || true; wait; rm -rf "$work"' EXIT
# Everybody gets a copy, and most of it is there for a debugger.
strip -o "$work/program" "$program"
nice ./home-network.sh "$target/debug/evening" "$work/program" "$work" &
network=$!
wait "$network"
