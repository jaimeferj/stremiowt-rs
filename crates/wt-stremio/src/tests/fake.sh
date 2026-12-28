#!/bin/bash
# `flatpak`, `gdbus` and `busctl` for the tests: links to this file, in a folder whose other files say what the computer is like.
here=$(dirname "$0") name=$(basename "$0")
echo "$name $*" >>"$here/calls"
case "$name $*" in
  "flatpak info"*) [ -e "$here/installed" ] || { echo "error: com.stremio.Stremio not installed" >&2; exit 1; } ;;
  "flatpak run"*)
    echo "$NODE_OPTIONS" >"$here/node_options"
    touch "$here/open"
    while [ -e "$here/open" ]; do sleep 0.05; done ;;
  "gdbus"*NameHasOwner*) [ -e "$here/open" ] && echo "(true,)" || echo "(false,)" ;;
  "busctl"*NameHasOwner*) [ -e "$here/open" ] && echo "b true" || echo "b false" ;;
  *Activate*) [ -e "$here/stuck" ] || rm -f "$here/open" ;;
  *) echo "unexpected: $name $*" >&2; exit 2 ;;
esac
