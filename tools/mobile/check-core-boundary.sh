#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Verifies that core/mobile Rust crates do not pull in forbidden desktop or Linux-only dependencies.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
RUST_DIR="$REPO_ROOT/rust"

usage() {
    cat <<'EOF'
Usage: tools/mobile/check-core-boundary.sh [--help]

Run 'cargo tree -e normal --locked' for every core/mobile crate (and bundled feature
variants for araeplay_core, araeplay_store, and araeplay_offline) and fail if any
forbidden desktop or Linux-specific dependency appears.
EOF
}

if [[ $# -gt 0 ]]; then
    case "$1" in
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
fi

if ! command -v cargo >/dev/null 2>&1 && [[ -d "$HOME/.cargo/bin" ]]; then
    export PATH="$HOME/.cargo/bin:$PATH"
fi

if ! command -v cargo >/dev/null 2>&1; then
    echo "cargo not found in PATH or \$HOME/.cargo/bin." >&2
    exit 1
fi

# Note: araeplay_theme is not a core crate. With its default feature `cxx` it is a desktop
# cxx bridge crate (imported by cxx_qt_import_crate in rust/CMakeLists.txt). Without the
# feature it is pure Rust, and the Android crate uses it that way. The script checks that case below.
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

BUNDLED_CRATES=(
    araeplay_core
    araeplay_store
    araeplay_offline
)

FORBIDDEN_DEPS=(
    araeplay_desktop
    araeplay_desktop_logic
    araeplay_platform_linux
    araeplay_mpv
    araeplay_hello
    araeplay_lyrics
    araeplay_group_ffi
    araeplay_group_ffi_testing
    cxx
    cxx-qt
    zbus
    oo7
    mdns-sd
    libmpv2
    libmpv2-sys
    ashpd
    uniffi
)

cd "$RUST_DIR"

failures=0

check_crate_tree() {
    local crate="$1"
    shift
    local tree_output
    local label="$crate"
    if [[ $# -gt 0 ]]; then
        label="$crate ($*)"
    fi

    if ! tree_output="$(cargo tree -e normal --locked -p "$crate" "$@" 2>&1)"; then
        printf '[FAIL] cargo tree failed for %s:\n%s\n' "$label" "$tree_output" >&2
        failures=$((failures + 1))
        return
    fi

    local crate_failed=0
    for dep in "${FORBIDDEN_DEPS[@]}"; do
        if grep -qE "(^|[^[:alnum:]_-])${dep}[[:space:]]+v[0-9]" <<<"$tree_output"; then
            printf '[FAIL] Forbidden dependency "%s" found in %s:\n' "$dep" "$label" >&2
            grep -E "(^|[^[:alnum:]_-])${dep}[[:space:]]+v[0-9]" <<<"$tree_output" >&2
            crate_failed=1
            failures=$((failures + 1))
        fi
    done

    if [[ "$crate_failed" -eq 0 ]]; then
        printf '[PASS] %s\n' "$label"
    fi
}

for crate in "${CORE_CRATES[@]}"; do
    check_crate_tree "$crate"
done

for crate in "${BUNDLED_CRATES[@]}"; do
    check_crate_tree "$crate" --features bundled
done

# The Android build of araeplay_theme has no cxx bridge.
check_crate_tree araeplay_theme --no-default-features

if [[ "$failures" -gt 0 ]]; then
    printf '\nCore boundary check failed (%d violation(s)).\n' "$failures" >&2
    exit 1
fi

printf '\nCore boundary check passed for all %d crate checks.\n' "$(( ${#CORE_CRATES[@]} + ${#BUNDLED_CRATES[@]} + 1 ))"
