#!/usr/bin/env bash
# Rebuilds crates/wt-invite/tests/golden/dotnet.tsv: what the original Invite.cs makes and reads, on real .NET 9.
set -euo pipefail
cd "$(dirname "$0")"
[ -e upstream/.git ] || ./fetch-upstream.sh
dotnet=${DOTNET:-$(command -v dotnet || echo "$HOME/.dotnet/dotnet")}
golden=../crates/wt-invite/tests/golden
"$dotnet" build dotnet/invite -c Release --nologo -v q -o out/invite
mkdir -p "$golden"
bwrap --dev-bind / / --unshare-net --unshare-pid --proc /proc --die-with-parent "$dotnet" out/invite/invite.dll > "$golden/dotnet.tsv.new"
mv "$golden/dotnet.tsv"{.new,}
