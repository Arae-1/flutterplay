// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// Button that displays a shortcut sequence and captures a new key combination on click.
QQC2.Button {
    id: root

    property string sequence: ""
    property bool capturing: false

    signal captured(string sequence)

    implicitWidth: Math.max(implicitBackgroundWidth + leftInset + rightInset, Kirigami.Units.gridUnit * 8)
    highlighted: capturing
    text: capturing
        ? i18nc("@action:button", "Press keys…")
        : (sequence.length > 0 ? sequence : i18nc("@action:button no shortcut assigned", "None"))

    onClicked: {
        capturing = true;
        forceActiveFocus();
    }

    onActiveFocusChanged: {
        if (!activeFocus && capturing) {
            capturing = false;
        }
    }

    Keys.onPressed: event => {
        if (!capturing) {
            return;
        }
        event.accepted = true;
        if (event.key === Qt.Key_Escape && event.modifiers === Qt.NoModifier) {
            capturing = false;
            return;
        }
        const seq = AppShortcuts.keySequenceFromEvent(event.key, event.modifiers);
        if (seq.length > 0) {
            capturing = false;
            captured(seq);
        }
    }

    Keys.onReleased: event => {
        if (capturing) {
            event.accepted = true;
        }
    }
}
