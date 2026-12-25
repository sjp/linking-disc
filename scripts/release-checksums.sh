#!/usr/bin/env bash
# Write SHA256SUMS for the archives of a release, in the directory that holds them:
#
#     scripts/release-checksums.sh X.Y.Z DIRECTORY
#
# Fails unless the directory holds the archive of every target of a release and nothing
# else. The archives are checked with `sha256sum -c SHA256SUMS` in their directory.
#
# Needs sha256sum, so it runs on Linux.
set -euo pipefail
export LC_ALL=C

if (($# != 2)); then
    echo "usage: scripts/release-checksums.sh X.Y.Z DIRECTORY" >&2
    exit 2
fi
version=$1
cd "$2"

rm -f SHA256SUMS
expected=$(printf "linking-disc-$version-%s\n" \
    aarch64-apple-darwin.tar.gz \
    aarch64-unknown-linux-gnu.tar.gz \
    x86_64-pc-windows-msvc.zip \
    x86_64-unknown-linux-gnu.tar.gz)
found=$(find . -mindepth 1 -maxdepth 1 | sed 's,^\./,,' | sort)
if [[ $found != "$expected" ]]; then
    printf 'error: expected these archives in %s:\n%s\nfound:\n%s\n' \
        "$2" "$expected" "$found" >&2
    exit 1
fi

sha256sum -- linking-disc-* > SHA256SUMS
sha256sum -c SHA256SUMS
