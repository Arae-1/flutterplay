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
  4. cargo ndk -t arm64-v8a -t armeabi-v7a -t x86_64 check -p araeplay_core --features bundled --locked
  5. cargo test --locked across all 14 core crates

Options:
  --fakeserver <path>    Path to araeplay-fakeserver binary (default: $ARAEPLAY_FAKESERVER or build/bin/araeplay-fakeserver)
  --require-fakeserver   Fail if araeplay-fakeserver is not found instead of running --lib tests only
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
    araeplay_types
    araeplay_platform
    araeplay_api
    araeplay_store
    araeplay_queue
    araeplay_playback
    araeplay_offline
    araeplay_lrc
    araeplay_group_wire
    araeplay_group_crypto
    araeplay_group_sync
    araeplay_group_discovery
    araeplay_group
    araeplay_core
)

echo "==> Step 1/5: Core boundary check"
"$SCRIPT_DIR/check-core-boundary.sh"

cd "$RUST_DIR"

echo "==> Step 2/5: cargo fmt --all --check"
cargo fmt --all --check

echo "==> Step 3/5: cargo clippy --workspace --all-targets --locked -- -D warnings"
cargo clippy --workspace --all-targets --locked -- -D warnings

echo "==> Step 4/5: Android NDK check for araeplay_core (--features bundled)"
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
cargo ndk -t arm64-v8a -t armeabi-v7a -t x86_64 check -p araeplay_core --features bundled --locked

echo "==> Step 5/5: Core crate tests"
FAKESERVER_PATH=""
if [[ -n "$FAKESERVER_ARG" ]]; then
    if [[ ! -f "$FAKESERVER_ARG" ]]; then
        echo "Specified --fakeserver path does not exist: $FAKESERVER_ARG" >&2
        exit 1
    fi
    FAKESERVER_PATH="$(cd "$(dirname "$FAKESERVER_ARG")" && pwd)/$(basename "$FAKESERVER_ARG")"
elif [[ -n "${ARAEPLAY_FAKESERVER:-}" ]]; then
    if [[ ! -f "$ARAEPLAY_FAKESERVER" ]]; then
        echo "ARAEPLAY_FAKESERVER points to a missing file: $ARAEPLAY_FAKESERVER" >&2
        exit 1
    fi
    FAKESERVER_PATH="$ARAEPLAY_FAKESERVER"
elif [[ -f "$REPO_ROOT/build/bin/araeplay-fakeserver" ]]; then
    FAKESERVER_PATH="$REPO_ROOT/build/bin/araeplay-fakeserver"
fi

PACKAGE_ARGS=()
for crate in "${CORE_CRATES[@]}"; do
    PACKAGE_ARGS+=(-p "$crate")
done

if [[ -n "$FAKESERVER_PATH" ]]; then
    export ARAEPLAY_FAKESERVER="$FAKESERVER_PATH"
    echo "Using araeplay-fakeserver: $ARAEPLAY_FAKESERVER"
    cargo test --locked "${PACKAGE_ARGS[@]}"
else
    build_msg="araeplay-fakeserver not found (checked --fakeserver, \$ARAEPLAY_FAKESERVER, and build/bin/araeplay-fakeserver).
To build it for full integration tests:
  cmake -S . -B build -G Ninja
  cmake --build build --target araeplay-fakeserver"
    if [[ "$REQUIRE_FAKESERVER" -eq 1 ]]; then
        echo "$build_msg" >&2
        exit 1
    fi
    echo "$build_msg"
    echo "Running --lib unit tests only."
    cargo test --locked --lib "${PACKAGE_ARGS[@]}"
fi

echo "Mobile core verification passed."
