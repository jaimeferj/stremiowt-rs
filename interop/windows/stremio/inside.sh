#!/usr/bin/env bash
# The PC of ../stremio.sh, inside its container: a screen that nobody sees, a film of 90 s, and the way to web.stremio.com.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)

# Only where nothing else can be reached, and nobody's Stremio is running.
if [ "$(ls /sys/class/net)" != lo ]; then echo "refusing: there is a network. Use interop/windows/stremio.sh." >&2; exit 3; fi
node "$here/way.cjs" &

export DISPLAY=:7 WEBVIEW2_BROWSER_EXECUTABLE_FOLDER='Z:\opt\webview2'
Xvfb "$DISPLAY" -screen 0 1280x800x24 -nolisten tcp 2>/dev/null &

# Wine's user is an administrator, and for those WebView2 only listens to a policy.
# Without a graphics card: its process for drawing crashes every few seconds, because Wine lacks part of DirectComposition, and
# is started again; the browser would give up after six times. The page and the player go on.
export WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS='--no-sandbox --disable-gpu --disable-gpu-process-crash-limit'

# Whoever gives a folder of its own brings its own films.
if [ -z "${T:-}" ]; then
  mkdir /tmp/film
  (cd /tmp/film && wine /opt/stremio/ffmpeg.exe -v error -f lavfi -i testsrc=size=640x360:rate=25 -f lavfi -i sine=frequency=300 -t 90 \
    -c:v libx264 -preset ultrafast -pix_fmt yuv420p -c:a aac film.mp4)
fi

result=0
if [ $# -gt 0 ]; then
  "$@" || result=$?
else
  wine reg add 'HKLM\Software\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments' \
    /v stremio-shell-ng.exe /t REG_SZ /d "$WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS --remote-debugging-port=0" /f >/dev/null
  node --experimental-websocket --no-warnings "$here/check.mjs" || result=$?
fi
import -window root /out/end.png || true
exit $result
