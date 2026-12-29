#!/usr/bin/env bash
# Puts the original StremioWT and ours in the same rooms, without a network, and checks what everyone sees.
#   interop/rooms.sh                     the original with itself: the reference
#   interop/rooms.sh cs,rs rs,cs rs,rs   whose program each person runs, host first
#   interop/rooms.sh --list              the scenarios; --only TEXT runs some of them
# Each scenario leaves interop/out/rooms/<mix>/<scenario>/transcript.txt.
set -euo pipefail
cd "$(dirname "$0")"
[ -e upstream/.git ] || ./fetch-upstream.sh
DOTNET=${DOTNET:-$(command -v dotnet || echo "$HOME/.dotnet/dotnet")}
export DOTNET DOTNET_CLI_TELEMETRY_OPTOUT=1
"$DOTNET" build dotnet/session -c Release --nologo -v q -o out/session
cargo build --quiet --package wt-interop --bin rooms

# Even its data directory is out of reach, should this machine have one.
hide=()
real=${XDG_DATA_HOME:-$HOME/.local/share}/StremioWT
[ -d "$real" ] && hide=(--tmpfs "$real")

# What people keep during a room, in memory: a busy disk would hold the rooms up.
mkdir -p out/people

exec nice bwrap --dev-bind / / --unshare-net --unshare-pid --proc /proc --die-with-parent "${hide[@]}" \
  --tmpfs "$PWD/out/people" \
  "$(cargo metadata --format-version 1 --no-deps | sed 's/.*"target_directory":"\([^"]*\)".*/\1/')/debug/rooms" "$@"
