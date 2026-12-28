#!/usr/bin/env bash
# Rebuilds crates/wt-protocol/tests/golden/dotnet.tsv from the original Json.cs and real .NET 9.
set -euo pipefail
cd "$(dirname "$0")"
[ -d upstream ] || ./fetch-upstream.sh
dotnet=${DOTNET:-$(command -v dotnet || echo "$HOME/.dotnet/dotnet")}
"$dotnet" build dotnet/golden -c Release --nologo -v q -o out/golden
bwrap --dev-bind / / --unshare-net --unshare-pid --proc /proc --die-with-parent "$dotnet" out/golden/golden.dll > ../crates/wt-protocol/tests/golden/dotnet.tsv.new
mv ../crates/wt-protocol/tests/golden/dotnet.tsv{.new,}
