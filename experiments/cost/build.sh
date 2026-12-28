#!/usr/bin/env bash
# Builds the program with and without direct connections, in three ways, and prints the sizes: the usual release build,
# one optimized as a whole (`small`), and that one for size instead of speed (`smallest`).
set -euo pipefail
cd "$(dirname "$0")"
mkdir -p target/sizes
for profile in release small smallest; do
    for features in "" direct; do
        cargo build --quiet --profile "$profile" --features "$features"
        cp "target/$profile/wt-cost" "target/sizes/$profile-${features:-without}"
    done
done
wc -c target/sizes/*
