// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import Aero
import local.arae.araeplay.app

QQC2.ApplicationWindow {
    id: root

    readonly property bool ready: Backend.state === Backend.Ready
    /// The name of the page that the sidebar shows as current.
    property string currentPage: "AlbumsPage"
    /// The action that reads the library again. All pages use it, so that its shortcut exists once.
    readonly property QQC2.Action refreshAction: RefreshAction {}
    property bool sidebarOpen: true

    visible: true
    title: i18nc("@title:window", "araeplay")
    minimumWidth: 640
    minimumHeight: 480
    width: 1100
    height: 720

    /// Push a page of this module on the stack.
    function pushPage(page: string, properties: var): void {
        const component = Qt.createComponent("local.arae.araeplay.app", page);
        stack.push(component, properties);
    }

    function openPage(page: string): void {
        currentPage = page;
        stack.clear();
        pushPage(page, {});
    }

    function showStartPage(): void {
        openPage(ready ? "AlbumsPage" : "SetupPage");
    }

    Component.onCompleted: showStartPage()

    Connections {
        target: Backend
        function onStateChanged(): void {
            // Connecting keeps the form on screen.
            if (Backend.state !== Backend.Connecting) {
                root.showStartPage();
            }
        }
    }

    Shortcut {
        sequences: [StandardKey.Back]
        enabled: stack.depth > 1
        onActivated: stack.pop()
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: Theme.margin
        spacing: Theme.margin

        RowLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: Theme.margin

            Sidebar {
                visible: root.ready && root.sidebarOpen
                Layout.preferredWidth: Theme.sidebarWidth
                Layout.fillHeight: true
                currentPage: root.currentPage
                onPageRequested: page => root.openPage(page)
            }

            QQC2.StackView {
                id: stack
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: false

                pushEnter: Transition {
                    NumberAnimation {
                        property: "opacity"
                        from: 0
                        to: 1
                        duration: Theme.durationNormal
                    }
                }
                pushExit: Transition {
                    NumberAnimation {
                        property: "opacity"
                        from: 1
                        to: 0
                        duration: Theme.durationNormal
                    }
                }
                popEnter: Transition {
                    NumberAnimation {
                        property: "opacity"
                        from: 0
                        to: 1
                        duration: Theme.durationNormal
                    }
                }
                popExit: Transition {
                    NumberAnimation {
                        property: "opacity"
                        from: 1
                        to: 0
                        duration: Theme.durationNormal
                    }
                }
                replaceEnter: pushEnter
                replaceExit: pushExit
            }
        }

        SyncStatusBar {
            Layout.fillWidth: true
            Layout.fillHeight: false
        }

        NowPlayingBar {
            Layout.fillWidth: true
            visible: root.ready
            onQueueRequested: root.openPage("QueuePage")
        }
    }
}
