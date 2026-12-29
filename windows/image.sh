#!/usr/bin/env bash
# Makes a Docker image, unless it is there and was made from the same files.
#   windows/image.sh NAME FOLDER [docker build options]
# Docker's own check is not enough: it forgets what it built when the disk is nearly full, and then starts from zero.
set -euo pipefail
name=$1 folder=$2
shift 2
recipe_of() { docker image inspect --format '{{index .Config.Labels "recipe"}}' "$1" 2>/dev/null; }

# With the recipe of the image it starts from, if that is one of ours.
base=$(sed -n 's/^FROM //p' "$folder/Dockerfile")
recipe=$({ echo "$@" "$(recipe_of "$base")"; cat "$folder/Dockerfile"; } | sha256sum | cut -c1-16)
made_from=$(recipe_of "$name") || made_from=none
if [ "$made_from" = "$recipe" ]; then exit 0; fi

[ "$made_from" != none ] || echo "First time: making the image $name takes a few minutes." >&2
# Says nothing more unless it fails.
if ! log=$(docker build --tag "$name" --label "recipe=$recipe" "$@" "$folder" 2>&1); then
  echo "$log" >&2
  exit 1
fi
