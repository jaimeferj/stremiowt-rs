#!/bin/bash
# interop/native/proof.sh [host] [guest] [both]: that stage 2 works. The program itself, as people get it, with the real Stremio,
# in rooms with others; all parts without a name.
#   host    ours hosts, and the guest has the original's program (its session in C#, with a player that keeps time)
#   guest   the original hosts, and the guest has ours
#   both    two of ours, each with a real Stremio of its own
# Everybody has a computer of their own, without a network: ours in the sandbox of run.sh, the original in bwrap. Between them
# are file sockets in the place of the tunnel, so the tunnel itself is not proven here. Ends with 0 only if everything was as
# expected. Takes about five minutes for each part. Needs the .NET 9 SDK and, the first time, ffmpeg.
set -eu
export HERE=$(cd "$(dirname "$0")" && pwd)
export BASE=${WT_PROOF_DIR:-/tmp/stremiowt-rs-proof} LENGTH=600000
export CLIPS=$BASE/clips
export DOTNET=${DOTNET:-$(command -v dotnet || echo "$HOME/.dotnet/dotnet")} DOTNET_CLI_TELEMETRY_OPTOUT=1
mkdir -p "$CLIPS"
clip() { [ -s "$CLIPS/$1.mp4" ] || { nice ffmpeg -v error -y -f lavfi -i "$2=size=640x360:rate=25:duration=$((LENGTH / 1000))" \
  -vf "drawtext=text='$1  %{pts\:hms}':fontsize=48:fontcolor=white:box=1:boxcolor=black:x=20:y=20" \
  -c:v libx264 -preset veryfast -pix_fmt yuv420p -g 25 -movflags +faststart "$CLIPS/$1.part.mp4" && mv "$CLIPS/$1.part.mp4" "$CLIPS/$1.mp4"; }; }
clip a testsrc2; clip b smptehdbars
cd "$HERE/.."
[ -e upstream/.git ] || ./fetch-upstream.sh
built=$(nice "$DOTNET" build dotnet/session -c Release --nologo -v q -o out/session 2>&1) || { echo "$built"; exit 1; }
cd .. && nice cargo build -q --release -p wt-app && nice cargo build -q -p wt-interop --bin original
target=$(cargo metadata --format-version 1 --no-deps | sed 's/.*"target_directory":"\([^"]*\)".*/\1/')
export ORIGINAL=$target/debug/original OURS=$target/release/stremiowt-rs
exec node "$HERE/proof/proof.mjs" "$@"
