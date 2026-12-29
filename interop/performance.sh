#!/usr/bin/env bash
# Measures the whole program as it is released: size, start, memory, processor, wake-ups, and from a pause to the others' pages.
#   interop/performance.sh                 builds the program of this folder first
#   interop/performance.sh PROGRAM         measures a program that is already built
#   interop/performance.sh [PROGRAM] --size           only the size, which needs no quiet computer
#   --runs 5 --seconds 20 --starts 20 --pauses 10     how often and how long; these are the usual ones, about 13 minutes
# Fails when the program is bigger than its limit. The other numbers have none: they depend on what else the computer does.
# docs/PERFORMANCE.md says what the numbers mean. The machine should have nothing else to do.
#
# Everybody gets a home of their own and a Stremio that is not real. The network is made up, see home-network.sh.
set -euo pipefail
if [ -z "${STREMIOWT_SLOT-}" ] && [ "${1-}" != --size ] && [ "${2-}" != --size ]; then
  exec "$(dirname "$0")/slot.sh" "$(realpath "$0")" "$@"
fi
limit=25000000
program=
if [ $# -gt 0 ] && [ "${1#--}" = "$1" ]; then
  program=$(realpath "$1")
  shift
fi
cd "$(dirname "$0")"
target=$(cargo metadata --format-version 1 --no-deps | sed 's/.*"target_directory":"\([^"]*\)".*/\1/')
if [ -z "$program" ]; then
  # Alone: built together with our tests it would get features of theirs.
  cargo build --quiet --release --package wt-app
  program=$target/release/stremiowt-rs
fi

# On the disk, as an installed program is, and with a short name, because a socket's path has to be short.
work=$(mktemp -d /var/tmp/stremiowt-performance.XXXXXX)
# If only this script is stopped, the others end first: the first process of their network takes all of them with it. Before there is one,
# the script that makes the network ends.
network=
trap '[ -z "$network" ] || pkill -KILL -P "$network" || kill -KILL "$network" 2>/dev/null || true; wait; rm -rf "$work"' EXIT

echo "$(sed -n 's/^model name\s*: //p' /proc/cpuinfo | head -1), $(nproc) threads, Linux $(uname -r)"
strip -o "$work/stripped" "$program"
mb() { stat -c %s "$1" | awk '{ printf "%.1f MB (%d bytes)", $1 / 1e6, $1 }'; }
echo "Size: $(mb "$program"), stripped $(mb "$work/stripped")"
size=$(stat -c %s "$work/stripped")
rm "$work/stripped"
fits() { [ "$size" -le "$limit" ] || { echo "Bigger than its limit of $limit bytes, see docs/PERFORMANCE.md." >&2; return 1; }; }
if [ "${1:-}" = --size ]; then
  fits
  exit
fi
cargo build --quiet --package wt-interop --bin performance

# From here on quick commands wait (`slot.sh --beside`), or they would be in the numbers. Always after the turn for something heavy, never before.
exec 8> /tmp/stremiowt-rs-beside
flock 8

# The Stremio that is not real answers this at once. The real one's time comes on top of the start.
ours=(--program "$program" --dir "$work")
if command -v flatpak > /dev/null && flatpak info com.stremio.Stremio > /dev/null 2>&1; then
  info=$(for _ in {1..11}; do
    begin=${EPOCHREALTIME/[.,]/}
    flatpak info --show-ref com.stremio.Stremio > /dev/null
    echo $((${EPOCHREALTIME/[.,]/} - begin))
  done | sort -n | awk 'NR == 6 { print $1 / 1000 }')
  echo "flatpak info: $info ms, the median of 11"
  ours+=(--flatpak "$info")
else
  echo "No Stremio from Flathub to ask for: the start is not compared with its aim."
fi
echo

./home-network.sh "$target/debug/performance" "$@" "${ours[@]}" 8>&- &
network=$!
wait "$network"
fits
