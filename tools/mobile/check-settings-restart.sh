#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Checks that the settings survive a restart of the app. It runs the test SettingsRestartTest in two phases and stops the app
# between them. Needs the emulator (emulator-ctl.sh), the installed app and test APKs, and the fake server bridge with
# `--artists 100 --albums 10 --songs 3` (see MOBILE_TESTING.md, "Settings tests").
#
# usage: check-settings-restart.sh <server url>
set -euo pipefail

if [ $# -ne 1 ]; then
    echo "usage: $0 <server url>" >&2
    exit 2
fi
url=$1
package=local.arae.flutterplay
runner=$package.test/androidx.test.runner.AndroidJUnitRunner

run_phase() {
    local phase=$1
    adb shell am instrument -w -e serverUrl "$url" -e phase "$phase" \
        -e class local.arae.flutterplay.ui.SettingsRestartTest "$runner" | tee /dev/stderr | grep -q '^OK (' ||
        { echo "FAIL: the phase $phase failed" >&2; exit 1; }
}

adb shell pm grant "$package" android.permission.ACCESS_LOCAL_NETWORK
run_phase write
adb shell am force-stop "$package"
run_phase check
echo "PASS: the settings survived the restart"
