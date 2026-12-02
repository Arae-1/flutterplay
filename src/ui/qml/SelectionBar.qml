// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

/// Contextual selection bar shown at the bottom of a list or grid when one or more items are selected.
QQC2.ToolBar {
    id: root

    required property var selection
    default property alias actions: actionsFlow.data

    objectName: "selectionBar"
    position: QQC2.ToolBar.Footer
    visible: selection.hasSelection
    z: 10

    contentItem: RowLayout {
        spacing: Kirigami.Units.smallSpacing

        QQC2.Label {
            objectName: "selectionCountLabel"
            text: i18ncp("@info number of selected items", "%1 selected", "%1 selected", root.selection.count)
            font.bold: true
            elide: Text.ElideRight
        }
        QQC2.ToolButton {
            objectName: "selectionSelectAllButton"
            icon.name: "edit-select-all"
            display: root.width > Kirigami.Units.gridUnit * 28 ? QQC2.AbstractButton.TextBesideIcon : QQC2.AbstractButton.IconOnly
            text: i18nc("@action:button", "Select all")
            enabled: root.selection.count < root.selection.totalItemCount
            QQC2.ToolTip.text: text
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            onClicked: root.selection.selectAll()
        }
        QQC2.ToolButton {
            objectName: "selectionClearButton"
            icon.name: "edit-clear"
            display: root.width > Kirigami.Units.gridUnit * 28 ? QQC2.AbstractButton.TextBesideIcon : QQC2.AbstractButton.IconOnly
            text: i18nc("@action:button", "Clear")
            QQC2.ToolTip.text: text
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            onClicked: root.selection.clear()
        }

        Item {
            Layout.fillWidth: true
        }

        Flow {
            id: actionsFlow

            Layout.maximumWidth: root.width * 0.65
            spacing: Kirigami.Units.smallSpacing
            layoutDirection: Qt.RightToLeft
        }
    }
}
