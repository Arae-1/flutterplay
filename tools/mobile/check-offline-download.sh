#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Checks the first download from end to end (OFFLINE_DESIGN.md, milestone O4): pin an album in the app, watch the notification and the
# state of the toggle, stop the fake server, and play a downloaded song. It runs the test DownloadFlowTest in two phases.
# Needs the emulator (emulator-ctl.sh), the installed app and test APKs, and `flutterplay-fakeserver` ($FLUTTERPLAY_FAKESERVER).
# The script starts the fake server and stops it between the phases. Do not start the bridge yourself.
#
# usage: check-offline-download.sh
set -euo pipefail

package=local.arae.flutterplay
runner=$package.test/androidx.test.runner.AndroidJUnitRunner
script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
work=$(mktemp -d)
bridge_pid=""
stop_bridge() {
    if [ -n "$bridge_pid" ]; then
        kill "$bridge_pid" 2>/dev/null || true
        wait "$bridge_pid" 2>/dev/null || true
        bridge_pid=""
    fi
}
trap 'stop_bridge; rm -rf "$work"' EXIT

run_phase() {
    local phase=$1 url=$2
    adb shell am instrument -w -e serverUrl "$url" -e phase "$phase" \
        -e class "local.arae.flutterplay.ui.DownloadFlowTest" "$runner" | tee /dev/stderr | grep -q '^OK (' ||
        { echo "FAIL: the phase $phase failed" >&2; exit 1; }
}

adb shell pm grant "$package" android.permission.ACCESS_LOCAL_NETWORK
adb shell pm grant "$package" android.permission.POST_NOTIFICATIONS
"$script_dir/fakeserver-bridge.sh" --url-file "$work/url.txt" -- --artists 100 --albums 10 --songs 3 --stream-seconds 30 >"$work/bridge.log" 2>&1 &
bridge_pid=$!
for _ in $(seq 1 50); do [ -s "$work/url.txt" ] && break; sleep 0.2; done
url=$(cat "$work/url.txt")
run_phase pin "$url"
stop_bridge
adb shell am force-stop "$package"
run_phase play "$url"
echo "PASS: the album downloaded, and the song played from the file with no server"
