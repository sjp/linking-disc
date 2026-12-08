#!/usr/bin/env bash
# Build the synthetic test disc twice for each video standard, in separate work caches,
# check that the images, manifests and key-sequence files are byte-identical, then run
# `linking-disc verify` against the committed expected hashes. Needs the pinned tools
# (the devcontainer has them). Runs in CI and locally from anywhere inside the
# repository:
#
#     scripts/double-build.sh [scratch directory]
#
# The scratch directory (default: target/double-build) is emptied first.
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"
scratch=$(realpath -m "${1:-target/double-build}")
rm -rf "$scratch"
mkdir -p "$scratch/source"

cargo build --locked -p linking-disc -p ld-testkit
bin=$PWD/target/debug
"$bin/synthetic-disc" "$scratch/source/synthetic.iso"

for run in 1 2; do
    mkdir -p "$scratch/run$run"
    for standard in pal ntsc; do
        (cd "$scratch/run$run" &&
            "$bin/linking-disc" --source ../source/synthetic.iso build --standard "$standard")
    done
done

failures=0
for standard in pal ntsc; do
    for ext in iso manifest.json paths.txt; do
        name=linking-disc-myst-$standard.$ext
        if cmp "$scratch/run1/out/$name" "$scratch/run2/out/$name"; then
            echo "identical: $name ($(sha256sum < "$scratch/run1/out/$name" | cut -d' ' -f1))"
        else
            echo "error: the two builds of $name differ" >&2
            failures=$((failures + 1))
        fi
    done
done
if [ "$failures" -gt 0 ]; then
    diff "$scratch/run1/out/linking-disc-myst-pal.manifest.json" \
        "$scratch/run2/out/linking-disc-myst-pal.manifest.json" >&2 || true
    diff "$scratch/run1/out/linking-disc-myst-ntsc.manifest.json" \
        "$scratch/run2/out/linking-disc-myst-ntsc.manifest.json" >&2 || true
    exit 1
fi

mkdir -p "$scratch/verify"
(cd "$scratch/verify" && "$bin/linking-disc" --source ../source/synthetic.iso verify)
