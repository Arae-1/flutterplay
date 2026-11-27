#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Checks that the playback continues after the app is swiped away from the recent apps and with the screen off.
# Needs the emulator (emulator-ctl.sh), the installed app and test APKs, and the fake server bridge with
# `--stream-seconds 300` (see MOBILE_TESTING.md, "Playback service tests").
#
# usage: check-playback-background.sh <server url>
set -euo pipefail

if [ $# -ne 1 ]; then
    echo "usage: $0 <server url>" >&2
    exit 2
fi
url=$1
package=local.arae.flutterplay
folder=/sdcard/Android/data/$package/files
log=$(mktemp)

fail() {
    echo "FAIL: $*" >&2
    exit 1
}

wait_for_file() {
    local name=$1 limit=${2:-120}
    for _ in $(seq 1 "$limit"); do
        if adb shell "ls $folder/$name" >/dev/null 2>&1; then return 0; fi
        sleep 1
    done
    fail "the file $name did not appear"
}

position() {
    adb shell dumpsys media_session | grep -o 'state=PLAYING([0-9]*), position=[0-9]*' | head -1 | sed 's/.*position=//'
}

check_moves() {
    local first second
    first=$(position)
    sleep 3
    second=$(position)
    [ -n "$first" ] && [ -n "$second" ] && [ "$second" -gt "$first" ] || fail "the position does not move ($first, $second)"
    echo "ok: the position moves ($first -> $second)"
}

check_foreground() {
    adb shell dumpsys activity services $package | grep -q 'isForeground=true.*types=0x00000002' ||
        fail "the playback service is not in the foreground with the type mediaPlayback"
    echo "ok: the playback service is a foreground service of the type mediaPlayback"
}

adb shell rm -f "$folder/ready" "$folder/swiped" "$folder/screen-off" "$folder/swiped.ok" "$folder/screen-off.ok"
adb shell input keyevent KEYCODE_WAKEUP
adb shell am instrument -w -e serverUrl "$url" -e scripted true \
    -e class local.arae.flutterplay.playback.PlaybackServiceTest#theSongPlaysAfterTheSwipeAndWithTheScreenOff \
    $package.test/androidx.test.runner.AndroidJUnitRunner >"$log" 2>&1 &
instrument=$!
trap 'adb shell dumpsys deviceidle unforce >/dev/null 2>&1 || true; kill $instrument 2>/dev/null || true' EXIT

wait_for_file ready
check_foreground
check_moves

# Swipe the task away: the recent apps, then a swipe up on the card of the app.
size=$(adb shell wm size | grep -o '[0-9]*x[0-9]*' | tail -1)
width=${size%x*}
height=${size#*x}
# The test adds a blank task of its own in the package of the app. So the script swipes away the first card, and then the second one.
adb shell input keyevent KEYCODE_APP_SWITCH
sleep 4
for _ in 1 2; do
    adb shell input swipe $((width / 2)) $((height / 2)) $((width / 2)) $((height / 16)) 300
    sleep 3
done
if adb shell dumpsys activity activities | grep -q "ActivityRecord{.* $package/.MainActivity"; then fail "the activity of the app is still there"; fi
echo "ok: the activity of the app is gone"
check_foreground
check_moves
adb shell touch "$folder/swiped"
wait_for_file swiped.ok 30

# Screen off and deep Doze for 45 seconds.
adb shell input keyevent KEYCODE_POWER
sleep 3
adb shell dumpsys power | grep -q 'mWakefulness=Asleep' || fail "the screen is not off"
adb shell dumpsys deviceidle force-idle >/dev/null
sleep 45
check_foreground
check_moves
adb shell touch "$folder/screen-off"
wait_for_file screen-off.ok 30
adb shell dumpsys deviceidle unforce >/dev/null
adb shell input keyevent KEYCODE_WAKEUP
wait "$instrument" || fail "the instrumented test failed: $(tail -5 "$log")"
echo "PASS: the playback continues after the swipe and with the screen off"
