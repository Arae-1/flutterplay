// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

/// The bar above a list with the sort control at its right end. Use it as the header of a page.
QQC2.ToolBar {
    id: root

    /// The SortState of the list.
    required property var sortState

    objectName: "sortBar"

    contentItem: RowLayout {
        Item {
            Layout.fillWidth: true
        }
        SortControl {
            sortState: root.sortState
        }
    }
}
