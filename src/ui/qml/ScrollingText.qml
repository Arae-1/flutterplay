// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami

/// A line of text in a box of fixed width. A text that is wider than the box scrolls to the end and back,
/// with a pause at each end. A text that fits stays still. With `clickable` the text is a link.
Item {
    id: root

    property alias text: label.text
    property alias font: label.font
    property bool clickable: false
    /// The time in milliseconds that the text stays at each end.
    property int pause: 2000


    /// The part of the text that is outside the box.
    readonly property real overflow: Math.max(0, label.implicitWidth - root.width)

    /// The time in milliseconds that the text needs to scroll to the end. The speed is 25 pixels per second.
    readonly property int travel: Math.max(1, overflow * 40)

    signal clicked

    clip: true
    implicitHeight: label.implicitHeight
    implicitWidth: label.implicitWidth

    HoverHandler {
        id: hover

        enabled: root.clickable
        cursorShape: Qt.PointingHandCursor
    }
    TapHandler {
        enabled: root.clickable
        onTapped: root.clicked()
    }

    QQC2.Label {
        id: label

        color: root.clickable ? Kirigami.Theme.linkColor : Kirigami.Theme.textColor
        font.underline: root.clickable && hover.hovered
        wrapMode: Text.NoWrap
        width: implicitWidth
    }

    SequentialAnimation {
        running: root.overflow > 0 && root.visible
        loops: Animation.Infinite
        onRunningChanged: {
            if (!running) {
                label.x = 0;
            }
        }

        PauseAnimation {
            duration: root.pause
        }
        NumberAnimation {
            target: label
            property: "x"
            to: -root.overflow
            duration: root.travel
        }
        PauseAnimation {
            duration: root.pause
        }
        NumberAnimation {
            target: label
            property: "x"
            to: 0
            duration: root.travel
        }
    }
}
