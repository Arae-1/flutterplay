// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The panel on the right of the window for miscellaneous things. It has one module at a time. The user switches
/// the module with the buttons at the top. The window sets it as its context drawer, so Kirigami makes the page
/// area narrower while the panel is open. A module is a file with the type PanelModule.
/// To add a module, write its file, add it to the CMake list of QML files, and add one line to "modules".
Kirigami.OverlayDrawer {
    id: root

    /// The panel can open. It cannot open without a server, because all modules need the library.
    property bool available: true

    readonly property list<PanelModule> modules: [
        QueueModule {},
        NowPlayingModule {},
        EqualizerModule {},
        VisualiserModule {},
        LyricsModule {},
        GroupModule {}
    ]

    readonly property int visibleModuleCount: modules.length - (Visualiser.showInSidePanel ? 0 : 1)

    /// The position of the module that the settings name. 0 when the settings have no name or an unknown name.
    readonly property int activeIndex: {
        for (let i = 0; i < modules.length; ++i) {
            if (modules[i].moduleId === AppSettings.sidePanelModule) {
                if (modules[i].moduleId === "visualiser" && !Visualiser.showInSidePanel) {
                    return 0;
                }
                return i;
            }
        }
        return 0;
    }
    readonly property PanelModule activeModule: modules[activeIndex]

    edge: Qt.RightEdge
    // A panel next to the page, not over it. The user opens and closes it with the toggle of the window.
    modal: false
    handleVisible: false

    // The width of the panel. Only the choice of the user (or the default width), the width of the window, and the
    // limits set it. None of them depends on the width of the panel or of its content, so the width cannot make a layout
    // loop. The handle applies the limits.
    readonly property int minimumWidth: Math.round(Kirigami.Units.gridUnit * 13.5)
    readonly property int defaultWidth: Kirigami.Units.gridUnit * 20
    readonly property real windowWidth: applicationWindow()?.width ?? 0

    width: handle.effectiveWidth
    padding: 0

    // The drawer sets "drawerOpen" itself when its animation ends. That would end a plain binding.
    Binding {
        target: root
        property: "drawerOpen"
        value: root.available && AppSettings.sidePanelVisible
    }

    contentItem: Item {
        ColumnLayout {
            anchors.fill: parent
            spacing: 0

            QQC2.ToolBar {
                id: tabToolBar

                Layout.fillWidth: true

                contentItem: QQC2.TabBar {
                    id: tabs

                    // The bar has the colours of the window and not of a view.
                    background: null
                    currentIndex: root.activeIndex

                    Repeater {
                        model: root.modules

                        delegate: QQC2.TabButton {
                            required property PanelModule modelData

                            // The tabs get narrower when the panel is too narrow for all of them side by side.
                            // The limit comes from the width of the panel. The "availableWidth" of the tool bar would
                            // depend on the widths of the tabs and make a binding loop.
                            visible: modelData.moduleId !== "visualiser" || Visualiser.showInSidePanel
                            width: visible ? Math.min(implicitWidth, (root.width - tabToolBar.leftPadding - tabToolBar.rightPadding) / root.visibleModuleCount) : 0
                            objectName: "panelTab_" + modelData.moduleId
                            // The tab shows only the icon.
                            display: QQC2.AbstractButton.IconOnly
                            icon.name: modelData.iconName
                            // The title is the tooltip and the name for screen readers.
                            Accessible.name: modelData.title
                            QQC2.ToolTip.text: modelData.title
                            QQC2.ToolTip.visible: hovered
                            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                            onClicked: AppSettings.sidePanelModule = modelData.moduleId
                        }
                    }
                }
            }

            Loader {
                Layout.fillWidth: true
                Layout.fillHeight: true
                active: root.drawerOpen || root.position > 0
                sourceComponent: root.activeModule.component
            }
        }

        // The handle on the left edge. It lies over the edge of the panel.
        ResizeHandle {
            id: handle

            objectName: "panelResizeHandle"
            anchors.left: parent.left
            anchors.top: parent.top
            anchors.bottom: parent.bottom
            z: 1
            settingName: "SidePanel"
            label: i18nc("@info:whatsthis accessible name", "Resize the side panel")
            edge: Qt.LeftEdge
            paneWidth: root.width
            minimumWidth: root.minimumWidth
            // The page keeps the other half of the window. The half of the window wins when the window is too narrow for the minimum.
            maximumWidth: root.windowWidth / 2
            defaultWidth: root.defaultWidth
        }
    }
}
