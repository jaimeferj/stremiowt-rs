#!/bin/sh
# Opens no tunnel, only says so. Linked into a data directory by network.rs.
echo '2026-01-01T00:00:00Z INF |  https://quiet-fake-name.trycloudflare.com  |' >&2
exec sleep 60
