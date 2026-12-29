#!/usr/bin/env bash
# Measures the whole program as it is released: size, start, memory, processor, wake-ups, and from a pause to the others' pages.
#   interop/performance.sh                 builds the program of this folder first
#   interop/performance.sh PROGRAM         measures a program that is already built
#   interop/performance.sh [PROGRAM] --size           only the size, which needs no quiet computer
#   --runs 5 --seconds 20 --starts 20 --pauses 10     how often and how long; these are the usual ones, about 13 minutes
# Fails when the program is bigger than its limit. The other numbers have none: they depend on what else the computer does.
# docs/PERFORMANCE.md says what the numbers mean. The machine should have nothing else to do.
#
# Everybody gets a home of their own and a Stremio that is not real. The network is one that leads nowhere: `unshare` and not
# `bwrap` as in the other scripts, because `bwrap` cannot add the address that a room in the home network needs.
set -euo pipefail
limit=15000000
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
trap 'rm -rf "$work"' EXIT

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

unshare --user --map-root-user --net --pid --fork --kill-child --mount-proc bash -c '
  ip link set lo up
  ip link add home0 type dummy
  ip address add 192.168.7.2/24 dev home0
  ip link set home0 up
  ip route add default via 192.168.7.1
  exec "$@"' performance "$target/debug/performance" "$@" "${ours[@]}"
fits
