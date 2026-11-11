// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.araeplay.app

Kirigami.ApplicationWindow {
    id: root

    readonly property bool ready: Backend.state === Backend.Ready
    /// The section of the sidebar that the user is in: the name of the page that the last openPage() call opened.
    /// It is the first page of the stack. The pages that pushPage() adds stay in the section, and the stack never
    /// removes the first page. So the section is right after a way back, and for a page that opens from a link or
    /// from the result of a search. The result page of a search is a section that the sidebar does not list.
    property string currentSection
    property bool sharedPlaylistsSection: false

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
        currentSection = page;
        sharedPlaylistsSection = false;
        pageStack.clear();
        pushPage(page, {});
    }

    function openPlaylistsPage(sharedOnly: bool): void {
        currentSection = "PlaylistsPage";
        sharedPlaylistsSection = sharedOnly;
        pageStack.clear();
        pushPage("PlaylistsPage", {sharedOnly: sharedOnly});
    }

    function showStartPage(): void {
        openPage(ready ? "AlbumsPage" : "SetupPage");
    }

    /// Search the server for the text of the search field. The result page shows the answer.
    /// Kirigami gives the keyboard focus to each page that it opens. A search must not take the focus from the
    /// search field, because the user goes on to type. So the field gets the focus back when it had it.
    function search(text: string): void {
        Search.search(text);
        if (Search.query.length > 0 && !(currentSection === "SearchPage" && pageStack.depth === 1)) {
            const fieldHadFocus = searchField.activeFocus;
            openPage("SearchPage");
            if (fieldHadFocus) {
                searchField.forceActiveFocus();
            }
        }
    }

    Component.onCompleted: {
        showStartPage();
        if (AppSettings.miniPlayerOpen) {
            miniPlayer.open();
        }
    }

    Connections {
        target: Backend
        function onStateChanged(): void {
            // Connecting keeps the form on screen.
            if (Backend.state !== Backend.Connecting) {
                root.showStartPage();
            }
        }
    }

    /// Show the settings window. It is one window that the application shows again. "category" selects a category: general,
    /// playback, audio, library, offline, or server. Without a category the window keeps the category that it shows.
    function openSettings(category: string): void {
        if (category) {
            settingsWindow.openCategory(category);
        }
        // A Wayland compositor does not allow raise(). requestActivate() asks for the focus.
        settingsWindow.show();
        settingsWindow.requestActivate();
    }

    SettingsWindow {
        id: settingsWindow

        objectName: "settingsWindow"
    }

    /// Show the main window, also when it is minimized or behind other windows. A Wayland compositor does not allow raise().
    /// requestActivate() asks for the focus.
    function showMainWindow(): void {
        if (visibility === Window.Minimized) {
            showNormal();
        } else {
            show();
        }
        raise();
        requestActivate();
    }

    /// Show the mini player, or hide it when it is on the screen. It is one window that the application shows again.
    function toggleMiniPlayer(): void {
        miniPlayer.toggle();
    }

    // The tray menu and the global shortcut show or hide the mini player.
    Connections {
        target: Tray
        function onMiniPlayerRequested(): void {
            root.toggleMiniPlayer();
        }
    }
    Connections {
        target: Shortcuts
        function onMiniPlayerRequested(): void {
            root.toggleMiniPlayer();
        }
    }

    MiniPlayerWindow {
        id: miniPlayer

        objectName: "miniPlayerWindow"
        onMainWindowRequested: root.showMainWindow()
    }

    Kirigami.Action {
        id: miniPlayerAction

        icon.name: "view-restore"
        text: i18nc("@action:button", "Mini player")
        onTriggered: root.toggleMiniPlayer()
    }

    Kirigami.Action {
        id: settingsAction

        icon.name: "configure"
        text: i18nc("@action:button", "Settings")
        shortcut: "Ctrl+,"
        onTriggered: root.openSettings("")
    }

    Kirigami.Action {
        id: sidePanelAction

        icon.name: checked ? "sidebar-collapse-right" : "sidebar-expand-right"
        text: i18nc("@action:button", "Side panel")
        shortcut: "F9"
        checkable: true
        enabled: root.ready
        onToggled: AppSettings.sidePanelVisible = checked
    }
    // A click toggles "checked" and ends a binding. This keeps the action in step with the settings.
    Binding {
        target: sidePanelAction
        property: "checked"
        value: AppSettings.sidePanelVisible
    }

    // The messages about the group: events, refusals of commands, and the answer to a suggestion. The passive notifications queue.
    Connections {
        target: GroupNotifier

        function onMessage(text: string): void {
            root.showPassiveNotification(text);
        }
    }

    Connections {
        target: Playlists

        function onMessage(text: string): void {
            root.showPassiveNotification(text);
        }

        function onErrorOccurred(text: string): void {
            root.showPassiveNotification(text);
        }
    }

    // Quit while the device hosts a group: the quit ends the group for everyone.
    Connections {
        target: Player

        function onQuitConfirmationRequested(): void {
            root.showMainWindow();
            quitDialog.open();
        }

        function onOfflineNotice(message: string): void {
            root.showPassiveNotification(message);
        }
    }

    // A check of the server from "Go online" did not find the server.
    Connections {
        target: Backend.offlineMode

        function onGoOnlineFailed(): void {
            root.showPassiveNotification(i18nc("@info:status", "The server cannot be reached."));
        }
    }

    // The first pin asks for the folder of the offline files. The messages are the results of pins and of the new download of all files.
    OfflineFolderDialog {
        id: offlineFolderDialog

        objectName: "offlineFolderDialog"
    }
    Connections {
        target: Offline

        function onFolderChoiceNeeded(): void {
            root.showMainWindow();
            offlineFolderDialog.open();
        }

        function onMessage(text: string): void {
            root.showPassiveNotification(text);
        }
    }

    Kirigami.PromptDialog {
        id: quitDialog

        objectName: "quitDialog"
        title: i18nc("@title:dialog", "Quit")
        subtitle: i18nc("@info", "This device hosts a group. The group ends for everyone when you quit.")
        standardButtons: Kirigami.Dialog.Cancel
        customFooterActions: [
            Kirigami.Action {
                objectName: "quitConfirmAction"
                text: i18nc("@action:button", "Quit")
                icon.name: "application-exit"
                onTriggered: {
                    quitDialog.close();
                    Player.group.leave();
                    Qt.quit();
                }
            }
        ]
    }

    contextDrawer: SidePanel {
        available: root.ready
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

        // A narrow window shows only the icons of the sidebar. The page keeps the width that it needs.
        // The button of the sidebar still works. The sidebar goes back to its state when the window is wide again.
        Binding {
            target: mainDrawer
            property: "collapsed"
            value: true
            when: root.width < Kirigami.Units.gridUnit * 40
        }

        header: RowLayout {
            // The collapsed sidebar has only the icons of the actions.
            visible: !mainDrawer.collapsed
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
                source: "security-low-symbolic"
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
                icon.name: "view-media-album-cover"
                checked: root.currentSection === "AlbumsPage"
                onTriggered: root.openPage("AlbumsPage")
            },
            Kirigami.Action {
                text: i18nc("@action:button navigation", "Artists")
                icon.name: "view-media-artist"
                checked: root.currentSection === "ArtistsPage"
                onTriggered: root.openPage("ArtistsPage")
            },
            Kirigami.Action {
                text: i18nc("@action:button navigation", "Songs")
                icon.name: "view-media-track"
                checked: root.currentSection === "SongsPage"
                onTriggered: root.openPage("SongsPage")
            },
            Kirigami.Action {
                text: i18nc("@action:button navigation", "Genres")
                icon.name: "tag-symbolic"
                checked: root.currentSection === "GenresPage"
                onTriggered: root.openPage("GenresPage")
            },
            Kirigami.Action {
                objectName: "playlistsAction"
                text: i18nc("@action:button navigation", "Playlists")
                icon.name: "view-media-playlist"
                expandible: true
                checked: root.currentSection === "PlaylistsPage"
                onTriggered: root.openPlaylistsPage(false)

                Kirigami.Action {
                    objectName: "myPlaylistsAction"
                    text: i18nc("@action:button navigation", "My playlists")
                    checked: root.currentSection === "PlaylistsPage" && !root.sharedPlaylistsSection
                    onTriggered: root.openPlaylistsPage(false)
                }
                Kirigami.Action {
                    objectName: "sharedPlaylistsAction"
                    text: i18nc("@action:button navigation", "Shared playlists")
                    checked: root.currentSection === "PlaylistsPage" && root.sharedPlaylistsSection
                    onTriggered: root.openPlaylistsPage(true)
                }
            },
            Kirigami.Action {
                text: i18nc("@action:button navigation", "Favorites")
                icon.name: "emblem-favorite-symbolic"
                checked: root.currentSection === "FavoritesPage"
                onTriggered: root.openPage("FavoritesPage")
            },
            Kirigami.Action {
                objectName: "groupAction"
                text: i18nc("@action:button navigation", "Listen together")
                icon.name: "system-users"
                // A group is never offline. A device that is in a group keeps the page.
                enabled: Backend.offlineMode.groupAvailable || Player.group.inGroup
                tooltip: enabled ? "" : i18nc("@info:tooltip", "Not available in offline mode")
                checked: root.currentSection === "GroupPage"
                onTriggered: root.openPage("GroupPage")
            }
        ]
    }

    header: Item {
        id: headerItem

        visible: root.ready
        implicitHeight: headerColumn.implicitHeight

        ColumnLayout {
            id: headerColumn
            // Like the footer, the header is shifted by Kirigami when the sidebar is open.
            x: -headerItem.x
            width: root.width
            spacing: 0

            QQC2.ToolBar {
                id: headerBar
                Layout.fillWidth: true

                contentItem: RowLayout {
                    Item {
                        Layout.fillWidth: true
                    }
                    SearchBox {
                        id: searchField
                        objectName: "searchField"
                        // The field gets narrower when the window is narrow. The buttons keep their size.
                        Layout.fillWidth: true
                        Layout.maximumWidth: Kirigami.Units.gridUnit * 18
                        Layout.minimumWidth: Kirigami.Units.gridUnit * 6
                        onSearchRequested: text => root.search(text)
                        onCleared: Search.clear()
                    }
                    OfflineButton {
                    }
                    QQC2.ToolButton {
                        objectName: "miniPlayerButton"
                        action: miniPlayerAction
                        display: QQC2.AbstractButton.IconOnly
                        QQC2.ToolTip.text: i18nc("@info:tooltip", "Show or hide the mini player")
                        QQC2.ToolTip.visible: hovered
                        QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                    }
                    QQC2.ToolButton {
                        objectName: "settingsButton"
                        action: settingsAction
                        display: QQC2.AbstractButton.IconOnly
                        QQC2.ToolTip.text: i18nc("@info:tooltip", "Open the settings (%1)", settingsAction.shortcut)
                        QQC2.ToolTip.visible: hovered
                        QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                    }
                    QQC2.ToolButton {
                        action: sidePanelAction
                        display: QQC2.AbstractButton.IconOnly
                        QQC2.ToolTip.text: i18nc("@info:tooltip", "Show or hide the side panel (%1)", sidePanelAction.shortcut)
                        QQC2.ToolTip.visible: hovered
                        QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                    }
                }
            }
            OfflineBar {
                Layout.fillWidth: true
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
                onArtistRequested: (artistId, artistName) => root.pushPage("AlbumsPage", {
                    artistId: artistId,
                    title: artistName
                })
                onAlbumRequested: (albumId, albumName) => root.pushPage("SongsPage", {
                    albumId: albumId,
                    title: albumName
                })
                onGroupRequested: root.openPage("GroupPage")
            }
        }
    }
}
