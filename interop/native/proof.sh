#!/bin/bash
# interop/native/proof.sh [host] [guest] [both] [requests] [pass]: that stage 2 works. The program itself, as people get it, with the real Stremio,
# in rooms with others; the first three parts without a name.
#   host    ours hosts, and the guest has the original's program (its session in C#, with a player that keeps time)
#   guest   the original hosts, and the guest has ours
#   both    two of ours, each with a real Stremio of its own
#   requests  the same two where no WebSocket gets through, so that they talk in numbered requests
#   pass    the same two pass the role of the host to each other in the middle of a film
# Or, by itself, one that measures, on a computer that does nothing else:
#   numbers a film from its start to its end, with and without us (proof/numbers.mjs). About half an hour
#   apart   three of ours, how far apart their players are after what a person does, and that nobody keeps a speed of ours
#           (proof/apart.mjs). Six minutes, with the small film
# Everybody has a computer of their own, without a network: ours in the sandbox of run.sh, the original in ../sandbox.sh. Between them
# are file sockets in the place of the tunnel, so the tunnel itself is not proven here. Ends with 0 only if everything was as
# expected. Takes about four minutes for each part. Needs ffmpeg the first time and, where somebody has the original, the .NET 9 SDK.
set -eu
export HERE=$(cd "$(dirname "$0")" && pwd)
export BASE=${WT_PROOF_DIR:-/tmp/stremiowt-rs-proof} LENGTH=600000 DIRECTOR=proof.mjs
# Small films, because only where they are matters. The picture rate is that of most films, so that no length is a whole number of
# milliseconds: Stremio's core is particular about that. Both are in the name of the folder, for films stay there and are used again.
export CLIPS=$BASE/clips-100k-24000-1001
picture=320x180:rate=24000/1001 over= letters=24 quality=(-g 25 -b:v 100k -maxrate 150k -bufsize 200k)
if [ "${1:-}" = numbers ]; then
  # As a film is: full HD, 24 pictures a second, and noise, so that there is something to decode.
  export LENGTH=${LENGTH_OF_FILM:-240000} DIRECTOR=numbers.mjs WT_POLITE=
  CLIPS=$BASE/film-$LENGTH
  picture=1920x1080:rate=24 over=noise=alls=12:allf=t, letters=48 quality=(-g 48 -b:v 6M -maxrate 9M -bufsize 12M)
fi
[ "${1:-}" != apart ] || export DIRECTOR=apart.mjs WT_POLITE=
export DOTNET=${DOTNET:-$(command -v dotnet || echo "$HOME/.dotnet/dotnet")} DOTNET_CLI_TELEMETRY_OPTOUT=1
mkdir -p "$CLIPS"
clip() {
  [ -s "$CLIPS/$1.mp4" ] && return
  local time=duration=$((LENGTH / 1000))
  nice ffmpeg -v error -y -f lavfi -i "$2=size=$picture:$time" -f lavfi -i "sine=220:$time" \
    -vf "${over}drawtext=text='$1  %{pts\:hms}':fontsize=$letters:fontcolor=white:box=1:boxcolor=black:x=20:y=20" \
    -c:v libx264 -preset veryfast "${quality[@]}" -pix_fmt yuv420p -c:a aac -movflags +faststart "$CLIPS/$1.part.mp4"
  mv "$CLIPS/$1.part.mp4" "$CLIPS/$1.mp4"
}
clip a testsrc2; clip b smptehdbars
cd "$HERE/../.."
nice cargo build -q --release -p wt-app
case " ${*:-host guest both} " in
  # Only where somebody has the original.
  *' host '* | *' guest '* | *-host\ * | *-guest\ * | *' original '* | *' numbers '*)
    [ -e interop/upstream/.git ] || interop/fetch-upstream.sh
    built=$(cd interop && nice "$DOTNET" build dotnet/session -c Release --nologo -v q -o out/session 2>&1) || { echo "$built"; exit 1; }
    nice cargo build -q -p wt-interop --bin original ;;
esac
target=$(cargo metadata --format-version 1 --no-deps | sed 's/.*"target_directory":"\([^"]*\)".*/\1/')
export ORIGINAL=$target/debug/original OURS=$target/release/stremiowt-rs
exec node "$HERE/proof/$DIRECTOR" "$@"
