// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.araeplay.app

Kirigami.ApplicationWindow {
    id: root

    readonly property bool ready: Backend.state === Backend.Ready

    title: i18nc("@title:window", "araeplay")
    minimumWidth: Kirigami.Units.gridUnit * 20
    minimumHeight: Kirigami.Units.gridUnit * 20
    width: Kirigami.Units.gridUnit * 60
    height: Kirigami.Units.gridUnit * 40

    function pageComponent(page: string): Component {
        return Qt.createComponent("local.arae.araeplay.app", page.replace(".qml", ""));
    }

    function openPage(page: string): void {
        pageStack.clear();
        pageStack.push(pageComponent(page));
    }

    function showStartPage(): void {
        if (ready) {
            openPage("AlbumsPage.qml");
        } else {
            pageStack.clear();
            pageStack.push(pageComponent("SetupPage"));
        }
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

    globalDrawer: Kirigami.GlobalDrawer {
        id: mainDrawer

        // Without a server the sidebar is closed and cannot be opened.
        modal: !root.ready
        collapsible: root.ready
        collapseButtonVisible: root.ready
        handleVisible: root.ready
        drawerOpen: root.ready
        showHeaderWhenCollapsed: false
        title: Backend.serverUrl

        topContent: [
            RowLayout {
                visible: Backend.usesPlainHttp
                Kirigami.Icon {
                    source: "dialog-warning"
                    implicitWidth: Kirigami.Units.iconSizes.smallMedium
                    implicitHeight: implicitWidth
                    QQC2.ToolTip.text: i18nc("@info:tooltip", "The connection to this server is not encrypted.")
                    QQC2.ToolTip.visible: hoverHandler.hovered
                    HoverHandler {
                        id: hoverHandler
                    }
                }
            }
        ]

        actions: [
            Kirigami.Action {
                text: i18nc("@action:button navigation", "Albums")
                icon.name: "media-optical-audio"
                onTriggered: root.openPage("AlbumsPage.qml")
            },
            Kirigami.Action {
                text: i18nc("@action:button navigation", "Artists")
                icon.name: "view-media-artist"
                onTriggered: root.openPage("ArtistsPage.qml")
            },
            Kirigami.Action {
                text: i18nc("@action:button navigation", "Songs")
                icon.name: "audio-x-generic"
                onTriggered: root.openPage("SongsPage.qml")
            },
            Kirigami.Action {
                text: i18nc("@action:button navigation", "Genres")
                icon.name: "view-media-genre"
                onTriggered: root.openPage("GenresPage.qml")
            },
            Kirigami.Action {
                text: i18nc("@action:button navigation", "Playlists")
                icon.name: "view-media-playlist"
                onTriggered: root.openPage("PlaylistsPage.qml")
            },
            Kirigami.Action {
                text: i18nc("@action:button navigation", "Favorites")
                icon.name: "starred-symbolic"
                onTriggered: root.openPage("FavoritesPage.qml")
            },
            Kirigami.Action {
                separator: true
            },
            Kirigami.Action {
                text: i18nc("@action:button navigation", "Server")
                icon.name: "network-server"
                onTriggered: root.openPage("ServerPage.qml")
            }
        ]
    }

    footer: Item {
        implicitHeight: footerColumn.implicitHeight

        ColumnLayout {
            id: footerColumn
            anchors.left: parent.left
            anchors.right: parent.right
            spacing: 0

            SyncStatusBar {
                Layout.fillWidth: true
            }
            NowPlayingBar {
                Layout.fillWidth: true
                visible: root.ready
            }
        }
    }
}
