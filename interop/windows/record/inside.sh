#!/usr/bin/env bash
# The PC of ../record.sh, inside its container.
#   inside.sh TEST.exe NAME
set -euo pipefail
refuse() { echo "refusing: $1. Use interop/windows/record.sh." >&2; exit 3; }
if [ "$(ls /sys/class/net)" != lo ]; then refuse "there is a network"; fi
# Nobody answers there, but a name is only sent, and seen, where there is a way to the server.
if [ "$(sed -n 's/^nameserver //p' /etc/resolv.conf)" != 127.0.0.1 ]; then refuse "names are asked somewhere else"; fi

export DISPLAY=:7
Xvfb "$DISPLAY" -screen 0 1024x768x24 -nolisten tcp 2>/dev/null &
for _ in {1..100}; do [ ! -e /tmp/.X11-unix/X7 ] || break; sleep 0.1; done
[ -e /tmp/.X11-unix/X7 ] || refuse "there is no screen"

# The stand-in for the browser. Windows programs open it through Wine.
export PATH=$PWD/crates/wt-privacy/tests/bin:$PATH WT_PRIVACY_BROWSER=Z:$HOME
# See `record` in crates/wt-privacy/src/recorder.rs, which does the same on Linux.
export WT_PRIVACY_INSIDE=$2 LOCALDOMAIN=
# Wine's own server starts in here too: it is what connects for every Windows program.
exec timeout --verbose --signal=KILL 10m strace --seccomp-bpf -ff -xx -s 4096 -e signal=none \
  -e trace=connect,sendto,sendmsg,sendmmsg -o /traces/t wine "$1" --exact "$2" --nocapture --include-ignored
