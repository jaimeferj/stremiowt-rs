#!/bin/sh
# Stands in for cloudflared. It opens no tunnel, and writes down who it is, so that a test can see when it is gone.
echo $$ > "$(dirname "$0")/pid"
echo '2026-01-01T00:00:00Z INF |  https://quiet-fake-name.trycloudflare.com  |' >&2
echo '2026-01-01T00:00:00Z INF Registered tunnel connection connIndex=0' >&2
exec sleep 60
