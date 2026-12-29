#!/usr/bin/env bash
# Puts the original StremioWT and ours in the same rooms, without a network, and checks what everyone sees.
#   interop/rooms.sh                     the original with itself: the reference
#   interop/rooms.sh cs,rs rs,cs/chat    whose program each person runs, host first; of the second mix only that scenario
#   interop/rooms.sh rs rp               only ours: the time is made up, so each mix takes seconds; --real-time if not
#   interop/rooms.sh --list              the scenarios; --only TEXT runs some of them
# Each scenario leaves interop/out/rooms/<mix>/<scenario>/transcript.txt.
set -euo pipefail
cd "$(dirname "$0")"

list='' real='' options=() with=() without=()
while [ $# -gt 0 ]; do
  case $1 in
    --only | --jobs) options+=("$1" "${2-}"); [ $# = 1 ] || shift ;;
    --real-time) real=1 options+=("$1") ;;
    -*) list=1 options+=("$1") ;;
    *)
      # All of them first: what comes before a mistake may take minutes.
      [[ $1 =~ ^(cs|rs|rp)(,(cs|rs|rp))*(/[a-z_]+)?$ ]] || { echo "$1: not a mix" >&2; exit 2; }
      if [[ ${1%/*} = *cs* ]]; then with+=("$1"); else without+=("$1"); fi
      ;;
  esac
  shift
done
[ -n "$list" ] || [ $((${#with[@]} + ${#without[@]})) -gt 0 ] || with=(cs)

cargo build --quiet --package wt-interop --bin rooms
program=$(cargo metadata --format-version 1 --no-deps | sed 's/.*"target_directory":"\([^"]*\)".*/\1/')/debug/rooms
# What people keep during a room, in memory: a busy disk would hold the rooms up.
mkdir -p out/people
rooms() { SANDBOX_MEMORY=$PWD/out/people nice ./sandbox.sh "$program" "${options[@]}" "$@" || result=$?; }

result=0
if [ -n "$list" ]; then rooms; exit "$result"; fi
if [ ${#with[@]} -gt 0 ]; then
  [ -e upstream/.git ] || ./fetch-upstream.sh
  DOTNET=${DOTNET:-$(command -v dotnet || echo "$HOME/.dotnet/dotnet")}
  export DOTNET DOTNET_CLI_TELEMETRY_OPTOUT=1
  "$DOTNET" build dotnet/session -c Release --nologo -v q -o out/session
fi
if [ -n "$real" ]; then with+=("${without[@]}") without=(); fi
[ ${#with[@]} = 0 ] || rooms "${with[@]}"
# With made-up time a mix leaves thousands of ports in use for a minute, so each has a sandbox of its own.
for mix in "${without[@]}"; do rooms "$mix"; done
exit "$result"
