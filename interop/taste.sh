#!/usr/bin/env bash
# Rebuilds crates/wt-roulette/tests/golden from the original's roulette, compiled unchanged, over invented data.
# Everything of the original runs without a network (docs/INTEROP.md).
set -euo pipefail
cd "$(dirname "$0")"
[ -d upstream ] || ./fetch-upstream.sh
dotnet=${DOTNET:-$(command -v dotnet || echo "$HOME/.dotnet/dotnet")}
export DOTNET_CLI_TELEMETRY_OPTOUT=1 TZ=Europe/Madrid
golden=$PWD/../crates/wt-roulette/tests/golden
sealed() { bwrap --dev-bind / / --unshare-net --unshare-pid --proc /proc --die-with-parent "$@"; }
[ "$(sealed ip -brief addr | awk '{print $1}')" = lo ] || { echo "the sandbox has a network" >&2; exit 1; }

"$dotnet" build dotnet/taste -c Release --nologo -v q -o out/taste
python3 dotnet/taste/data.py "$golden"
home=$(mktemp -d)
trap 'rm -rf "$home"' EXIT
original() { mkdir -p "$home/$1"; XDG_DATA_HOME=$home/$1 sealed "$dotnet" out/taste/taste.dll "${@:2}"; }

original cases cases "$golden/catalog.tsv" > out/taste.tsv.new
mv out/taste.tsv.new "$golden/taste.tsv"
# The scenes run in real time, side by side; the longest takes a minute and a quarter.
jobs=()
for scene in "$golden"/scenes/*.tsv; do
  name=$(basename "$scene" .tsv)
  original "$name" replay "$golden/catalog.tsv" "$scene" > "out/$name.new" & jobs+=($!)
done
for job in "${jobs[@]}"; do wait "$job"; done
mkdir -p "$golden/played"
for scene in "$golden"/scenes/*.tsv; do name=$(basename "$scene" .tsv); mv "out/$name.new" "$golden/played/$name.tsv"; done
