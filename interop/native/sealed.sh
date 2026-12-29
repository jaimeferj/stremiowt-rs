#!/bin/bash
# Second half of run.sh, inside the private session bus.
[ "$XDG_RUNTIME_DIR" = "$T/run" ] && [ "$HOME" = "$T/home" ] || { echo "refusing: not private"; exit 2; }
export GSETTINGS_BACKEND=memory PULSE_SERVER=none PIPEWIRE_REMOTE=none
# Before the shell, which looks for it at its start. The other one is for web-outside.mjs.
rm -f "$T/screen.log" "$T/web.off"
gjs "$HERE/session-manager.js" "$T/screen.log" >"$T/saver.log" 2>&1 & MANAGER_PID=$!
/usr/libexec/gsd-screensaver-proxy >>"$T/saver.log" 2>&1 & SAVER_PID=$!
gnome-shell --unsafe-mode --headless --wayland --no-x11 --wayland-display=wt-rs --virtual-monitor 1280x800 >"$T/shell.log" 2>&1 & SHELL_PID=$!
node "$HERE/web-outside.mjs" & WEB_PID=$!
: >"$T/shot.req"; : >"$T/shell.req"
(while sleep 0.3; do [ -s "$T/shot.req" ] && { f=$(cat "$T/shot.req"); : >"$T/shot.req"
  gdbus call --session --dest org.gnome.Shell.Screenshot --object-path /org/gnome/Shell/Screenshot \
    --method org.gnome.Shell.Screenshot.Screenshot false false "$f" >>"$T/shell.log" 2>&1; touch "$f.done"; }
  # A real mouse and the clipboard: the private shell runs what is in shell.req and answers in shell.done.
  [ -s "$T/shell.req" ] && { js=$(cat "$T/shell.req"); : >"$T/shell.req"
  gdbus call --session --dest org.gnome.Shell --object-path /org/gnome/Shell --method org.gnome.Shell.Eval "$js" >"$T/shell.tmp" 2>&1
  mv "$T/shell.tmp" "$T/shell.done"; }; done) & SHOT_PID=$!
for _ in $(seq 40); do [ -S "$XDG_RUNTIME_DIR/wt-rs" ] && break; sleep 0.5; done
WAYLAND_DISPLAY=wt-rs DISPLAY= flatpak run --unshare=network --unshare=ipc --nosocket=pulseaudio --nosocket=fallback-x11 \
  --nodevice=all --device=dri --nofilesystem=xdg-run/pipewire-0 --talk-name=org.freedesktop.ScreenSaver --die-with-parent --filesystem="$T" --filesystem="$HERE:ro" ${WT_SHARE:+--filesystem="$WT_SHARE"} \
  --env=GIO_USE_PROXY_RESOLVER=dummy --env=REALHOME="$REALHOME" --env=T="$T" --env=HERE="$HERE" --command=bash com.stremio.Stremio \
  -c 'node "$HERE/web-inside.cjs" & exec "$@"' x "$@"
CODE=$?
kill $SHELL_PID $WEB_PID $SHOT_PID $MANAGER_PID $SAVER_PID; wait 2>/dev/null
exit $CODE
