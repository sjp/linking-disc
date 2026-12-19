#!/usr/bin/env bash
set -euo pipefail

claude_dir=${CLAUDE_CONFIG_DIR:-$HOME/.claude}
claude_json=${CLAUDE_CONFIG_DIR:-$HOME}/.claude.json

# The volume is root-owned on first creation, update to the container user.
mkdir -p "$claude_dir"
if [ "$(stat -c %u "$claude_dir")" != "$(id -u)" ]; then
    sudo chown -R "$(id -u):$(id -g)" "$claude_dir"
fi

# Skip onboarding and the per-folder trust dialog. Merge rather than overwrite.
claude_config=$(jq -n --arg dir "$PWD" '{
    hasCompletedOnboarding: true,
    projects: { ($dir): { hasTrustDialogAccepted: true } }
}')
if [ -f "$claude_json" ]; then
    jq --argjson add "$claude_config" '. * $add' "$claude_json" > "$claude_json.tmp"
else
    printf '%s\n' "$claude_config" > "$claude_json.tmp"
fi
mv "$claude_json.tmp" "$claude_json"

# The claude-code feature installs the package as root-owned, so
# in-place auto-updates fail with "no_permissions". Hand it to the container user.
npm_root=$(npm root -g)
if [ -d "$npm_root/@anthropic-ai" ]; then
    sudo chown -R "$(id -u):$(id -g)" "$npm_root/@anthropic-ai"
fi

# --- Pipeline tools -----------------------------------------------------------
# Debian packages come from a fixed snapshot.debian.org date so every container
# gets identical versions of ffmpeg, dvdauthor, etc. Bump the date deliberately,
# together with tool-versions.tsv (and the expected output hashes), when upgrading
# tools; see docs/tooling.md › Development environment.
debian_snapshot=20261201T000000Z

sudo tee /etc/apt/sources.list.d/debian.sources > /dev/null <<SOURCES
Types: deb
URIs: http://snapshot.debian.org/archive/debian/${debian_snapshot}
Suites: trixie trixie-updates
Components: main
Signed-By: /usr/share/keyrings/debian-archive-keyring.pgp
Check-Valid-Until: no

Types: deb
URIs: http://snapshot.debian.org/archive/debian-security/${debian_snapshot}
Suites: trixie-security
Components: main
Signed-By: /usr/share/keyrings/debian-archive-keyring.pgp
Check-Valid-Until: no
SOURCES

# ffmpeg      movie decode, MPEG-2 video and AC-3 audio encode
# dvdauthor   the dvdauthor authoring backend, kept to compare with the native one
# genisoimage the genisoimage image writer (-dvd-video -udf), kept to compare with the native one
# udftools, xorriso, 7zip, lsdvd, mediainfo   inspecting input and output images
# libdvdnav-dev, libdvdread-dev   the test that plays both authoring backends' discs
# faketime    the double build's varied build, run with the clock moved ahead
pipeline_packages=(
    build-essential pkg-config
    ffmpeg dvdauthor genisoimage
    udftools xorriso 7zip lsdvd mediainfo
    libdvdnav-dev libdvdread-dev
    faketime
)
sudo apt-get update -q
sudo DEBIAN_FRONTEND=noninteractive apt-get install -y -q --no-install-recommends \
    "${pipeline_packages[@]}"

# Install the toolchain named in rust-toolchain.toml now rather than on first build.
rustup show active-toolchain || rustup toolchain install

# Print the installed tool versions in the format of tool-versions.tsv, the list the
# pipeline checks them against, and show any difference. After bumping the snapshot
# date, copy the printed lines into tool-versions.tsv.
echo "--- tool versions (tool-versions.tsv format) ---"
installed=$(
    grep -v -e '^#' -e '^$' tool-versions.tsv |
    while IFS=$'\t' read -r tool package _ query _; do
        read -r stream args <<< "$query"
        package_version=$(dpkg-query -W -f '${Version}' "$package" 2>/dev/null || echo missing)
        if [ "$stream" = stderr ]; then
            # shellcheck disable=SC2086 # the arguments are split on purpose
            version=$("$tool" $args 2>&1 >/dev/null | head -n 1 || true)
        else
            # shellcheck disable=SC2086
            version=$("$tool" $args 2>/dev/null | head -n 1 || true)
        fi
        printf '%s\t%s\t%s\t%s\t%s\n' "$tool" "$package" "$package_version" "$query" "$version"
    done
)
printf '%s\n' "$installed"
if ! diff <(grep -v -e '^#' -e '^$' tool-versions.tsv) <(printf '%s\n' "$installed"); then
    echo "warning: the installed tools differ from tool-versions.tsv (< expected, > installed)" >&2
fi
rustc --version
cargo --version
