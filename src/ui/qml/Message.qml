// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import Aero

/// A strip with a text for a warning or an error. The children (buttons) go to the right of the text.
Item {
    id: root

    enum Kind {
        Warning,
        Error
    }

    property int kind: Message.Warning
    property string text
    default property alias content: row.data

    implicitHeight: row.implicitHeight + Theme.spacingMedium * 2

    GlossRect {
        anchors.fill: parent
        radius: Theme.radiusMedium
        skin: root.kind === Message.Error ? Theme.skinMessageError : Theme.skinMessageWarning
    }

    RowLayout {
        id: row
        anchors.fill: parent
        anchors.margins: Theme.spacingMedium
        spacing: Theme.spacingMedium

        Glyph {
            name: root.kind === Message.Error ? "dialog-error" : "dialog-warning"
            color: "transparent"
            size: Theme.iconMedium
        }
        QQC2.Label {
            Layout.fillWidth: true
            text: root.text
            wrapMode: Text.Wrap
            color: root.kind === Message.Error ? Theme.error : Theme.warning
        }
    }
}
