#!/usr/bin/env bash
# Build the synthetic test disc for each video standard with the ffmpeg and ffprobe
# installed here, whatever their version, first found on PATH and then, with neither on
# PATH, given with --tool. Fails if either tool is missing, if a build fails, or if the
# two ways give different images or manifests. The hashes are not compared with
# expected-hashes.tsv: they hold only for the pinned tools (see scripts/double-build.sh).
#
# Runs in CI and locally from anywhere inside the repository, on Linux, macOS and
# Windows (in Git Bash):
#
#     scripts/build-synthetic.sh
#
# It works in target/build-synthetic, which is emptied first.
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"
scratch=$PWD/target/build-synthetic
rm -rf "$scratch"
# The second build's directory has a space and a non-ASCII letter in its name.
given="$scratch/tools given ä"
mkdir -p "$scratch/found" "$given" "$scratch/no-tools"

cargo build --locked -p linking-disc -p ld-testkit
bin=$PWD/target/debug
"$bin/synthetic-disc" "$scratch/synthetic.iso"

ffmpeg=$(command -v ffmpeg) || { echo "error: ffmpeg is not installed" >&2; exit 1; }
ffprobe=$(command -v ffprobe) || { echo "error: ffprobe is not installed" >&2; exit 1; }
# In Git Bash, C:\… rather than /c/….
if command -v cygpath > /dev/null; then
    ffmpeg=$(cygpath -w "$ffmpeg")
    ffprobe=$(cygpath -w "$ffprobe")
fi

echo "--- ffmpeg and ffprobe found on PATH"
"$bin/linking-disc" tools ffmpeg ffprobe
for standard in pal ntsc; do
    (cd "$scratch/found" &&
        "$bin/linking-disc" --source ../synthetic.iso build --standard "$standard")
done

echo "--- neither on PATH: an error that names --tool"
if PATH="$scratch/no-tools" "$bin/linking-disc" tools ffmpeg ffprobe 2> "$scratch/missing.txt"; then
    echo "error: the tools were found with neither on PATH" >&2
    exit 1
fi
cat "$scratch/missing.txt"
for tool in ffmpeg ffprobe; do
    grep -q -e "--tool $tool=" "$scratch/missing.txt"
done

echo "--- neither on PATH: given with --tool"
for standard in pal ntsc; do
    (cd "$given" &&
        PATH="$scratch/no-tools" "$bin/linking-disc" --source ../synthetic.iso \
            --tool "ffmpeg=$ffmpeg" --tool "ffprobe=$ffprobe" \
            build --standard "$standard")
done

for standard in pal ntsc; do
    for ext in iso manifest.json paths.txt registers.json; do
        cmp "$scratch/found/out/linking-disc-$standard.$ext" \
            "$given/out/linking-disc-$standard.$ext"
    done
done
echo "Both ways built the same images and manifests."
