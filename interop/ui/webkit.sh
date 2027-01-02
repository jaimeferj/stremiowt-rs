#!/usr/bin/env bash
# Runs test.mjs with WebKitGTK, on a screen that nobody sees. `--find` says where the browser is, and FROM is what it said:
# - the runtime under Stremio's app from Flathub, which is not started itself. Its screen is a gnome-shell without a monitor;
# - or else this computer's own MiniBrowser, with Xvfb (Ubuntu's webkit2gtk-driver has both parts of it, and GitHub uses that).
set -euo pipefail
cd "$(dirname "$0")/.."
if [ "${1-}" = --find ]; then
  if command -v flatpak gnome-shell dbus-run-session >/dev/null && name=$(flatpak info --show-runtime com.stremio.Stremio 2>/dev/null); then
    echo "$(flatpak info --show-location "runtime/$name")/files"
    exit
  fi
  own=$(find /usr/lib /usr/lib64 /usr/libexec -name MiniBrowser -path '*webkit*' 2>/dev/null | sort -V | tail -n 1)
  if [ -n "$own" ] && command -v WebKitWebDriver Xvfb >/dev/null; then echo "$own"; exit; fi
  echo "no WebKitGTK: install Stremio's app from Flathub (with GNOME's gnome-shell), or webkit2gtk-driver and xvfb" >&2
  exit 1
fi
export WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS=1 GSETTINGS_BACKEND=memory

if [ -f "$FROM" ]; then
  export GDK_BACKEND=x11 DISPLAY=:7 WT_WEBKIT=$FROM
  # shellcheck disable=SC2016
  exec ./sandbox.sh env XDG_RUNTIME_DIR="$XDG_RUNTIME_DIR" bash -c 'Xvfb $DISPLAY -screen 0 1400x1000x24 -nolisten tcp & exec node ui/test.mjs "$@"' - "$@"
fi

# Two sandboxes that share the folder $T: the screen has this computer's files, and the browser has the runtime's.
# gnome-shell ends if there is no bus of the system. It gets its own a second time: this computer's is out of reach, and has to be.
trap 'kill $(jobs -p) 2>/dev/null || true; wait' EXIT
# shellcheck disable=SC2016
./sandbox.sh env XDG_RUNTIME_DIR="$XDG_RUNTIME_DIR" PULSE_SERVER=none PIPEWIRE_REMOTE=none \
  dbus-run-session -- bash -c 'DBUS_SYSTEM_BUS_ADDRESS=$DBUS_SESSION_BUS_ADDRESS exec gnome-shell --headless --wayland --no-x11 --wayland-display=ui --virtual-monitor 1400x1000' >"$T/screen.log" 2>&1 &
for _ in $(seq 200); do [ ! -S "$XDG_RUNTIME_DIR/ui" ] || break; sleep 0.1; done
[ -S "$XDG_RUNTIME_DIR/ui" ] || { echo 'the screen does not start:' >&2; tail -n 5 "$T/screen.log" >&2; exit 3; }
node=$(node -p process.execPath) interop=$PWD
bwrap --unshare-all --die-with-parent --ro-bind "$FROM" /usr --symlink usr/lib /lib --symlink usr/lib64 /lib64 --symlink usr/bin /bin \
  --ro-bind "$FROM/etc" /etc --proc /proc --dev /dev --tmpfs /tmp --ro-bind "$node" /tmp/node --ro-bind "$interop" "$interop" \
  --bind "$WORK" "$WORK" --bind "$SHOTS" "$SHOTS" --chdir "$interop" --setenv PATH /usr/bin --setenv GDK_BACKEND wayland --setenv WAYLAND_DISPLAY ui \
  --setenv WT_WEBKIT /usr/libexec/webkitgtk-6.0/MiniBrowser /tmp/node ui/test.mjs "$@" || { code=$?; [ $code = 1 ] || tail -n 5 "$T/screen.log" >&2; exit $code; }
