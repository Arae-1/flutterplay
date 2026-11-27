#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Runs boundary checks, formatting, clippy, Android NDK cross-checks, and Rust tests for core crates.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
RUST_DIR="$REPO_ROOT/rust"

FAKESERVER_ARG=""
REQUIRE_FAKESERVER=0

usage() {
    cat <<'EOF'
Usage: tools/mobile/test-mobile-core.sh [OPTIONS]

Run the mobile core verification suite:
  1. tools/mobile/check-core-boundary.sh
  2. cargo fmt --all --check
  3. cargo clippy --workspace --all-targets --locked -- -D warnings
  4. cargo ndk -t arm64-v8a -t armeabi-v7a -t x86_64 check -p flutterplay_core --features bundled --locked
  5. cargo test --locked across all 14 core crates

Options:
  --fakeserver <path>    Path to flutterplay-fakeserver binary (default: $FLUTTERPLAY_FAKESERVER or build/bin/flutterplay-fakeserver)
  --require-fakeserver   Fail if flutterplay-fakeserver is not found instead of running --lib tests only
  -h, --help             Show this help message
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --fakeserver)
            if [[ $# -lt 2 || -z "$2" ]]; then
                echo "--fakeserver requires a path argument." >&2
                exit 2
            fi
            FAKESERVER_ARG="$2"
            shift 2
            ;;
        --require-fakeserver)
            REQUIRE_FAKESERVER=1
            shift
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            echo "Unknown argument: $1" >&2
            usage >&2
            exit 2
            ;;
    esac
done

if ! command -v cargo >/dev/null 2>&1 && [[ -d "$HOME/.cargo/bin" ]]; then
    export PATH="$HOME/.cargo/bin:$PATH"
fi

if ! command -v cargo >/dev/null 2>&1; then
    echo "cargo not found in PATH or \$HOME/.cargo/bin." >&2
    exit 1
fi

CORE_CRATES=(
    flutterplay_types
    flutterplay_platform
    flutterplay_api
    flutterplay_store
    flutterplay_queue
    flutterplay_playback
    flutterplay_offline
    flutterplay_lrc
    flutterplay_group_wire
    flutterplay_group_crypto
    flutterplay_group_sync
    flutterplay_group_discovery
    flutterplay_group
    flutterplay_core
)

echo "==> Step 1/5: Core boundary check"
"$SCRIPT_DIR/check-core-boundary.sh"

cd "$RUST_DIR"

echo "==> Step 2/5: cargo fmt --all --check"
cargo fmt --all --check

echo "==> Step 3/5: cargo clippy --workspace --all-targets --locked -- -D warnings"
cargo clippy --workspace --all-targets --locked -- -D warnings

echo "==> Step 4/5: Android NDK check for flutterplay_core (--features bundled)"
ANDROID_HOME="${ANDROID_HOME:-$HOME/Android/Sdk}"
if [[ -z "${ANDROID_NDK_HOME:-}" ]]; then
    if [[ -d "$ANDROID_HOME/ndk/30.0.16248370" ]]; then
        export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/30.0.16248370"
    elif [[ -d "$ANDROID_HOME/ndk" ]]; then
        latest_ndk="$(find "$ANDROID_HOME/ndk" -mindepth 1 -maxdepth 1 -type d | sort -V | tail -n 1 || true)"
        if [[ -n "$latest_ndk" ]]; then
            export ANDROID_NDK_HOME="$latest_ndk"
        fi
    fi
fi

if [[ -z "${ANDROID_NDK_HOME:-}" || ! -d "$ANDROID_NDK_HOME" ]]; then
    echo "ANDROID_NDK_HOME is not set and no NDK was found under $ANDROID_HOME/ndk." >&2
    exit 1
fi
echo "Using ANDROID_NDK_HOME=$ANDROID_NDK_HOME"
cargo ndk -t arm64-v8a -t armeabi-v7a -t x86_64 check -p flutterplay_core --features bundled --locked

echo "==> Step 5/5: Core crate tests"
FAKESERVER_PATH=""
if [[ -n "$FAKESERVER_ARG" ]]; then
    if [[ ! -f "$FAKESERVER_ARG" ]]; then
        echo "Specified --fakeserver path does not exist: $FAKESERVER_ARG" >&2
        exit 1
    fi
    FAKESERVER_PATH="$(cd "$(dirname "$FAKESERVER_ARG")" && pwd)/$(basename "$FAKESERVER_ARG")"
elif [[ -n "${FLUTTERPLAY_FAKESERVER:-}" ]]; then
    if [[ ! -f "$FLUTTERPLAY_FAKESERVER" ]]; then
        echo "FLUTTERPLAY_FAKESERVER points to a missing file: $FLUTTERPLAY_FAKESERVER" >&2
        exit 1
    fi
    FAKESERVER_PATH="$FLUTTERPLAY_FAKESERVER"
elif [[ -f "$REPO_ROOT/build/bin/flutterplay-fakeserver" ]]; then
    FAKESERVER_PATH="$REPO_ROOT/build/bin/flutterplay-fakeserver"
fi

PACKAGE_ARGS=()
for crate in "${CORE_CRATES[@]}"; do
    PACKAGE_ARGS+=(-p "$crate")
done

if [[ -n "$FAKESERVER_PATH" ]]; then
    export FLUTTERPLAY_FAKESERVER="$FAKESERVER_PATH"
    echo "Using flutterplay-fakeserver: $FLUTTERPLAY_FAKESERVER"
    cargo test --locked "${PACKAGE_ARGS[@]}"
else
    build_msg="flutterplay-fakeserver not found (checked --fakeserver, \$FLUTTERPLAY_FAKESERVER, and build/bin/flutterplay-fakeserver).
To build it for full integration tests:
  cmake -S . -B build -G Ninja
  cmake --build build --target flutterplay-fakeserver"
    if [[ "$REQUIRE_FAKESERVER" -eq 1 ]]; then
        echo "$build_msg" >&2
        exit 1
    fi
    echo "$build_msg"
    echo "Running --lib unit tests only."
    cargo test --locked --lib "${PACKAGE_ARGS[@]}"
fi

echo "Mobile core verification passed."
