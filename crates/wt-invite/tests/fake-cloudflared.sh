#!/bin/sh
# Stands in for cloudflared in the tests. They link to it from a data directory, where `behave` says what it does.
here=$(dirname "$0")
echo "$*" > "$here/args"
echo "$$" > "$here/pid"
. "$here/behave"
