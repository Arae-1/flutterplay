// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.araeplay.app

Kirigami.ApplicationWindow {
    id: root

    readonly property bool ready: Backend.state === Backend.Ready
    /// The name of the page that the last openPage() call opened.
    property string currentPage

    title: i18nc("@title:window", "araeplay")
    minimumWidth: Kirigami.Units.gridUnit * 20
    minimumHeight: Kirigami.Units.gridUnit * 20
    width: Kirigami.Units.gridUnit * 60
    height: Kirigami.Units.gridUnit * 40

    /// Push a page of this module. The page item is created here without a parent. Kirigami would create it with a
    /// parent that is not an item, and then Qt logs a warning for each page.
    function pushPage(page: string, properties: var): void {
        const component = Qt.createComponent("local.arae.araeplay.app", page);
        pageStack.push(component.createObject(null, properties));
    }

    function openPage(page: string): void {
        currentPage = page;
        pageStack.clear();
        pushPage(page, {});
    }

    function showStartPage(): void {
        openPage(ready ? "AlbumsPage" : "SetupPage");
    }

    /// Search the server for the text of the search field. The result page shows the answer.
    function search(text: string): void {
        Search.search(text);
        if (Search.query.length > 0 && !(currentPage === "SearchPage" && pageStack.depth === 1)) {
            openPage("SearchPage");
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
        // With a server the sidebar stays open next to the page. The button "Close Sidebar" collapses it.
        // A handle at the top would show a second close button.
        modal: !root.ready
        collapsible: root.ready
        collapseButtonVisible: root.ready
        handleVisible: false
        drawerOpen: root.ready
        showHeaderWhenCollapsed: false

        header: RowLayout {
            spacing: Kirigami.Units.smallSpacing

            Kirigami.Heading {
                text: Backend.serverName
                elide: Text.ElideRight
                // The name takes the width that the sidebar has. A long name does not make the sidebar wider.
                Layout.fillWidth: true
                Layout.preferredWidth: 0
                Layout.leftMargin: Kirigami.Units.largeSpacing

                QQC2.ToolTip.text: Backend.serverUrl
                QQC2.ToolTip.visible: nameHover.hovered
                QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                HoverHandler {
                    id: nameHover
                }
            }

            Kirigami.Icon {
                visible: Backend.usesPlainHttp
                Layout.rightMargin: Kirigami.Units.largeSpacing
                source: "dialog-warning"
                implicitWidth: Kirigami.Units.iconSizes.smallMedium
                implicitHeight: implicitWidth

                QQC2.ToolTip.text: i18nc("@info:tooltip", "The connection to this server is not encrypted.")
                QQC2.ToolTip.visible: warningHover.hovered
                QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                HoverHandler {
                    id: warningHover
                }
            }
        }

        actions: [
            Kirigami.Action {
                text: i18nc("@action:button navigation", "Albums")
                icon.name: "media-optical-audio"
                onTriggered: root.openPage("AlbumsPage")
            },
            Kirigami.Action {
                text: i18nc("@action:button navigation", "Artists")
                icon.name: "view-media-artist"
                onTriggered: root.openPage("ArtistsPage")
            },
            Kirigami.Action {
                text: i18nc("@action:button navigation", "Songs")
                icon.name: "audio-x-generic"
                onTriggered: root.openPage("SongsPage")
            },
            Kirigami.Action {
                text: i18nc("@action:button navigation", "Genres")
                icon.name: "view-media-genre"
                onTriggered: root.openPage("GenresPage")
            },
            Kirigami.Action {
                text: i18nc("@action:button navigation", "Playlists")
                icon.name: "view-media-playlist"
                onTriggered: root.openPage("PlaylistsPage")
            },
            Kirigami.Action {
                text: i18nc("@action:button navigation", "Favorites")
                icon.name: "starred-symbolic"
                onTriggered: root.openPage("FavoritesPage")
            },
            Kirigami.Action {
                separator: true
            },
            Kirigami.Action {
                text: i18nc("@action:button navigation", "Server")
                icon.name: "network-server"
                onTriggered: root.openPage("ServerPage")
            }
        ]
    }

    header: Item {
        id: headerItem

        visible: root.ready
        implicitHeight: headerBar.implicitHeight

        QQC2.ToolBar {
            id: headerBar
            // Like the footer, the header is shifted by Kirigami when the sidebar is open.
            x: -headerItem.x
            width: root.width

            contentItem: RowLayout {
                Item {
                    Layout.fillWidth: true
                }
                Kirigami.SearchField {
                    id: searchField
                    Layout.preferredWidth: Kirigami.Units.gridUnit * 18
                    onAccepted: root.search(text)
                }
            }
        }
    }

    footer: Item {
        id: footerItem

        implicitHeight: footerColumn.implicitHeight

        ColumnLayout {
            id: footerColumn
            // Kirigami moves the footer to the left by the width of the sidebar when the sidebar is open.
            // The footer item is a child of the root item of the window, not of the content that Kirigami moves to the right.
            // The bars stay under the whole window when they take back this offset.
            x: -footerItem.x
            width: root.width
            spacing: 0

            SyncStatusBar {
                Layout.fillWidth: true
            }
            NowPlayingBar {
                Layout.fillWidth: true
                visible: root.ready
                onQueueRequested: root.openPage("QueuePage")
            }
        }
    }
}
