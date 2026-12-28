#!/usr/bin/env bash
# Rebuilds, from the original Json.cs, crates/wt-protocol/tests/golden/dotnet.tsv (real .NET 9: its Linux and Mac programs)
# and netfx.tsv (.NET Framework 4.8: its Windows program, with Microsoft's source of the serializer).
set -euo pipefail
cd "$(dirname "$0")"
[ -d upstream ] || ./fetch-upstream.sh
dotnet=${DOTNET:-$(command -v dotnet || echo "$HOME/.dotnet/dotnet")}
./fetch-netfx.sh
sealed() { bwrap --dev-bind / / --unshare-net --unshare-pid --proc /proc --die-with-parent "$dotnet" "$@"; }
to=../crates/wt-protocol/tests/golden
"$dotnet" build dotnet/golden -c Release --nologo -v q -o out/golden
"$dotnet" build dotnet/netfx -c Release --nologo -v q -o out/netfx
sealed out/golden/golden.dll > $to/dotnet.tsv.new
sealed out/netfx/netfx.dll $to/dotnet.tsv.new > $to/netfx.tsv.new
mv $to/dotnet.tsv{.new,}
mv $to/netfx.tsv{.new,}
