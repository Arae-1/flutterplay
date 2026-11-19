// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import org.kde.kirigami as Kirigami

/// The handle on the right edge of a page in the page row. The page is the parent. The handle sets the width of the page
/// when the row shows its pages side by side. The last page has no handle: it fills the rest of the row.
ResizeHandle {
    id: root

    /// The page row that holds the page.
    required property Kirigami.PageRow pageRow

    readonly property Item page: parent
    /// The row shows the page next to another page, and the page does not fill the rest of the row.
    readonly property bool sideBySide: pageRow.columnView.columnResizeMode === Kirigami.ColumnView.DynamicColumns && !page.Kirigami.ColumnView.fillWidth

    // The area of the handle reaches a little over its edges, so the handle keeps a distance from the edge of the page.
    // The next page lies over the area outside the edge, and it would catch the mouse.
    anchors.top: parent.top
    anchors.bottom: parent.bottom
    anchors.right: parent.right
    anchors.rightMargin: Kirigami.Units.smallSpacing
    z: 999
    visible: sideBySide
    edge: Qt.RightEdge
    paneWidth: page.width
    minimumWidth: Kirigami.Units.gridUnit * 10
    // The last page needs the width of one default column.
    maximumWidth: pageRow.width - pageRow.defaultColumnWidth
    defaultWidth: pageRow.defaultColumnWidth

    // The row sets the width of a page that does not fill the row from these three values. The row ignores the preferred
    // width while the maximum width is not set.
    Binding {
        target: root.page.Kirigami.ColumnView
        property: "minimumWidth"
        value: root.minimumWidth
    }
    Binding {
        target: root.page.Kirigami.ColumnView
        property: "maximumWidth"
        value: root.maximumWidth
    }
    Binding {
        target: root.page.Kirigami.ColumnView
        property: "preferredWidth"
        value: root.effectiveWidth
    }
}
