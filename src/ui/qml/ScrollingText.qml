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

    /// How far the text has scrolled: 0 shows the start of the text, 1 shows the end. Only the animation changes it.
    /// The position of the label comes from this value and from the width of the box. So a change of the width
    /// moves the label at once, and the label never leaves the range between the start and the end of the text.
    property real progress: 0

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

        x: -root.overflow * root.progress
        color: root.clickable ? Kirigami.Theme.linkColor : Kirigami.Theme.textColor
        font.underline: root.clickable && hover.hovered
        wrapMode: Text.NoWrap
        width: implicitWidth
    }

    // A new text starts at its start.
    onTextChanged: progress = 0

    SequentialAnimation {
        running: root.overflow > 0 && root.visible
        loops: Animation.Infinite
        onRunningChanged: {
            if (!running) {
                root.progress = 0;
            }
        }

        PauseAnimation {
            duration: root.pause
        }
        NumberAnimation {
            target: root
            property: "progress"
            to: 1
            duration: root.travel
        }
        PauseAnimation {
            duration: root.pause
        }
        NumberAnimation {
            target: root
            property: "progress"
            to: 0
            duration: root.travel
        }
    }
}
