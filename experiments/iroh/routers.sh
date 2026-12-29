#!/usr/bin/env bash
# Runs the test program behind simulated home routers, inside network namespaces of its own: nothing here touches the
# machine's network, needs root or reaches the Internet.
#
#   routers.sh <host's router> <guest's router> [event] [seconds]
#
# Routers:  open    a public address, no router
#           keeps   same outside port for every destination (most home routers)
#           changes another outside port for every destination (some companies, many mobile networks)
#           double  a home router behind a provider's one, both "keeps"
#           noudp   a network that only lets TCP out
# Event, 10 s after the guest is in:
#           direct-lost  the guest's router stops passing UDP, except to the meeting server
#           udp-lost     the guest's router stops passing UDP at all
#           relay-lost   the meeting server disappears
#           renumber     the guest's router forgets its connections and uses another public address
#           cut          nothing gets through for 5 s
# RELAY=no tries without a meeting server, RELAY=blind with one that can't tell anybody their public address. HOST_OPTIONS and GUEST_OPTIONS go to the test program as they are.
set -euo pipefail

if [ "${1:-}" != inside ]; then
    here=$(cd "$(dirname "$0")" && pwd)
    probe=${PROBE:-$here/target/release/wt-direct-probe}
    [ -x "$probe" ] || { echo "build it first: cargo build --release" >&2; exit 1; }
    exec unshare -Urnm --kill-child --pid --fork --mount-proc "$here/routers.sh" inside "$probe" "$@"
fi
shift
probe=$1 host_router=$2 guest_router=$3 event=${4:-none} seconds=${5:-30}
[ "$event" = none ] || [ "$seconds" -ge 40 ] || seconds=40

mount -t tmpfs none /run
mkdir /run/netns /run/out
ip link set lo up

# The "Internet" is one switch. The addresses are only public ones to look at: they exist in here and nowhere else.
ip netns add inet
ip -n inet link add sw type bridge
ip -n inet link set sw up
ip -n inet link set lo up

# to_inet <namespace> <address> <delay each way>
to_inet() {
    ip -n "$1" link add wan type veth peer name "$1" netns inet
    ip -n inet link set "$1" master sw up
    ip -n "$1" addr add "$2/24" dev wan
    ip -n "$1" link set wan up
    ip netns exec "$1" tc qdisc add dev wan root netem delay "$3"
    ip netns exec inet tc qdisc add dev "$1" root netem delay "$3"
}

# router <namespace> <kind of nat>
router() {
    local how=""
    [ "$2" = changes ] && how="random,fully-random"
    ip netns exec "$1" sysctl -qw net.ipv4.ip_forward=1
    ip netns exec "$1" nft -f - <<EOF
table ip nat {
    chain post { type nat hook postrouting priority 100; oifname "wan" masquerade $how; }
}
table inet filter {
    chain extra { }
    chain passing {
        type filter hook forward priority 0; policy drop;
        jump extra
        iifname "lan" accept
        ct state established,related accept
    }
    chain arriving { type filter hook input priority 0; policy accept; iifname "wan" ct state new drop; }
}
EOF
}

# side <host|guest> <kind> <public address> <last byte group of the LAN> <delay>
side() {
    local me=$1 kind=$2 public=$3 lan=$4 delay=$5
    ip netns add "$me"
    ip -n "$me" link set lo up
    if [ "$kind" = open ]; then
        to_inet "$me" "$public" "$delay"
        return
    fi
    ip netns add "r$me"
    ip -n "r$me" link set lo up
    if [ "$kind" = double ]; then
        ip netns add "p$me"
        ip -n "p$me" link set lo up
        to_inet "p$me" "$public" "$delay"
        router "p$me" keeps
        ip -n "p$me" link add lan type veth peer name wan netns "r$me"
        ip -n "p$me" addr add "100.64.$lan.1/24" dev lan
        ip -n "p$me" link set lan up
        ip -n "r$me" addr add "100.64.$lan.2/24" dev wan
        ip -n "r$me" link set wan up
        ip -n "r$me" route add default via "100.64.$lan.1"
    else
        to_inet "r$me" "$public" "$delay"
    fi
    router "r$me" "$kind"
    [ "$kind" != noudp ] || ip netns exec "r$me" nft add rule inet filter extra meta l4proto udp drop
    ip -n "r$me" link add lan type veth peer name eth0 netns "$me"
    ip -n "r$me" addr add "192.168.$lan.1/24" dev lan
    ip -n "r$me" link set lan up
    ip -n "$me" addr add "192.168.$lan.10/24" dev eth0
    ip -n "$me" link set eth0 up
    ip -n "$me" route add default via "192.168.$lan.1"
}

# Host 10 ms from the Internet, guest 15 ms, meeting server 20 ms: 50 ms there and back directly, 130 ms through the
# meeting server.
ip netns add relay
ip -n relay link set lo up
to_inet relay 45.10.0.1 20ms
side host "$host_router" 45.10.0.2 1 10ms
side guest "$guest_router" 45.10.0.3 2 15ms

wait_for() {
    for _ in $(seq 300); do
        grep -q "$1" "$2" 2>/dev/null && return
        sleep 0.1
    done
    echo "nothing in 30 s: $1" >&2
    cat "$2" >&2
    exit 1
}

relay=none
if [ "${RELAY:-yes}" != no ]; then
    ip netns exec relay "$probe" relay 45.10.0.1 /run/out > /run/out/relay 2>&1 &
    relay_pid=$!
    wait_for '^relay: ' /run/out/relay
    relay=$(sed -n 's/^relay: //p' /run/out/relay)
    [ "${RELAY:-yes}" != blind ] || relay=${relay%,*},0
    relay="$relay --ca /run/out/relay.der"
fi
# shellcheck disable=SC2086
ip netns exec host "$probe" host --relay $relay ${HOST_OPTIONS:-} > /run/out/host 2>&1 &
wait_for '^ticket: ' /run/out/host
ticket=$(sed -n 's/^ticket: //p' /run/out/host)

ca=""
[ "$relay" = none ] || ca="--ca /run/out/relay.der"
# shellcheck disable=SC2086
ip netns exec guest "$probe" guest "$ticket" --seconds "$seconds" $ca ${GUEST_OPTIONS:-} > /run/out/guest 2>&1 &
guest_pid=$!

if [ "$event" != none ]; then
    wait_for 'connected in' /run/out/guest
    sleep 10
    gate=rguest
    [ "$guest_router" != open ] || { echo "events need a router on the guest's side" >&2; exit 1; }
    block() { ip netns exec "$gate" nft insert rule inet filter extra "$@"; }
    case $event in
        direct-lost) block ip daddr != 45.10.0.1 ip saddr != 45.10.0.1 meta l4proto udp drop ;;
        udp-lost) block meta l4proto udp drop ;;
        relay-lost) kill "$relay_pid" ;;
        renumber)
            [ "$guest_router" != double ] || gate=pguest
            ip -n "$gate" addr del 45.10.0.3/24 dev wan
            ip -n "$gate" addr add 45.10.0.33/24 dev wan
            ;;
        cut)
            ip -n "$gate" link set wan down
            sleep 5
            ip -n "$gate" link set wan up
            ;;
        *) echo "unknown event $event" >&2; exit 1 ;;
    esac
    echo "[event] $event" >> /run/out/guest
fi
wait "$guest_pid" || true
sleep 1

echo "== host behind $host_router, guest behind $guest_router, event $event, meeting server ${RELAY:-yes}"
[ -n "${SHORT:-}" ] || { echo "-- host"; grep -v '^ticket' /run/out/host; echo "-- guest"; }
if [ -n "${SHORT:-}" ]; then sed -n '/^summary/,$p' /run/out/guest; else cat /run/out/guest; fi
