#!/usr/bin/env bash
# The real Stremio 5 for Windows under Wine, with a film made on the spot. See "Stremio 5 itself" in docs/WINDOWS.md.
#   interop/windows/stremio.sh             a test reaches its page and reads the clock, pauses, seeks and plays
#   interop/windows/stremio.sh COMMAND…    runs COMMAND there instead, from the root of the repository; Stremio is not started
# The first time downloads about 500 MB: Stremio, and Microsoft's WebView2, which comes with Microsoft's licence.
# What was said and seen stays in interop/out/windows/stremio/.
# WT_NATIVE_DIR and WT_SHARE, as in ../native/run.sh, for a PC that takes orders on stdin: a folder of its own, inside one that
# several computers see. The pictures are in its `shots` then.
set -euo pipefail
cd "$(dirname "$0")"
root=$(cd ../.. && pwd)
out=${WT_NATIVE_DIR:+$WT_NATIVE_DIR/shots}
out=${out:-$root/interop/out/windows/stremio}
image=stremiowt-stremio-windows
command -v node >/dev/null || { echo "needs Node.js outside the container too" >&2; exit 1; }

docker image inspect "$image" >/dev/null 2>&1 || echo "This one takes a quarter of an hour." >&2
../../windows/image.sh "$image" stremio --build-arg USER_ID="$(id -u)" --build-arg GROUP_ID="$(id -g)" \
  --label "patch=$(sha256sum < stremio/innoextract.patch | cut -c1-16)"

# The app gets its page from web.stremio.com. The container has no network, only a file socket that leads there and nowhere else.
way=$(mktemp -d)
T=$way node ../native/web-outside.mjs &
outside=$!
name=stremiowt-stremio-$$
trap 'docker rm --force "$name" >/dev/null 2>&1 || true; kill "$outside" 2>/dev/null || true; rm -rf "$way"' EXIT

light=()
if pgrep -x stremiowt >/dev/null; then light=(--cpus 2); fi
shared=()
if [ -n "${WT_SHARE:-}" ]; then shared=(--interactive --env T="$WT_NATIVE_DIR" --env HERE="$root/interop/native" --volume "$WT_SHARE:$WT_SHARE"); fi
rm -rf "$out"
mkdir -p "$out"
timeout "${LIMIT:-900}" docker run --rm --init --name "$name" --network none --add-host web.stremio.com:127.0.0.1 --shm-size 512m "${light[@]}" "${shared[@]}" \
  --volume "$root:$root:ro" --volume "$out:/out" --volume "$way:/way" --workdir "$root" \
  "$image" nice interop/windows/stremio/inside.sh "$@"
