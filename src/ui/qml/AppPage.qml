// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import Aero
import local.arae.araeplay.app

/// The frame of a page: a bar with the title and the actions, and a pane for the content.
/// The children of the page go into the pane.
Item {
    id: root

    property string title
    /// The bar shows the button that reads the library again.
    property bool refreshable: true
    property real padding: 0
    default property alias content: contentItem.data
    /// Items for the bar, before the button that reads the library again.
    property alias barContent: barExtras.data

    /// The window of the application. Pages use it to open other pages.
    readonly property var shell: QQC2.ApplicationWindow.window
    readonly property bool canGoBack: QQC2.StackView.view ? QQC2.StackView.view.depth > 1 : false

    ColumnLayout {
        anchors.fill: parent
        spacing: Theme.margin

        GlassPanel {
            Layout.fillWidth: true
            Layout.preferredHeight: 44
            topColor: Theme.barTop
            bottomColor: Theme.barBottom

            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: Theme.spacingMedium
                anchors.rightMargin: Theme.spacingMedium
                spacing: Theme.spacingSmall

                QQC2.ToolButton {
                    visible: root.canGoBack
                    icon.name: "go-previous"
                    display: QQC2.AbstractButton.IconOnly
                    text: i18nc("@action:button", "Back")
                    QQC2.ToolTip.text: text
                    QQC2.ToolTip.visible: hovered
                    QQC2.ToolTip.delay: 500
                    onClicked: root.QQC2.StackView.view.pop()
                }

                QQC2.ToolButton {
                    visible: root.shell?.ready ?? false
                    icon.name: root.shell?.sidebarOpen ? "sidebar-collapse-left" : "sidebar-expand-left"
                    display: QQC2.AbstractButton.IconOnly
                    text: root.shell?.sidebarOpen ? i18nc("@action:button", "Close sidebar") : i18nc("@action:button", "Open sidebar")
                    QQC2.ToolTip.text: text
                    QQC2.ToolTip.visible: hovered
                    QQC2.ToolTip.delay: 500
                    onClicked: root.shell.sidebarOpen = !root.shell.sidebarOpen
                }

                QQC2.Label {
                    Layout.fillWidth: true
                    Layout.leftMargin: Theme.spacingSmall
                    text: root.title
                    font.bold: true
                    font.pointSize: Theme.fontSizeTitle
                    elide: Text.ElideRight
                }

                RowLayout {
                    id: barExtras
                    spacing: Theme.spacingSmall
                }

                QQC2.ToolButton {
                    visible: root.refreshable
                    action: root.shell?.refreshAction ?? null
                    display: QQC2.AbstractButton.IconOnly
                    QQC2.ToolTip.text: action?.tooltip ?? ""
                    QQC2.ToolTip.visible: hovered
                    QQC2.ToolTip.delay: 500
                }
            }
        }

        GlassPanel {
            Layout.fillWidth: true
            Layout.fillHeight: true
            topColor: Theme.paneFill
            bottomColor: Theme.paneFillBottom
            borderColor: Theme.paneBorder
            glossVisible: false

            Item {
                id: contentItem
                anchors.fill: parent
                anchors.margins: 2 + root.padding
                clip: true
            }
        }
    }
}
