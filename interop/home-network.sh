#!/usr/bin/env bash
# interop/home-network.sh <command...>
# Runs a command in a home network that leads nowhere: this computer is 192.168.7.2 there, and nobody else is in it.
# `unshare` and not `bwrap` as in sandbox.sh, because `bwrap` cannot add the address that a room in the home network needs.
set -euo pipefail
# shellcheck disable=SC2016
exec unshare --user --map-root-user --net --pid --fork --kill-child --mount-proc bash -c '
  set -e
  # The services of this computer listen there, and one of them looks up names outside for whoever asks.
  mount -t tmpfs tmpfs /run
  ip link set lo up
  ip link add home0 type dummy
  ip address add 192.168.7.2/24 dev home0
  ip link set home0 up
  ip route add default via 192.168.7.1

  refuse() { echo "refusing: $1" >&2; exit 3; }
  [ "$(tail -n +3 /proc/net/dev | cut -d: -f1 | tr -d " " | LC_ALL=C sort | xargs)" = "home0 lo" ] || refuse "there is another network"
  services=$(ls -A /run) && [ -z "$services" ] || refuse "the services of this computer are in reach"
  # 2 is "no such name", as in sandbox.sh.
  known=0
  getent ahosts example.com >/dev/null || known=$?
  [ $known = 2 ] || refuse "names may be looked up outside"
  exec "$@"' home-network "$@"
