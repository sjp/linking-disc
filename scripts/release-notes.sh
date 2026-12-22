#!/usr/bin/env bash
# Print a version's section of CHANGELOG.md as the text of its GitHub release:
#
#     scripts/release-notes.sh X.Y.Z
#
# Fails unless the section exists, is headed `## X.Y.Z (YYYY-MM-DD)` and has text.
#
# The text is changed in two ways, because GitHub shows a release's text differently
# from a file: wrapped lines are joined, as each line break would be kept, and links to
# files of the repository are made absolute, pointing at the release's tag.
set -euo pipefail

if (($# != 1)); then
    echo "usage: scripts/release-notes.sh X.Y.Z" >&2
    exit 2
fi
version=$1
repository=${GITHUB_REPOSITORY:-sjp/linking-disc}

cd "$(git rev-parse --show-toplevel)"

heading=$(awk -v version="$version" '$1 == "##" && $2 "" == version { print; exit }' CHANGELOG.md)
if [[ -z $heading ]]; then
    echo "CHANGELOG.md has no section for $version" >&2
    exit 1
fi
if [[ ! $heading =~ ^##\ [0-9.]+\ \([0-9]{4}-[0-9]{2}-[0-9]{2}\)$ ]]; then
    echo "CHANGELOG.md: expected '## $version (YYYY-MM-DD)', found '$heading'" >&2
    exit 1
fi

notes=$(
    awk -v version="$version" '
        function flush() { if (held != "") print held; held = "" }
        $1 == "##" { flush(); inside = ($2 "" == version); next }
        !inside { next }
        /^ *```/ { flush(); print; code = !code; next }
        code { print; next }
        /^ *$/ { flush(); print ""; next }
        /^(#|\|)/ { flush(); print; next }
        /^ *([-*]|[0-9]+\.) / { flush(); held = $0; next }
        held != "" { sub(/^ +/, ""); held = held " " $0; next }
        { held = $0 }
        END { flush() }
    ' CHANGELOG.md |
        sed -E "s~\]\(([^):#]+(#[^)]*)?)\)~](https://github.com/$repository/blob/v$version/\1)~g"
)
if [[ -z ${notes//[[:space:]]/} ]]; then
    echo "CHANGELOG.md: the section for $version is empty" >&2
    exit 1
fi
# Without the blank lines that follow the heading.
printf '%s\n' "$notes" | sed '/./,$!d'
