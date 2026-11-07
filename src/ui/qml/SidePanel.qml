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
    // The panel takes at most half of the window, so the page keeps the other half.
    width: Math.min(Kirigami.Units.gridUnit * 20, (applicationWindow()?.width ?? 0) / 2)
    padding: 0

    // The drawer sets "drawerOpen" itself when its animation ends. That would end a plain binding.
    Binding {
        target: root
        property: "drawerOpen"
        value: root.available && AppSettings.sidePanelVisible
    }

    contentItem: ColumnLayout {
        spacing: 0

        QQC2.ToolBar {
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

                        objectName: "panelTab_" + modelData.moduleId
                        icon.name: modelData.iconName
                        // The modules do not fit in the panel with their titles. The title is the tooltip and the name for screen readers.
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
}
