#!/usr/bin/env bash
# Print the licence notices of the third-party crates linked into the `linking-disc`
# binary of a target, for the archive the binary is given out in:
#
#     scripts/third-party-licences.sh x86_64-unknown-linux-gnu
#
# The crates are those of `cargo tree` for that target: normal dependencies only, so no
# build scripts, procedural macros or test dependencies, none of which end up in the
# binary. Each crate's licence files are copied from its source, as Cargo.lock pins it,
# with the copyright lines of its source files, as some name people its licence files do
# not. Rust's own standard library is not a crate of the tree: its notices come with the
# toolchain (see scripts/build-release.sh).
#
# Fails if a crate's files do not hold the text of licences that satisfy the `license`
# expression in its Cargo.toml, or if those are not licences known to this script.
#
# Needs jq. Runs on Linux, macOS and Windows (in Git Bash).
set -euo pipefail
export LC_ALL=C

if (($# != 1)); then
    echo "usage: scripts/third-party-licences.sh TARGET" >&2
    exit 2
fi
target=$1

cd "$(git rev-parse --show-toplevel)"
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT

# Whether the text in $scratch/text, on one line, holds the licence with an SPDX
# identifier. A licence not listed here never counts: read its terms before adding it.
holds() {
    case $1 in
        MIT) has "Permission is hereby granted, free of charge, to any person obtaining" ;;
        Apache-2.0) has "TERMS AND CONDITIONS FOR USE, REPRODUCTION, AND DISTRIBUTION" ;;
        BSD-3-Clause)
            has "Redistribution and use in source and binary forms" && has "Neither the name"
            ;;
        Zlib) has "Altered source versions must be plainly marked as such" ;;
        0BSD) has "Permission to use, copy, modify, and/or distribute this software" ;;
        Unlicense) has "This is free and unencumbered software" ;;
        Unicode-3.0) has "UNICODE LICENSE V3" ;;
        *) false ;;
    esac
}
has() {
    grep -qF -e "$1" "$scratch/text"
}

# Whether $scratch/text satisfies an SPDX expression of identifiers, AND, OR and
# parentheses: each identifier becomes 1 or 0, and the shell works out the rest.
satisfies() {
    local word sum=""
    for word in $(printf '%s\n' "$1" | sed 's/[()]/ & /g; s,/, OR ,g'); do
        case $word in
            "(" | ")") sum="$sum $word" ;;
            AND) sum="$sum &&" ;;
            OR) sum="$sum ||" ;;
            WITH) return 1 ;;
            *) if holds "$word"; then sum="$sum 1"; else sum="$sum 0"; fi ;;
        esac
    done
    [[ -n $sum ]] && ((sum))
}

# The crates linked in, as `name version`.
cargo tree --locked -p linking-disc --edges normal,no-proc-macro --target "$target" \
    --prefix none --format '{p}' |
    tr -d '\r' | awk 'NF { sub(/^v/, "", $2); print $1, $2 }' | sort -u > "$scratch/linked"

# Every crate of Cargo.lock that is not the workspace's own, as
# `name version|licence|directory`.
cargo metadata --locked --format-version 1 |
    jq -r '.workspace_members as $own | .packages[]
        | select(.id as $id | $own | index($id) | not)
        | "\(.name) \(.version)|\(.license // "")|" +
          (.manifest_path | gsub("\\\\"; "/") | sub("/[^/]*$"; ""))' |
    tr -d '\r' | sort > "$scratch/crates"

cat <<'END'
Third-party licences
====================

The linking-disc program is made of its own code, whose licence is in LICENSE; the
Terminus font, whose licence is in OFL.TXT; Rust's standard library, whose notices are in
RUST-LIBRARY-LICENCES.html; and the crates below. Each is given with its licence files.
Where a crate offers a choice of licences ("OR"), any one of them may be followed. Lines
listed from a crate's source files may be from parts of it that are not in the program.
END

failures=0
count=0
while IFS='|' read -r crate licence dir; do
    grep -qxF -e "$crate" "$scratch/linked" || continue
    count=$((count + 1))

    printf '\n\n%s\n%s\nLicence: %s\n' \
        "================================================================================" \
        "$crate" "$licence"

    (cd "$dir" && find . -type f ! -name '*.rs' \( -iname '*licen[cs]e*' \
        -o -iname 'copying*' -o -iname 'copyright*' -o -iname 'notice*' \
        -o -iname 'authors*' \) | sed 's,^\./,,' | sort) > "$scratch/files"
    : > "$scratch/all"
    while IFS= read -r file; do
        tr -d '\r' < "$dir/$file" > "$scratch/file"
        cat "$scratch/file" >> "$scratch/all"
        printf '\n--- %s ---\n\n' "$file"
        # With a line ending at its end, whether or not the file has one.
        awk '{ print }' "$scratch/file"
    done < "$scratch/files"

    tr -s '[:space:]' ' ' < "$scratch/all" > "$scratch/text"
    if ! satisfies "$licence"; then
        echo "error: $crate: no text found for its licence, '$licence', in $dir" >&2
        failures=$((failures + 1))
    fi

    # "Copyright" followed by a name, a year or a sign, not "copyright notice" and such.
    find "$dir" -type f -name '*.rs' -exec \
        grep -hE '[Cc]opyright +([A-Z0-9]|\([Cc]\)|©|ⓒ)' {} + |
        tr -d '\r' | sed -E 's,^[[:space:]/*!#]+,,; s,[[:space:]*/]+$,,' |
        sort -u > "$scratch/copyrights" || true
    if [[ -s $scratch/copyrights ]]; then
        printf '\n--- Copyright lines in its source files ---\n\n'
        cat "$scratch/copyrights"
    fi
done < "$scratch/crates"

# Every crate of the tree is either the workspace's own or was printed.
own=$(cargo metadata --locked --no-deps --format-version 1 |
    jq -r '.packages[] | "\(.name) \(.version)"' | tr -d '\r' |
    grep -cxF -f - "$scratch/linked") || true
linked=$(wc -l < "$scratch/linked")
if ((count == 0 || count + own != linked)); then
    echo "error: found $count third-party crates and $own of this workspace among the" \
        "$linked linked in" >&2
    exit 1
fi
if ((failures > 0)); then
    exit 1
fi
