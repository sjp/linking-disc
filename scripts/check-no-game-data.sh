#!/usr/bin/env bash
# Fail if any file tracked by git looks like copyrighted game data, or anything
# derived from it. Runs in CI and locally from anywhere inside the repository:
#
#     scripts/check-no-game-data.sh
#
# A file is rejected when it
#   - has a game-data extension (the list mirrors the game-data block in .gitignore),
#   - starts with a known container signature (Mohawk, ISO 9660, QuickTime, MPEG-PS), or
#   - is larger than the size limit and not on the allowlist below.
set -euo pipefail

# Extensions from the game-data block in .gitignore, compared case-insensitively.
extensions=(iso dat mov vob ifo bup)

# Files larger than this are rejected unless listed in `large_file_allowlist`.
max_size=$((1024 * 1024))

# Tracked files (repository-relative paths) allowed to exceed `max_size`.
large_file_allowlist=()

cd "$(git rev-parse --show-toplevel)"

# Print `count` bytes of `file` starting at `offset` as lowercase hex, no spaces.
hex_at() {
    od -An -v -tx1 -j "$2" -N "$3" -- "$1" 2>/dev/null | tr -d ' \n'
}

failures=0
fail() {
    printf '%s: %s\n' "$1" "$2" >&2
    failures=$((failures + 1))
}

while IFS= read -r -d '' path; do
    # Deleted-but-tracked files, symlinks and submodules have no content to check.
    if [[ ! -f $path || -L $path ]]; then
        continue
    fi

    name=${path##*/}
    if [[ $name == *.* ]]; then
        ext=$(printf '%s' "${name##*.}" | tr '[:upper:]' '[:lower:]')
        for game_ext in "${extensions[@]}"; do
            if [[ $ext == "$game_ext" ]]; then
                fail "$path" "game-data extension .$ext"
            fi
        done
    fi

    head=$(hex_at "$path" 0 8)
    case $head in
        4d48574b*) fail "$path" "Mohawk archive signature (MHWK)" ;;
        000001ba*) fail "$path" "MPEG program stream pack header" ;;
        ????????6d6f6f76) fail "$path" "QuickTime moov atom" ;;
        ????????6d646174) fail "$path" "QuickTime mdat atom" ;;
    esac
    if [[ $(hex_at "$path" $((0x8001)) 5) == 4344303031 ]]; then
        fail "$path" "ISO 9660 volume descriptor (CD001 at 0x8001)"
    fi

    size=$(wc -c < "$path")
    if ((size > max_size)); then
        allowed=0
        for entry in "${large_file_allowlist[@]+"${large_file_allowlist[@]}"}"; do
            if [[ $path == "$entry" ]]; then
                allowed=1
            fi
        done
        if ((!allowed)); then
            fail "$path" "larger than $max_size bytes and not on the allowlist"
        fi
    fi
done < <(git ls-files -z)

if ((failures > 0)); then
    printf '%d file(s) look like game data; game data must never be committed.\n' \
        "$failures" >&2
    exit 1
fi
echo "No game data found in tracked files."
