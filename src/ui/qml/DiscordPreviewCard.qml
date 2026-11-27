// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// A small card that shows how the activity looks for the song of the user.
Rectangle {
    id: root

    /// The templates of the lines and of the image tool tips.
    property string detailsLine
    property string stateLine
    property string largeText
    property string smallText

    readonly property string detailsText: (Discord.previewRevision, Discord.preview(detailsLine))
    readonly property string stateText: (Discord.previewRevision, Discord.preview(stateLine))
    readonly property string largeImageText: (Discord.previewRevision, Discord.preview(largeText))
    readonly property string smallImageText: (Discord.previewRevision, Discord.preview(smallText))

    implicitWidth: Kirigami.Units.gridUnit * 18
    implicitHeight: row.implicitHeight + Kirigami.Units.largeSpacing * 2
    radius: Kirigami.Units.smallSpacing
    color: Kirigami.Theme.alternateBackgroundColor
    border.width: 1
    border.color: Qt.alpha(Kirigami.Theme.textColor, 0.2)

    RowLayout {
        id: row

        anchors.fill: parent
        anchors.margins: Kirigami.Units.largeSpacing
        spacing: Kirigami.Units.largeSpacing

        Kirigami.Icon {
            Layout.preferredWidth: Kirigami.Units.iconSizes.large
            Layout.preferredHeight: Kirigami.Units.iconSizes.large
            Layout.alignment: Qt.AlignTop
            source: "folder-music-symbolic"
        }

        ColumnLayout {
            Layout.fillWidth: true
            spacing: 0

            QQC2.Label {
                objectName: root.objectName + "Details"
                Layout.fillWidth: true
                visible: text.length > 0
                elide: Text.ElideRight
                font.bold: true
                text: root.detailsText
            }
            QQC2.Label {
                objectName: root.objectName + "State"
                Layout.fillWidth: true
                visible: text.length > 0
                elide: Text.ElideRight
                text: root.stateText
            }
            QQC2.Label {
                objectName: root.objectName + "ImageText"
                Layout.fillWidth: true
                visible: text.length > 0
                elide: Text.ElideRight
                opacity: 0.7
                font: Kirigami.Theme.smallFont
                text: [root.largeImageText, root.smallImageText].filter(t => t.length > 0).join(" · ")
            }
        }
    }
}
