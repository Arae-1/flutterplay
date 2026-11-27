#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Checks the download job and its notification (OFFLINE_DESIGN.md, milestone O7) with the test OfflineJobTest. It runs four groups:
#   all      the tests that need one process: run by the shell, pause and resume, the constraint, a timeout, a stop for a constraint
#   denied   the job with the permission POST_NOTIFICATIONS denied
#   kill     the process ends with SIGKILL while a file loads (the phases kill-1 and kill-2)
#   stop     the same with `am force-stop` (not the button Stop of the Task Manager: no adb command presses it)
# Needs the emulator (emulator-ctl.sh), the installed app and test APKs, and `flutterplay-fakeserver` ($FLUTTERPLAY_FAKESERVER) with the
# options `serveSongFiles`, `songFileBytes`, and `fileBytesPerSecond`. Set ANDROID_SERIAL when more than one device is connected.
# The script starts the fake server. Do not start the bridge yourself.
#
# usage: check-offline-job.sh [all|denied|kill|stop]...   (no argument runs all four groups)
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

fail() {
    echo "FAIL: $*" >&2
    exit 1
}

# usage: instrument <phase or ""> <test method or ""> : run the test and fail when the result is not OK
instrument() {
    local phase=$1 method=$2 args=()
    [ -n "$phase" ] && args+=(-e phase "$phase")
    local class=local.arae.flutterplay.ui.OfflineJobTest
    [ -n "$method" ] && class=$class#$method
    adb shell am instrument -w -e serverUrl "$url" "${args[@]}" -e class "$class" "$runner" >"$work/instrument.txt" 2>&1 || true
    cat "$work/instrument.txt"
    grep -q '^OK (' "$work/instrument.txt" || fail "the group ${phase:-all} failed"
}

parts() { adb shell run-as "$package" find files -name '*.part' -size +78k 2>/dev/null | tr -d '\r'; }
# The sizes in bytes of the .part files, for the report.
part_sizes() { adb shell run-as "$package" find files -name '*.part' -exec wc -c {} + 2>/dev/null | tr -d '\r' | awk '$2 != "total" {printf "%s ", $1}'; echo; }

# usage: kill_run <kill|stop> : phase 1 runs in the background, the script ends the process, phase 2 checks the restart
kill_run() {
    local how=$1
    adb shell am instrument -w -e serverUrl "$url" -e phase kill-1 -e class local.arae.flutterplay.ui.OfflineJobTest#beforeTheKill "$runner" >"$work/kill-1.log" 2>&1 &
    local instrument_pid=$!
    for _ in $(seq 1 240); do [ -n "$(parts)" ] && break; sleep 0.5; done
    [ -n "$(parts)" ] || { kill "$instrument_pid" 2>/dev/null || true; fail "no .part file with data appeared"; }
    echo "part file sizes before the $how: $(part_sizes)"
    adb shell dumpsys jobscheduler | grep -E "JOB #.*$package" -A12 | head -16 || true
    if [ "$how" = kill ]; then
        adb shell run-as "$package" kill -9 "$(adb shell pidof "$package" | tr -d '\r')"
    else
        adb shell am force-stop "$package"
    fi
    wait "$instrument_pid" || true
    echo "part file sizes right after the $how: $(part_sizes)"
    echo "the job after the $how:"
    adb shell dumpsys jobscheduler | grep -E "JOB #.*$package" -A3 | head -6 || echo "(no job)"
    # The check only reports it: does the system start the app again by itself, without a visit of the user?
    sleep 45
    if [ -n "$(adb shell pidof "$package" | tr -d '\r')" ]; then echo "45 s after the $how: the process runs again"; else echo "45 s after the $how: no process"; fi
    echo "part file sizes 45 s after the $how: $(part_sizes)"
    instrument kill-2 afterTheKill
}

adb shell pm grant "$package" android.permission.ACCESS_LOCAL_NETWORK
adb shell pm grant "$package" android.permission.POST_NOTIFICATIONS
"$script_dir/fakeserver-bridge.sh" --url-file "$work/url.txt" -- --artists 100 --albums 10 --songs 3 >"$work/bridge.log" 2>&1 &
bridge_pid=$!
for _ in $(seq 1 50); do [ -s "$work/url.txt" ] && break; sleep 0.2; done
url=$(cat "$work/url.txt")

selected=("$@")
[ ${#selected[@]} -eq 0 ] && selected=(all denied kill stop)
for group in "${selected[@]}"; do
    case $group in
        all) instrument "" "" ;;
        denied)
            # The revoke ends the process of the app. The flags go back to the state of a new install.
            adb shell pm revoke "$package" android.permission.POST_NOTIFICATIONS
            adb shell pm clear-permission-flags "$package" android.permission.POST_NOTIFICATIONS user-set
            adb shell pm clear-permission-flags "$package" android.permission.POST_NOTIFICATIONS user-fixed
            instrument denied ""
            adb shell pm grant "$package" android.permission.POST_NOTIFICATIONS
            ;;
        kill | stop) kill_run "$group" ;;
        *) fail "unknown group $group" ;;
    esac
done
echo "PASS: the checks of the download job passed"
