#!/usr/bin/env bash
# Builds the three programs in two ways and prints their sizes: the usual release build, and one made as small as cargo
# does without changing the code.
set -euo pipefail
cd "$(dirname "$0")"
mkdir -p target/sizes
for profile in release small; do
    for features in "" direct meeting; do
        cargo build --quiet --profile "$profile" --features "$features"
        cp "target/$profile/wt-cost" "target/sizes/$profile-${features:-without}"
    done
done
wc -c target/sizes/*
