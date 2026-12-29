#!/bin/bash
# `flatpak` for the tests: a link to this file, in a folder whose other files say what the computer is like.
here=$(dirname "$0")
echo "$*" >>"$here/calls"
case "$*" in
  info*) [ -e "$here/installed" ] || { echo "error: com.stremio.Stremio not installed" >&2; exit 1; } ;;
  run*)
    env >"$here/environment"
    touch "$here/open"
    while [ -e "$here/open" ]; do sleep 0.05; done ;;
  *) echo "unexpected: $*" >&2; exit 2 ;;
esac
