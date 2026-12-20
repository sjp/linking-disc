#!/usr/bin/env bash
# Build the synthetic test disc for each video standard in three ways and check that
# they give byte-identical images, manifests, key-sequence files and register maps, then
# run `linking-disc verify` against the committed expected hashes:
#
# 1. cold: a binary built from this checkout, in an empty work cache, with the caller's
#    environment set to TZ=UTC, LC_ALL=C.UTF-8 and umask 022, the stills made on every
#    CPU, PAL before NTSC;
# 2. warm: the same binary again in build 1's cache, so that every stage is a cache hit;
# 3. varied: a binary built from a second checkout of the same tree at another path (a
#    git worktree holding this checkout's uncommitted changes too), in an empty work
#    cache in another directory, under ${TMPDIR:-/tmp} (in the devcontainer a different
#    file system from the checkout, so directories are listed in another order), whose
#    name has a space and a non-ASCII letter; with another time zone, locale, umask,
#    HOME and no USER, the stills made one at a time, NTSC before PAL, and the clock
#    moved years ahead with faketime when it is installed.
#
# Needs the pinned tools (the devcontainer has them). Runs in CI and locally from
# anywhere inside the repository:
#
#     scripts/double-build.sh [scratch directory]
#
# The scratch directory (default: target/double-build) is emptied first; verify's
# standard output (the rows to record, where the table has none for this architecture)
# is kept in it as verify.tsv. The second checkout's binary is built in the same target
# directory, so that dependencies are not compiled again; the worktree and the varied
# build's directory are removed on exit.
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"
repo=$PWD
scratch=$(realpath -m "${1:-target/double-build}")
rm -rf "$scratch"
git worktree prune
mkdir -p "$scratch/source" "$scratch/bin1" "$scratch/bin2" "$scratch/home"

checkout=$scratch/checkout
varied=$(mktemp -d "${TMPDIR:-/tmp}/linking-disc double-build ä.XXXXXX")
cleanup() {
    git -C "$repo" worktree remove --force "$checkout" 2> /dev/null || true
    rm -rf "$varied"
}
trap cleanup EXIT

# Build 1's binary, from this checkout.
cargo build --locked -p linking-disc -p ld-testkit
cp target/debug/linking-disc target/debug/synthetic-disc "$scratch/bin1/"
"$scratch/bin1/synthetic-disc" "$scratch/source/synthetic.iso"
source_iso=$scratch/source/synthetic.iso

# Build 3's binary, from a second checkout of the same commit with this checkout's
# uncommitted changes copied over it, so that both binaries build from the same tree
# and report the same pipeline version.
git worktree add --quiet --detach "$checkout" HEAD
git ls-files -z --cached --others --exclude-standard |
    tar --null --files-from=- --ignore-failed-read -cf - 2> /dev/null |
    tar -C "$checkout" -xf -
git ls-files -z --deleted | (cd "$checkout" && xargs -0 -r rm -f --)
(cd "$checkout" && CARGO_TARGET_DIR="$repo/target" cargo build --locked -p linking-disc)
cp target/debug/linking-disc "$scratch/bin2/"

# Build 1, cold, and build 2, warm, in the same cache.
mkdir -p "$scratch/run1"
for out in cold warm; do
    for standard in pal ntsc; do
        (cd "$scratch/run1" && umask 022 && TZ=UTC LC_ALL=C.UTF-8 \
            "$scratch/bin1/linking-disc" --source "$source_iso" \
            build --standard "$standard" --out "out-$out")
    done
done

# Build 3, varied. Another locale if the system has one, else POSIX.
locale=$(locale -a 2> /dev/null | grep -v -x -m 1 -e C -e C.utf8 -e C.UTF-8 -e POSIX || true)
locale=${locale:-POSIX}
clock=()
if command -v faketime > /dev/null; then
    clock=(faketime -f +3y)
    echo "varied build: clock moved 3 years ahead with faketime"
else
    echo "varied build: faketime is not installed; the clock is not moved"
fi
echo "varied build: in $varied, TZ=Pacific/Kiritimati, LC_ALL=$locale, umask 077, --jobs 1"
for standard in ntsc pal; do
    (cd "$varied" && umask 077 &&
        env -u USER -u LOGNAME HOME="$scratch/home" TZ=Pacific/Kiritimati \
            LANG="$locale" LC_ALL="$locale" \
            "${clock[@]}" "$scratch/bin2/linking-disc" --source "$source_iso" \
            build --standard "$standard" --jobs 1 --out out)
done
mv "$varied/out" "$scratch/run3-out"

failures=0
for standard in pal ntsc; do
    for ext in iso manifest.json paths.txt registers.json; do
        name=linking-disc-$standard.$ext
        reference=$scratch/run1/out-cold/$name
        same=true
        for other in "$scratch/run1/out-warm/$name" "$scratch/run3-out/$name"; do
            if ! cmp "$reference" "$other"; then
                echo "error: $reference and $other differ" >&2
                [ "$ext" = iso ] || diff "$reference" "$other" >&2 || true
                same=false
                failures=$((failures + 1))
            fi
        done
        if $same; then
            echo "identical in all three builds: $name ($(sha256sum < "$reference" | cut -d' ' -f1))"
        fi
    done
done
if [ "$failures" -gt 0 ]; then
    exit 1
fi

mkdir -p "$scratch/verify"
(cd "$scratch/verify" && "$scratch/bin1/linking-disc" --source "$source_iso" verify) |
    tee "$scratch/verify.tsv"
