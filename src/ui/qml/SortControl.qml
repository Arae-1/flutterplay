// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// A box for the field of the sort order and a button for the direction.
RowLayout {
    id: root

    /// The SortState of the list.
    required property var sortState

    spacing: Kirigami.Units.smallSpacing

    QQC2.ComboBox {
        id: fieldBox

        objectName: "sortFieldBox"
        Layout.minimumWidth: Kirigami.Units.gridUnit * 5
        Layout.preferredWidth: Kirigami.Units.gridUnit * 9
        textRole: "text"
        valueRole: "value"
        model: root.sortState.fields.map(field => ({
                    value: field,
                    text: SortOptions.label(root.sortState.context, field)
                }))
        currentIndex: Math.max(0, root.sortState.fields.indexOf(root.sortState.sort.field))
        onActivated: root.sortState.choose(currentValue, root.sortState.sort.descending)
        Accessible.name: i18nc("@info:tooltip", "Sort by")
    }

    QQC2.ToolButton {
        objectName: "sortDirectionButton"
        icon.name: root.sortState.sort.descending ? "view-sort-descending" : "view-sort-ascending"
        display: QQC2.AbstractButton.IconOnly
        text: root.sortState.sort.descending ? i18nc("@action:button", "Descending") : i18nc("@action:button", "Ascending")
        onClicked: root.sortState.choose(root.sortState.sort.field, !root.sortState.sort.descending)

        QQC2.ToolTip.text: text
        QQC2.ToolTip.visible: hovered
        QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
    }
}
