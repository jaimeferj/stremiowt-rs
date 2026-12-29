#!/usr/bin/env bash
# Builds for Windows on Linux, in a container, and runs the tests there with Wine. See docs/WINDOWS.md.
#   windows/cargo.sh                       every test
#   windows/cargo.sh test -p wt-invite     any other cargo command
#   windows/cargo.sh build --release       the .exe files: target/windows/x86_64-pc-windows-gnu/
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
image=stremiowt-windows
[ $# -gt 0 ] || set -- test --workspace

"$root/windows/image.sh" "$image" "$root/windows" \
  --build-arg USER_ID="$(id -u)" --build-arg GROUP_ID="$(id -g)"

# A low priority does not reach into a container, so it gets fewer processors: what `interop/slot.sh` says, or at most 2 when
# someone may be watching a film.
cores=${CARGO_BUILD_JOBS:-$(nproc)}
if pgrep -x stremiowt >/dev/null && (( cores > 2 )); then cores=2; fi
terminal=()
[ ! -t 1 ] || terminal=(--tty)

# The source is read-only. Its own network: ports in use here are free in there.
mkdir -p "$root/target/windows"
exec docker run --rm --init --interactive "${terminal[@]}" --cpus "$cores" --env CARGO_BUILD_JOBS="$cores" --env RUST_TEST_THREADS \
  --env CARGO_PROFILE_DEV_DEBUG --env CARGO_INCREMENTAL \
  --volume "$root:$root:ro" --volume "$root/target/windows:$root/target/windows" --workdir "$root" \
  --volume stremiowt-windows-cargo:/cargo --env CARGO_TARGET_DIR="$root/target/windows" \
  "$image" nice cargo "$@"
