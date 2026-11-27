// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The position in the song: the elapsed time at the left end, the slider, and the total time at the right end.
RowLayout {
    id: root

    readonly property var controller: Player.controller

    /// The time labels have the width of the widest time of the song: "00:00" or, for a song of one hour or more, "0:00:00".
    /// So the labels have no empty space, and the slider does not move while the song plays.
    readonly property real timeWidth: (root.controller.durationMs >= 3600000 ? longTimeMetrics : timeMetrics).advanceWidth

    spacing: Kirigami.Units.smallSpacing

    QQC2.Label {
        Layout.preferredWidth: root.timeWidth
        horizontalAlignment: Text.AlignRight
        text: Backend.formatDuration(root.controller.positionMs)
        opacity: 0.7
    }
    QQC2.Slider {
        id: slider

        Layout.fillWidth: true
        enabled: root.controller.hasSong && !root.controller.currentSong.radio && Player.group.canControl
        from: 0
        to: Math.max(1, root.controller.durationMs)
        // The slider follows the player, except while the user drags it. The seek happens when the user lets go.
        onPressedChanged: {
            if (!pressed) {
                root.controller.seek(value);
            }
        }
    }
    Binding {
        target: slider
        property: "value"
        value: root.controller.positionMs
        when: !slider.pressed
    }
    QQC2.Label {
        Layout.preferredWidth: root.timeWidth
        text: Backend.formatDuration(root.controller.durationMs)
        opacity: 0.7
    }
    TextMetrics {
        id: timeMetrics
        text: "00:00"
    }
    TextMetrics {
        id: longTimeMetrics
        text: "0:00:00"
    }
}
