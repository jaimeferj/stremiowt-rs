#!/usr/bin/env bash
# Builds for Windows on Linux, in a container, and runs the tests there with Wine. See docs/WINDOWS.md.
#   windows/cargo.sh                       every test
#   windows/cargo.sh test -p wt-invite     any other cargo command
#   windows/cargo.sh build --release       the .exe files: target/windows/x86_64-pc-windows-gnu/
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
image=stremiowt-windows
[ $# -gt 0 ] || set -- test --workspace

docker image inspect "$image" >/dev/null 2>&1 || echo "First time: making the image takes a few minutes." >&2
# Quick when nothing changed. Says nothing unless it fails.
if ! log=$(docker build --tag "$image" \
  --build-arg USER_ID="$(id -u)" --build-arg GROUP_ID="$(id -g)" "$root/windows" 2>&1); then
  echo "$log" >&2
  exit 1
fi

# Someone may be watching a film on this machine.
light=()
if pgrep -x stremiowt >/dev/null; then
  light=(--cpus 2 --env CARGO_BUILD_JOBS=2)
fi
terminal=()
[ ! -t 1 ] || terminal=(--tty)

# The source is read-only. Its own network: ports in use here are free in there.
mkdir -p "$root/target/windows"
exec docker run --rm --init --interactive "${terminal[@]}" "${light[@]}" \
  --volume "$root:$root:ro" --volume "$root/target/windows:$root/target/windows" --workdir "$root" \
  --volume stremiowt-windows-cargo:/cargo --env CARGO_TARGET_DIR="$root/target/windows" \
  "$image" nice cargo "$@"
