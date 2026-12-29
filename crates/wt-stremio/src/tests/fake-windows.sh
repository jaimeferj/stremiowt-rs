#!/bin/bash
# `stremio-shell-ng.exe` for the tests: a link to this file, in a folder whose other files say what it is to do.
here=$(dirname "$0") profile=$0.WebView2/EBWebView
echo "$WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS" >>"$here/calls"
[ ! -e "$here/broken" ] || exit 3
[ ! -e "$profile/lockfile" ] || exit 0 # there is only one: it has brought the first to the front
[ ! -e "$here/silent" ] || while [ -e "$here/silent" ]; do sleep 0.05; done
exec node "$(dirname "$(readlink "$0")")/page.mjs" "$profile"
