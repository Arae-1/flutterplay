#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Builds the AppImage in a podman container. Run this script by hand on the build machine.
# Output: dist/flutterplay-<version>-<shorthash>-x86_64.AppImage in the repository.
set -euo pipefail

# The tools of the bundling step. Each download is checked against the SHA-256 value.
LINUXDEPLOY_URL=https://github.com/linuxdeploy/linuxdeploy/releases/download/1-alpha-20251107-1/linuxdeploy-x86_64.AppImage
LINUXDEPLOY_SHA256=c20cd71e3a4e3b80c3483cef793cda3f4e990aca14014d23c544ca3ce1270b4d
QT_PLUGIN_URL=https://github.com/linuxdeploy/linuxdeploy-plugin-qt/releases/download/1-alpha-20250213-1/linuxdeploy-plugin-qt-x86_64.AppImage
QT_PLUGIN_SHA256=15106be885c1c48a021198e7e1e9a48ce9d02a86dd0a1848f00bdbf3c1c92724
APPIMAGETOOL_URL=https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage
APPIMAGETOOL_SHA256=ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0

# The runtime file is the start code of the AppImage. appimagetool does not download it, because the container has no network access.
RUNTIME_URL=https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64
RUNTIME_SHA256=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d

IMAGE_TAG=flutterplay-appimage-build

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO="$(cd "$SCRIPT_DIR/../.." && pwd)"
DIST="$REPO/dist"
TOOLS="$DIST/appimage-tools"

if ! command -v podman >/dev/null; then
    echo "podman is not installed." >&2
    exit 1
fi

# Download a tool when the file is missing, and check the SHA-256 value in all cases.
fetch_tool() {
    local url="$1" sha="$2" file="$TOOLS/$(basename "$1")"
    if [ ! -f "$file" ]; then
        curl --fail --location --silent --show-error --output "$file.part" "$url"
        mv "$file.part" "$file"
    fi
    if ! echo "$sha  $file" | sha256sum --check --status; then
        rm -f "$file"
        echo "The SHA-256 value of $(basename "$file") is not correct. The file is deleted." >&2
        exit 1
    fi
}

mkdir -p "$TOOLS"
fetch_tool "$LINUXDEPLOY_URL" "$LINUXDEPLOY_SHA256"
fetch_tool "$QT_PLUGIN_URL" "$QT_PLUGIN_SHA256"
fetch_tool "$APPIMAGETOOL_URL" "$APPIMAGETOOL_SHA256"
fetch_tool "$RUNTIME_URL" "$RUNTIME_SHA256"

VERSION="$(sed -n 's/^project(flutterplay VERSION \([0-9.]*\).*/\1/p' "$REPO/CMakeLists.txt")"
HASH="$(git -C "$REPO" rev-parse --short HEAD)"
if ! git -C "$REPO" diff --quiet HEAD --; then
    HASH="$HASH-dirty"
fi
NAME="flutterplay-$VERSION-$HASH-x86_64.AppImage"

# The Rust version comes from the file that rustup reads. The image build fetches the crates of Cargo.lock.
RUST_TOOLCHAIN="$(sed -n 's/^channel *= *"\([^"]*\)".*/\1/p' "$REPO/rust/rust-toolchain.toml")"
CARGO_LOCK_SHA256="$(sha256sum "$REPO/rust/Cargo.lock" | cut -d' ' -f1)"

# The image build has the network. The rust directory is read-only and has no SELinux relabel.
podman build --tag "$IMAGE_TAG" --file "$SCRIPT_DIR/Containerfile" \
    --build-arg RUST_TOOLCHAIN="$RUST_TOOLCHAIN" \
    --build-arg CARGO_LOCK_SHA256="$CARGO_LOCK_SHA256" \
    --security-opt label=disable \
    --volume "$REPO/rust:/src-rust:ro" \
    "$SCRIPT_DIR"

# The build container has no network access. SELinux labels are off for the container, so the repository keeps its labels.
podman run --rm --network none \
    --security-opt label=disable \
    --volume "$REPO:/src:ro" \
    --volume "$TOOLS:/tools:ro" \
    --volume "$DIST:/out" \
    --env APPIMAGE_NAME="$NAME" \
    "$IMAGE_TAG" /src/packaging/appimage/build-in-container.sh

echo "$DIST/$NAME"
