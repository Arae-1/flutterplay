#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Checks a release APK on a device or on the emulator: install, sign in through the screens, play a song,
# stop it with the button of the notification, pin an album, download its files, and look for crashes. See MOBILE_TESTING.md, "Release build".
#
# usage: tools/mobile/check-release.sh <release apk> <server url>
#
# The script removes the installed app first (the release key differs from the debug key), so the saved server
# and the settings of the app go. The server shall run with `--stream-seconds 300` (fakeserver-bridge.sh).
set -euo pipefail

if [ $# -ne 2 ]; then
    echo "usage: $0 <release apk> <server url>" >&2
    exit 2
fi
apk=$1
server=$2
package=local.arae.flutterplay
sdk=${ANDROID_HOME:-$HOME/Android/Sdk}
adb=${ADB:-$sdk/platform-tools/adb}
work=$(mktemp -d)

# The script changes three system settings. It reads them first and writes them back when it ends, also after an error.
setting() { "$adb" shell settings get "$1" "$2" | tr -d '\r'; }
restore_setting() {
    if [ "$3" = "null" ] || [ -z "$3" ]; then
        "$adb" shell settings delete "$1" "$2" >/dev/null 2>&1 || true
    else
        "$adb" shell settings put "$1" "$2" "$3" >/dev/null 2>&1 || true
    fi
}
old_finish=$(setting global always_finish_activities)
old_auto_rotation=$(setting system accelerometer_rotation)
old_rotation=$(setting system user_rotation)
cleanup() {
    restore_setting global always_finish_activities "$old_finish"
    restore_setting system user_rotation "$old_rotation"
    restore_setting system accelerometer_rotation "$old_auto_rotation"
    rm -rf "$work"
}
trap cleanup EXIT

fail() {
    echo "FAIL: $*" >&2
    exit 1
}

# Dump the screen to $work/ui.xml.
dump() {
    "$adb" shell uiautomator dump /sdcard/flutterplay-ui.xml >/dev/null
    "$adb" pull /sdcard/flutterplay-ui.xml "$work/ui.xml" >/dev/null
}

# Print "x y" (the centre) of the n-th node (default 0) whose text, description, or class matches. Exit 1 when there is none.
# usage: find <attribute> <value> [index]
find_node() {
    python3 -I - "$work/ui.xml" "$1" "$2" "${3:-0}" <<'PY'
import re, sys, xml.etree.ElementTree as ET
path, attribute, value, index = sys.argv[1], sys.argv[2], sys.argv[3], int(sys.argv[4])
hits = []
for node in ET.parse(path).iter("node"):
    if node.get(attribute) == value:
        x1, y1, x2, y2 = map(int, re.findall(r"\d+", node.get("bounds")))
        hits.append(((x1 + x2) // 2, (y1 + y2) // 2))
if index >= len(hits):
    sys.exit(1)
print(*hits[index])
PY
}

# Wait up to 60 seconds for a node, then tap it.
tap() {
    local attribute=$1 value=$2 index=${3:-0} point
    for _ in $(seq 60); do
        dump
        if point=$(find_node "$attribute" "$value" "$index"); then
            # shellcheck disable=SC2086
            "$adb" shell input tap $point
            return 0
        fi
        sleep 1
    done
    fail "no node with $attribute=\"$value\""
}

# Type a text one character at a time. `input text` with a whole string can reorder characters in a Compose text field.
type_text() {
    local text=$1 commands="" char i
    for ((i = 0; i < ${#text}; i++)); do
        char=${text:i:1}
        if [ "$char" = " " ]; then char="%s"; fi
        commands+="input text '$char'; sleep 0.15; "
    done
    "$adb" shell "$commands"
}

# Print the number of nodes whose attribute has the value.
count_nodes() {
    python3 -I - "$work/ui.xml" "$1" "$2" <<'PY'
import sys, xml.etree.ElementTree as ET
print(sum(1 for node in ET.parse(sys.argv[1]).iter("node") if node.get(sys.argv[2]) == sys.argv[3]))
PY
}

wait_for() {
    local attribute=$1 value=$2
    for _ in $(seq 60); do
        dump
        if find_node "$attribute" "$value" >/dev/null; then return 0; fi
        sleep 1
    done
    fail "no node with $attribute=\"$value\""
}

echo "Install the release APK (the old app goes first)."
"$adb" uninstall "$package" >/dev/null 2>&1 || true
"$adb" install "$apk" >/dev/null
"$adb" shell pm grant "$package" android.permission.POST_NOTIFICATIONS
"$adb" shell pm grant "$package" android.permission.ACCESS_LOCAL_NETWORK || true
"$adb" logcat -c

echo "Start the app and sign in."
"$adb" shell cmd statusbar collapse
"$adb" shell input keyevent KEYCODE_WAKEUP
"$adb" shell am start -n "$package/.MainActivity" >/dev/null
wait_for text "Sign in"
tap class android.widget.EditText 0
type_text "$server"
tap class android.widget.EditText 1
type_text ann
tap class android.widget.EditText 2
type_text "correct horse"
"$adb" shell input keyevent KEYCODE_BACK   # closes the keyboard
tap text "Connect anyway"
tap text "Sign in"
wait_for text "Albums"

echo "Play an album."
tap text "Albums"
tap text "Album 0000-0"
wait_for text "Song 0000-0-00"
tap text "Play"
wait_for content-desc "Pause"
sleep 3
state=$("$adb" shell dumpsys media_session | grep -m1 -o "state=PlaybackState {state=[A-Z_]*([0-9]*), position=[0-9]*" || true)
echo "Session: $state"
case "$state" in
    *"state=PLAYING"*|*"state=3"*) ;;
    *) fail "the media session does not play" ;;
esac
"$adb" shell dumpsys activity services "$package" | grep -q PlaybackService || fail "the playback service does not run"
"$adb" shell dumpsys activity services "$package" | grep -q "isForeground=true.*types=0x00000002" ||
    fail "the playback service is not a foreground service of the type mediaPlayback"
echo "Stop with the notification."
"$adb" shell cmd statusbar expand-notifications
sleep 2
tap content-desc "Stop"
sleep 3
if "$adb" shell dumpsys activity services "$package" | grep -q "ServiceRecord.*PlaybackService"; then
    fail "the playback service still runs after Stop"
fi
"$adb" shell cmd statusbar collapse

echo "Restore the screen after the system destroys the activity (the navigation keys are serialized)."
"$adb" shell settings put global always_finish_activities 1
"$adb" shell input keyevent KEYCODE_HOME
sleep 2
"$adb" shell am start -n "$package/.MainActivity" >/dev/null
wait_for text "Song 0000-0-00"
restore_setting global always_finish_activities "$old_finish"

echo "Turn the screen (the activity is made again)."
"$adb" shell settings put system accelerometer_rotation 0
"$adb" shell settings put system user_rotation 1
wait_for content-desc "Back"   # the album screen shows (its songs are below the cover in landscape)
"$adb" shell settings put system user_rotation 0
wait_for text "Song 0000-0-00"

echo "Pin the album (OFFLINE_DESIGN.md, O5): the core, the state of the downloads, and the icons of the rows work in the R8 build."
tap content-desc "Available offline" 0   # the toggle of the album screen
# A song row shows its state. The emulator has a mobile network that costs data, so the downloads wait for Wi-Fi. A phone with Wi-Fi downloads.
pinned=""
for _ in $(seq 60); do
    dump
    if [ "$(count_nodes content-desc "Waits for Wi-Fi")" -gt 0 ] || [ "$(count_nodes content-desc "Downloading")" -gt 0 ] ||
        [ "$(count_nodes content-desc "Available offline")" -gt 1 ]; then
        pinned=yes
        break
    fi
    sleep 1
done
[ -n "$pinned" ] || fail "the songs of the pinned album show no state"

echo "Download the files (OFFLINE_DESIGN.md, O6): turn the rule \"Download only on Wi-Fi\" off on the page of the downloads."
"$adb" shell input keyevent KEYCODE_BACK   # the album screen closes: the list of the albums shows
"$adb" shell input keyevent KEYCODE_BACK   # Home
wait_for text "Albums"
tap content-desc "Settings"
wait_for text "Home grid"
tap text "Downloads"
wait_for text "Download only on Wi-Fi"
tap text "Download only on Wi-Fi"
# The used space shows the number of the files on the device: "3 songs" at the end of the value.
downloaded=""
for _ in $(seq 120); do
    dump
    if python3 -I - "$work/ui.xml" <<'PY'
import sys, xml.etree.ElementTree as ET
sys.exit(0 if any((node.get("text") or "").endswith("(3 songs)") for node in ET.parse(sys.argv[1]).iter("node")) else 1)
PY
    then
        downloaded=yes
        break
    fi
    sleep 1
done
[ -n "$downloaded" ] || fail "the files of the pinned album did not come to the device"

echo "Look for crashes."
if "$adb" logcat -d | grep -E "FATAL EXCEPTION|ClassNotFoundException|NoSuchMethodError|NoSuchFieldError|UnsatisfiedLinkError"; then
    fail "the log has a crash"
fi
echo "PASS: the release APK signs in, plays, shows the notification, stops, restores its screen, pins an album, and downloads its files."
