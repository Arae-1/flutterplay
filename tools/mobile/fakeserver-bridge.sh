#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Starts flutterplay-fakeserver and bridges its local TCP port to an Android device/emulator via adb reverse.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
ANDROID_HOME="${ANDROID_HOME:-$HOME/Android/Sdk}"
ADB="$ANDROID_HOME/platform-tools/adb"

FAKESERVER_ARG=""
URL_FILE=""
NO_ADB=0
EXTRA_ARGS=()

usage() {
    cat <<'EOF'
Usage: tools/mobile/fakeserver-bridge.sh [OPTIONS] [-- FAKESERVER_ARGS...]

Start flutterplay-fakeserver and expose it to a connected Android emulator/device
at the same http://127.0.0.1:<port> URL using 'adb reverse'.

Options:
  --fakeserver <path>  Path to flutterplay-fakeserver binary
                       (default: $FLUTTERPLAY_FAKESERVER or build/bin/flutterplay-fakeserver)
  --url-file <path>    Write the base URL (http://127.0.0.1:<port>) to <path>
  --no-adb             Skip 'adb reverse' (for host-only testing)
  -h, --help           Show this help message

Any additional flags (such as --stream-seconds 30, --artists 5, --no-native)
are forwarded directly to flutterplay-fakeserver.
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
        --url-file)
            if [[ $# -lt 2 || -z "$2" ]]; then
                echo "--url-file requires a path argument." >&2
                exit 2
            fi
            URL_FILE="$2"
            shift 2
            ;;
        --no-adb)
            NO_ADB=1
            shift
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        --)
            shift
            EXTRA_ARGS+=("$@")
            break
            ;;
        *)
            EXTRA_ARGS+=("$1")
            shift
            ;;
    esac
done

FAKESERVER_BIN=""
if [[ -n "$FAKESERVER_ARG" ]]; then
    FAKESERVER_BIN="$FAKESERVER_ARG"
elif [[ -n "${FLUTTERPLAY_FAKESERVER:-}" ]]; then
    FAKESERVER_BIN="$FLUTTERPLAY_FAKESERVER"
else
    FAKESERVER_BIN="$REPO_ROOT/build/bin/flutterplay-fakeserver"
fi

if [[ ! -x "$FAKESERVER_BIN" ]]; then
    cat >&2 <<EOF
flutterplay-fakeserver binary not found or not executable: $FAKESERVER_BIN
Build it first with:
  cmake -S . -B build -G Ninja
  cmake --build build --target flutterplay-fakeserver
EOF
    exit 1
fi

if [[ "$NO_ADB" -eq 0 && ! -x "$ADB" ]]; then
    echo "adb not found at $ADB (pass --no-adb for host-only testing)." >&2
    exit 1
fi

TMP_DIR="$(mktemp -d)"
STDOUT_FILE="$TMP_DIR/stdout.txt"
SERVER_PID=""
PORT=""
ADB_REVERSED=0

cleanup() {
    local exit_code=$?
    trap - EXIT INT TERM

    if [[ "$ADB_REVERSED" -eq 1 && -n "$PORT" && -x "$ADB" ]]; then
        "$ADB" reverse --remove "tcp:$PORT" >/dev/null 2>&1 || true
    fi

    if [[ -n "$SERVER_PID" ]] && kill -0 "$SERVER_PID" 2>/dev/null; then
        kill "$SERVER_PID" 2>/dev/null || true
        wait "$SERVER_PID" 2>/dev/null || true
    fi

    rm -rf "$TMP_DIR"
    exit "$exit_code"
}

trap cleanup EXIT INT TERM

"$FAKESERVER_BIN" "${EXTRA_ARGS[@]}" >"$STDOUT_FILE" &
SERVER_PID=$!

BASE_URL=""
for _ in $(seq 1 100); do
    if ! kill -0 "$SERVER_PID" 2>/dev/null; then
        echo "flutterplay-fakeserver exited before printing its URL." >&2
        exit 1
    fi
    if [[ -s "$STDOUT_FILE" ]]; then
        first_line="$(head -n 1 "$STDOUT_FILE" | tr -d '\r\n')"
        if [[ -n "$first_line" ]]; then
            BASE_URL="$first_line"
            break
        fi
    fi
    sleep 0.1
done

if [[ -z "$BASE_URL" ]]; then
    echo "Timed out waiting for flutterplay-fakeserver URL." >&2
    exit 1
fi

if [[ "$BASE_URL" =~ ^https?://[^:/]+:([0-9]+)$ ]]; then
    PORT="${BASH_REMATCH[1]}"
else
    echo "Unexpected URL printed by flutterplay-fakeserver: $BASE_URL" >&2
    exit 1
fi

if [[ "$NO_ADB" -eq 0 ]]; then
    "$ADB" reverse "tcp:$PORT" "tcp:$PORT"
    ADB_REVERSED=1
fi

if [[ -n "$URL_FILE" ]]; then
    mkdir -p "$(dirname "$URL_FILE")"
    printf '%s\n' "$BASE_URL" >"$URL_FILE"
fi

echo "FakeNavidrome URL: $BASE_URL"
echo "Control base URL:  $BASE_URL/__control/state"
echo "Default account:   ann / correct horse"
if [[ "$NO_ADB" -eq 0 ]]; then
    echo "ADB reverse active: tcp:$PORT -> tcp:$PORT"
else
    echo "ADB reverse skipped (--no-adb)."
fi
echo "Press Ctrl-C to stop."

wait "$SERVER_PID"
