#!/usr/bin/env bash
# The original and our program installed on the same made-up computer, in both orders. See "Next to each other" in docs/INTEROP.md.
#   interop/side-by-side.sh              builds both
#   interop/side-by-side.sh PROGRAM      with ours already built
# The original's installer and program are the real ones. What they say stays in interop/out/side-by-side/.
set -euo pipefail
ours=${1:+$(realpath "$1")}
cd "$(dirname "$0")"
[ -e upstream/.git ] || ./fetch-upstream.sh
dotnet=${DOTNET:-$(command -v dotnet || echo "$HOME/.dotnet/dotnet")}
# Avalonia, its window library, also reports from whoever builds with it.
export DOTNET_CLI_TELEMETRY_OPTOUT=1 AVALONIA_TELEMETRY_OPTOUT=1
out=$PWD/out/linux
# As its author builds it, in .github/workflows/linux-test.yml.
nice "$dotnet" publish upstream/linux/StremioWT.Linux.csproj -c Release -r linux-x64 --self-contained true -p:PublishSingleFile=true \
  -p:IncludeNativeLibrariesForSelfExtract=true -p:EnableCompressionInSingleFile=true --nologo -v q -m:2 -o "$out" "-p:BaseIntermediateOutputPath=$out/obj/"
if [ -z "$ours" ]; then
  nice cargo build --quiet --package wt-app
  ours=$(cargo metadata --format-version 1 --no-deps | sed 's/.*"target_directory":"\([^"]*\)".*/\1/')/debug/stremiowt-rs
fi
# Its installer downloads this file from Stremio. The Stremio app has the same one.
server=${SERVER_JS:-$(flatpak info --show-location com.stremio.Stremio)/files/libexec/stremio/server.js}
[ -s "$server" ] || { echo "no server.js of Stremio: say where in SERVER_JS" >&2; exit 2; }
node=$(node -p process.execPath)

said=$PWD/out/side-by-side
rm -rf "$said"
mkdir -p "$said"

# The original's FindBrowser looks here before /snap/bin. Give it the stand-in even on a machine with a browser installed.
browser=/snap/bin/chromium
for path in /usr/{bin,local/bin}/{google-chrome,google-chrome-stable,chromium,chromium-browser,microsoft-edge,microsoft-edge-stable,brave-browser,vivaldi}; do
  if [ -f "$path" ]; then browser=$(realpath "$path"); break; fi
done

# The system's programs and nothing else of this computer: no home, no session, no network.
exec nice bwrap --ro-bind / / --dev /dev --proc /proc --unshare-user --unshare-net --unshare-pid --unshare-ipc --die-with-parent --new-session \
  --tmpfs /home --tmpfs /root --tmpfs /run --tmpfs /tmp --tmpfs /var/tmp --tmpfs /mnt --tmpfs /media --tmpfs /opt --tmpfs /snap \
  --ro-bind upstream/linux/install.sh /opt/original/install.sh --ro-bind "$out/StremioWT" /opt/original/StremioWT-linux-x64 \
  --ro-bind "$server" /opt/original/server.js --ro-bind "$ours" /opt/ours/stremiowt-rs --ro-bind "$node" /opt/bin/node \
  --ro-bind windows/page.py /opt/test/page.py --ro-bind side-by-side /opt/side-by-side --ro-bind side-by-side/commands/chromium "$browser" \
  --bind "$said" /opt/said \
  --clearenv --setenv PATH /opt/side-by-side/commands:/opt/bin:/usr/bin --setenv USER ana --setenv LANG C.UTF-8 --chdir / \
  /opt/side-by-side/inside.sh
