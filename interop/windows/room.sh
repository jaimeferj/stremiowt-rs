#!/usr/bin/env bash
# The original's real Windows program, StremioWT.exe, in a room under Wine. See "On Windows" in docs/INTEROP.md.
#   interop/windows/room.sh                  it hosts and a second one joins; checks that they see and hear each other
#   interop/windows/room.sh ours             it and ours, built for Windows, each as the host once; checks what both see and play
#   interop/windows/room.sh beside           it and our whole program on one computer, installed, opened and removed next to each other
#   interop/windows/room.sh guest COMMAND…   it hosts and COMMAND joins, with the invite in $INVITE
#   interop/windows/room.sh host COMMAND…    COMMAND hosts, says "INVITE WT-…" on a line, and the original joins
# COMMAND runs from the root of the repository, in a container like the original's: `wine x.exe`, or a Linux program built in there.
# Its result is the result. What everyone said stays in interop/out/windows/.
set -euo pipefail
cd "$(dirname "$0")/.."
root=$(cd .. && pwd)
mode=${1:-both}
case $mode in
  both | ours | beside) ;;
  guest | host) shift; [ $# -gt 0 ] || { echo "$mode: which command?" >&2; exit 2; } ;;
  *) sed -n '2,9s/^# \?//p' windows/room.sh >&2; exit 2 ;;
esac

[ -e upstream/.git ] || ./fetch-upstream.sh
dotnet=${DOTNET:-$(command -v dotnet || echo "$HOME/.dotnet/dotnet")}
export DOTNET_CLI_TELEMETRY_OPTOUT=1
out=$PWD/out/windows
"$dotnet" build upstream/src/StremioWT.csproj -c Release --nologo -v q -o "$out" "-p:BaseIntermediateOutputPath=$out/obj/"

# Also makes the image that this one starts from.
build=(--version)
if [ "$mode" = ours ]; then build=(build --quiet --package wt-interop --bin windows); fi
if [ "$mode" = beside ]; then
  build=(build --quiet --package wt-app --package wt-invite --package wt-interop
    --bin stremiowt-rs --bin stremio --example without-stremio --example fake-cloudflared)
fi
../windows/cargo.sh "${build[@]}" >/dev/null
image=stremiowt-interop-windows
../windows/image.sh "$image" windows

light=()
if pgrep -x stremiowt >/dev/null; then light=(--cpus 2); fi

# A network without a way out: not to the Internet, and not to this machine, where somebody's room may be open.
net=stremiowt-interop-$$
docker network create --internal --opt com.docker.network.bridge.gateway_mode_ipv4=isolated "$net" >/dev/null
trap 'docker rm --force "$net-host" "$net-guest" "$net-ours" >/dev/null 2>&1; docker network rm "$net" >/dev/null' EXIT

# pc NAME [docker options] -- COMMAND…
pc() {
  local name=$1 options=()
  shift
  while [ "$1" != -- ]; do options+=("$1"); shift; done
  shift
  docker run --detach --init --name "$net-$name" --network "$net" "${light[@]}" "${options[@]}" \
    --volume "$root:$root:ro" --workdir "$root" "$image" nice "$@" >/dev/null
  docker logs --follow "$net-$name" > "$out/$name.log" 2>&1 &
}
said() { grep -qF "$2" "$out/$1.log"; }
running() { [ "$(docker inspect --format '{{.State.Running}}' "$net-$1")" = true ]; }
# wait_for SECONDS NAME TEXT
wait_for() {
  for _ in $(seq "$1"); do
    if said "$2" "$3"; then return; fi
    running "$2" || break
    sleep 1
  done
  said "$2" "$3" && return
  echo "FAILED: the $2 never said \"$3\". What they said:" >&2
  tail -n 40 "$out"/*.log >&2
  exit 1
}

original=interop/windows/pc.sh
rm -f "$out"/{host,guest,ours}.log
if [ "$mode" = ours ]; then
  pc ours -- $original ours wine target/windows/x86_64-pc-windows-gnu/debug/windows.exe
  result=$(docker wait "$net-ours")
  sed -n '/^\(ok  \|FAIL\) /,/^log: /{/^log: /!p}' "$out/ours.log" | tr -d '\r'
  [ "$result" = 0 ] || echo "What everyone saw is in interop/out/windows/ours.log" >&2
  exit "$result"
fi
if [ "$mode" = beside ]; then
  pc ours -- $original ours interop/windows/beside.sh
  result=$(docker wait "$net-ours")
  sed '/^log: /d' "$out/ours.log"
  exit "$result"
fi
if [ "$mode" = host ]; then pc host -- "$@"; else pc host -- $original --test-host --lan; fi
wait_for 120 host "INVITE WT-"

# Without a router on the network, the original offers 127.0.0.1, and as a guest it refuses that address.
address=$(docker inspect --format "{{(index .NetworkSettings.Networks \"$net\").IPAddress}}" "$net-host")
code=$(sed -n 's/.*INVITE WT-\([A-Za-z0-9_-]*\).*/\1/p' "$out/host.log" | head -n 1 | tr '_-' '/+')
while [ $((${#code} % 4)) != 0 ]; do code+==; done
invite=WT-$(base64 -d <<< "$code" | sed "s/127\.0\.0\.1/$address/" | base64 -w 0 | tr '/+' '_-' | tr -d =)

if [ "$mode" = guest ]; then pc guest --env "INVITE=$invite" -- "$@"; else pc guest -- $original --test-join "$invite"; fi

if [ "$mode" = both ]; then
  wait_for 120 guest "CHAT Hote-Windows : hello from Windows"
  wait_for 30 host "CHAT Ami-Windows : hello from Windows"
  for name in host guest; do
    wait_for 10 $name "sealed: "
    wait_for 10 $name "page: has the original's script"
    wait_for 10 $name "MEMBRES Hote-Windows, Ami-Windows"
  done
  echo "both are in the room, and each got the other's message"
else
  result=$(docker wait "$net-$mode")
  cat "$out/$mode.log"
  exit "$result"
fi
