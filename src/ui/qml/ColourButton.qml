// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Dialogs
import org.kde.kirigami as Kirigami

/// A button that shows a colour. A press opens the colour dialog. The signal "picked" has the new colour.
QQC2.Button {
    id: root

    property color value: "white"
    /// The title of the dialog.
    property string dialogTitle

    signal picked(color colour)

    Accessible.name: dialogTitle
    onClicked: dialog.open()

    contentItem: Row {
        spacing: Kirigami.Units.smallSpacing

        Rectangle {
            width: Kirigami.Units.gridUnit * 2
            height: Kirigami.Units.gridUnit
            anchors.verticalCenter: parent.verticalCenter
            radius: Kirigami.Units.cornerRadius
            color: root.value
            border.width: 1
            border.color: Kirigami.Theme.textColor
        }
        QQC2.Label {
            anchors.verticalCenter: parent.verticalCenter
            text: root.value.toString().toUpperCase()
        }
    }

    ColorDialog {
        id: dialog

        title: root.dialogTitle
        selectedColor: root.value
        onAccepted: root.picked(selectedColor)
    }
}
