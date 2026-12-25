#!/usr/bin/env bash
# Build the `linking-disc` program of a release for one target and pack it into the
# archive that is attached to the release:
#
#     scripts/build-release.sh aarch64-unknown-linux-gnu X.Y.Z
#
# X.Y.Z must be the version in crates/linking-disc/Cargo.toml. The archive is
# target/release-archives/linking-disc-X.Y.Z-<target>.tar.gz, or .zip for Windows. It
# holds one directory with the program, its licence, the font's licence, the licences of
# the crates linked in and those of Rust's standard library.
#
# Fails unless the program, unpacked from the archive and run, shows the version and the
# commit checked out here, so the target must be one this machine can run. Also fails if
# a Windows program needs the Visual C++ runtime's DLLs, which not every computer has.
#
# On Linux it prints the oldest glibc the program runs with, which depends on the glibc of
# the machine it is built on, and fails if that is newer than MAX_GLIBC, if it is set.
#
# Needs jq; objdump on Linux; 7z for Windows. Runs on Linux, macOS and Windows (in Git
# Bash).
set -euo pipefail

if (($# != 2)); then
    echo "usage: scripts/build-release.sh TARGET X.Y.Z" >&2
    exit 2
fi
target=$1
version=$2

fail() {
    echo "error: $*" >&2
    exit 1
}

cd "$(git rev-parse --show-toplevel)"

manifest_version=$(cargo metadata --locked --no-deps --format-version 1 |
    jq -r '.packages[] | select(.name == "linking-disc") | .version' | tr -d '\r')
if [[ $manifest_version != "$version" ]]; then
    fail "crates/linking-disc/Cargo.toml has version $manifest_version, not $version"
fi

name=linking-disc-$version-$target
exe=linking-disc
archive=$name.tar.gz
if [[ $target == *-windows-* ]]; then
    exe=linking-disc.exe
    archive=$name.zip
    # Links the C runtime into the program. With --target below, Cargo uses these flags
    # only for what is linked into it, not for build scripts and procedural macros.
    export CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS="${CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS:-} -C target-feature=+crt-static"
fi

cargo build --release --locked -p linking-disc --target "$target"
built=${CARGO_TARGET_DIR:-target}/$target/release/$exe

case $target in
    *-linux-gnu)
        glibc=$(objdump -T "$built" | grep -oE 'GLIBC_[0-9]+(\.[0-9]+)+' | sed 's/GLIBC_//' |
            sort -uV | tail -n 1)
        echo "$exe needs glibc $glibc"
        max_glibc=${MAX_GLIBC:-$glibc}
        if [[ $(printf '%s\n' "$glibc" "$max_glibc" | sort -V | tail -n 1) != "$max_glibc" ]]; then
            fail "$exe needs glibc $glibc, newer than $max_glibc"
        fi
        ;;
    *-windows-msvc)
        if grep -aqiE '(vcruntime|msvcp)[0-9_]+\.dll|api-ms-win-crt-' "$built"; then
            fail "$exe needs the Visual C++ runtime's DLLs"
        fi
        ;;
esac

archives=target/release-archives
scratch=$archives/scratch
rm -rf "$scratch"
mkdir -p "$scratch/packed/$name" "$scratch/unpacked"

# The notices of the standard library, which come with the toolchain that built it.
library_notices=$(rustc --print sysroot | tr -d '\r' | sed 's,\\,/,g')/share/doc/rust/COPYRIGHT-library.html
[[ -s $library_notices ]] || fail "the Rust toolchain has no $library_notices"

cp "$built" LICENSE crates/ld-media/fonts/OFL.TXT "$scratch/packed/$name/"
cp "$library_notices" "$scratch/packed/$name/RUST-LIBRARY-LICENCES.html"
scripts/third-party-licences.sh "$target" > "$scratch/packed/$name/THIRD-PARTY-LICENCES.txt"
chmod 644 "$scratch/packed/$name"/*
chmod 755 "$scratch/packed/$name/$exe"

rm -f "$archives/$archive"
if [[ $archive == *.zip ]]; then
    (cd "$scratch/packed" && 7z a -tzip -bso0 -bsp0 "../../$archive" "$name")
    (cd "$scratch/unpacked" && 7z x -bso0 -bsp0 "../../$archive")
else
    # COPYFILE_DISABLE: without it, macOS's tar adds its own files (._…) to the archive.
    COPYFILE_DISABLE=1 tar -czf "$archives/$archive" -C "$scratch/packed" "$name"
    tar -xzf "$archives/$archive" -C "$scratch/unpacked"
fi

expected="linking-disc $version+g$(git rev-parse --short=12 HEAD)"
actual=$("$scratch/unpacked/$name/$exe" --version | tr -d '\r')
if [[ $actual != "$expected" ]]; then
    rm -f "$archives/$archive"
    fail "--version prints '$actual', expected '$expected'"
fi
rm -rf "$scratch"

echo "$actual"
echo "$archives/$archive"
