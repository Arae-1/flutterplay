// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.araeplay.app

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
        LyricsModule {},
        GroupModule {}
    ]

    /// The position of the module that the settings name. 0 when the settings have no name or an unknown name.
    readonly property int activeIndex: {
        for (let i = 0; i < modules.length; ++i) {
            if (modules[i].moduleId === AppSettings.sidePanelModule) {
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

    // The width of the panel. Only three values set it: the width that the user chose (or the default width), the
    // width of the window, and the limits. None of them depends on the width of the panel or of its content,
    // so the width cannot make a layout loop. The function "clampWidth" is the only place that applies the limits.
    readonly property int minimumWidth: Math.round(Kirigami.Units.gridUnit * 13.5)
    readonly property int defaultWidth: Kirigami.Units.gridUnit * 20
    /// The width that the user chose. It is not clamped, so the panel returns to it when the window grows again.
    /// It starts with the saved width. The setting changes when the user ends a change, not at each step of a drag.
    property int preferredWidth: defaultWidth
    readonly property real windowWidth: applicationWindow()?.width ?? 0

    /// The width inside the limits: at least the minimum, and at most half of the window so the page keeps the other half.
    /// The half of the window wins when the window is too narrow for the minimum.
    function clampWidth(wanted: real, window: real): int {
        return Math.round(Math.min(Math.max(wanted, minimumWidth), window / 2));
    }

    /// The user sets a width with the handle or the keys.
    function chooseWidth(wanted: real): void {
        preferredWidth = clampWidth(wanted, windowWidth);
    }

    function saveWidth(): void {
        AppSettings.sidePanelWidth = preferredWidth;
    }

    /// The default width is not saved as a number, so a later change of the font size changes the default width too.
    function resetWidth(): void {
        preferredWidth = defaultWidth;
        AppSettings.sidePanelWidth = 0;
    }

    Component.onCompleted: {
        if (AppSettings.sidePanelWidth > 0) {
            preferredWidth = AppSettings.sidePanelWidth;
        }
    }

    width: clampWidth(preferredWidth, windowWidth)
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
                            width: Math.min(implicitWidth, (root.width - tabToolBar.leftPadding - tabToolBar.rightPadding) / root.modules.length)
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
        Item {
            id: handle

            objectName: "panelResizeHandle"
            anchors.left: parent.left
            anchors.top: parent.top
            anchors.bottom: parent.bottom
            width: Kirigami.Units.smallSpacing * 2
            z: 1
            activeFocusOnTab: true
            Accessible.role: Accessible.Splitter
            Accessible.name: i18nc("@info:whatsthis accessible name", "Resize the side panel")

            readonly property int keyStep: Kirigami.Units.gridUnit

            // The line shows the handle when the pointer is over it, when the user drags it, and when it has the focus.
            Rectangle {
                anchors.left: parent.left
                anchors.top: parent.top
                anchors.bottom: parent.bottom
                width: Math.max(1, Kirigami.Units.devicePixelRatio)
                color: Kirigami.Theme.highlightColor
                visible: area.containsMouse || area.pressed || handle.activeFocus
            }

            Keys.onLeftPressed: {
                root.chooseWidth(root.width + keyStep);
                root.saveWidth();
            }
            Keys.onRightPressed: {
                root.chooseWidth(root.width - keyStep);
                root.saveWidth();
            }

            MouseArea {
                id: area

                // The area is wider than the line, so the pointer hits it easily. It reaches a little over the edge.
                anchors.fill: parent
                anchors.leftMargin: -Kirigami.Units.smallSpacing
                anchors.rightMargin: -Kirigami.Units.smallSpacing
                hoverEnabled: true
                cursorShape: Qt.SizeHorCursor
                preventStealing: true

                // The handle moves with the panel, so the position is in the scene, and the start values stay fixed.
                property real startX: 0
                property real startWidth: 0
                property bool moved: false

                onPressed: mouse => {
                    handle.forceActiveFocus();
                    startX = mapToItem(null, mouse.x, 0).x;
                    startWidth = root.width;
                    moved = false;
                }
                onPositionChanged: mouse => {
                    if (pressed) {
                        moved = true;
                        root.chooseWidth(startWidth + startX - mapToItem(null, mouse.x, 0).x);
                    }
                }
                onReleased: {
                    if (moved) {
                        root.saveWidth();
                    }
                }
                onDoubleClicked: root.resetWidth()
            }
        }
    }
}
