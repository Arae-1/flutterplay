// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

Kirigami.ApplicationWindow {
    id: root

    readonly property bool ready: Backend.state === Backend.Ready
    /// The section of the sidebar that the user is in: the name of the page that the last openPage() call opened.
    /// It is the first page of the stack. The pages that pushPage() adds stay in the section, and the stack never
    /// removes the first page. So the section is right after a way back, and for a page that opens from a link or
    /// from the result of a search. The result page of a search is a section that the sidebar does not list.
    property string currentSection
    property bool sharedPlaylistsSection: false
    /// The states of the page stack that the user left, the oldest first. A state is {section, shared, pages}, and "pages" is
    /// a list of {page, properties}, one for each page of the stack. "Back" shows the last state again.
    property var history: []
    /// The most states that the history keeps.
    readonly property int historyLimit: 50
    /// The description of each page of the stack, from the first page to the last. The list follows the stack: pushPage() adds
    /// an entry, and a pop shortens the list to the depth of the stack.
    property var stackEntries: []
    /// The page that the application shows at start, and that "Home" shows.
    readonly property string homePage: "HomePage"
    /// "Back" has a page to show: a page above the first page of the stack, or a state in the history.
    readonly property bool canGoBack: history.length > 0 || pageStack.depth > 1

    title: i18nc("@title:window", "Flutterplay")
    minimumWidth: Kirigami.Units.gridUnit * 20
    minimumHeight: Kirigami.Units.gridUnit * 20
    width: Kirigami.Units.gridUnit * 60
    height: Kirigami.Units.gridUnit * 40

    /// Push a page of this module. The page item is created here without a parent. Kirigami would create it with a
    /// parent that is not an item, and then Qt logs a warning for each page.
    /// The page that is already the last page of the stack is not pushed again.
    function pushPage(page: string, properties: var): void {
        pushPageWith(page, properties, {});
    }

    /// Push a page with extra properties for the new item only. The history does not keep them, so a way back does not repeat them.
    function pushPageWith(page: string, properties: var, creation: var): void {
        const entry = {
            page: page,
            properties: properties ?? {}
        };
        if (stackEntries.length > 0 && sameEntry(stackEntries[stackEntries.length - 1], entry)) {
            return;
        }
        const component = Qt.createComponent("local.arae.flutterplay.app", page);
        const item = component.createObject(null, Object.assign({}, entry.properties, creation));
        pageHandle.createObject(item, {
            pageRow: pageStack,
            settingName: "Page" + page
        });
        pageStack.push(item);
        stackEntries = stackEntries.concat([entry]);
    }

    /// The handle on the right edge of a page. The handle changes the width of the page when the stack shows pages side by side.
    Component {
        id: pageHandle

        PageColumnHandle {
            label: i18nc("@info:whatsthis accessible name", "Resize the page")
        }
    }

    // The page row of Kirigami gives each page the same width when it shows pages side by side. Pages that the user can resize need
    // widths of their own. The row goes back to its own mode when the window is narrow and shows one page.
    Binding {
        target: pageStack.columnView
        property: "columnResizeMode"
        value: Kirigami.ColumnView.DynamicColumns
        when: pageStack.wideMode
    }

    /// Open the page of an artist on the page stack.
    function openArtist(artistId: string, title: string): void {
        pushPage("AlbumsPage", {
            artistId: artistId,
            title: title
        });
    }

    /// Open the page of an album on the page stack. With a song id the page scrolls to the song and marks it for a short time.
    /// When the page of the album is already the last page, it only marks the song.
    function openAlbum(albumId: string, title: string, songId: string): void {
        const properties = {
            albumId: albumId,
            title: title
        };
        const last = stackEntries.length > 0 ? stackEntries[stackEntries.length - 1] : null;
        if (last && songId && sameEntry(last, {page: "SongsPage", properties: properties})) {
            pageStack.currentItem.revealSong(songId);
            return;
        }
        pushPageWith("SongsPage", properties, songId ? {revealSongId: songId} : {});
    }

    function sameEntry(a: var, b: var): bool {
        return a.page === b.page && JSON.stringify(a.properties) === JSON.stringify(b.properties);
    }

    function sameState(a: var, b: var): bool {
        return a.section === b.section && a.shared === b.shared && a.pages.length === b.pages.length && a.pages.every((entry, index) => sameEntry(entry, b.pages[index]));
    }

    /// The state of the page stack now.
    function currentState(): var {
        return {
            section: currentSection,
            shared: sharedPlaylistsSection,
            pages: stackEntries
        };
    }

    /// Show a state. The function builds the pages again and does not change the history.
    function showState(state: var): void {
        currentSection = state.section;
        sharedPlaylistsSection = state.shared;
        pageStack.clear();
        stackEntries = [];
        for (const entry of state.pages) {
            pushPage(entry.page, entry.properties);
        }
    }

    /// Show a state, and keep the state that the user leaves in the history. The same state is not kept twice.
    function navigate(state: var): void {
        const before = currentState();
        if (before.pages.length > 0 && !sameState(before, state)) {
            history = history.concat([before]).slice(-historyLimit);
        }
        showState(state);
    }

    /// The state of a stack with one page, the first page of a section.
    function sectionState(page: string, properties: var, shared: bool): var {
        return {
            section: page,
            shared: shared,
            pages: [{page: page, properties: properties}]
        };
    }

    function openPage(page: string): void {
        navigate(sectionState(page, {}, false));
    }

    function openPlaylistsPage(sharedOnly: bool): void {
        navigate(sectionState("PlaylistsPage", {sharedOnly: sharedOnly}, sharedOnly));
    }

    /// Show the page before: the page below the last page of the stack, or else the last state of the history.
    function goBack(): void {
        if (pageStack.depth > 1) {
            pageStack.pop();
        } else if (history.length > 0) {
            const state = history[history.length - 1];
            history = history.slice(0, -1);
            showState(state);
        }
    }

    /// Show the main view and clear the search.
    function goHome(): void {
        const home = sectionState(homePage, {}, false);
        if (!sameState(currentState(), home)) {
            navigate(home);
        }
        searchField.text = "";
    }

    /// The history keeps no state that shows the result page of a search that is gone. A last state that is the state now is also
    /// dropped, because "Back" would show nothing new.
    function forgetSearch(): void {
        const kept = history.filter(state => state.section !== "SearchPage");
        while (kept.length > 0 && sameState(kept[kept.length - 1], currentState())) {
            kept.pop();
        }
        history = kept;
    }

    /// The start of the application, or a new state of the connection. The history of the old state does not apply.
    function showStartPage(): void {
        history = [];
        showState(sectionState(ready ? homePage : "SetupPage", {}, false));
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
        Navigation.window = root;
        // The page row of Kirigami has its own shortcut for "Back" (Alt+Left).
        // Two shortcuts with the same key sequence are ambiguous, and then neither runs.
        // Disable the shortcut of the page row so that backShortcut handles the Back key.
        for (let index = 0; index < pageStack.data.length; ++index) {
            const child = pageStack.data[index];
            if (child.sequences !== undefined && (child.portableText === "Alt+Left" || child.sequences.indexOf(StandardKey.Back) !== -1)) {
                child.enabled = false;
            }
        }
        // The overlay of the window has no size yet. A Kirigami dialog that a page makes now has a binding loop in its
        // property "y" (Dialog.qml). So the first page waits until the window has its layout.
        Qt.callLater(showStartPage);
        if (AppSettings.miniPlayerOpen) {
            miniPlayer.open();
        }
    }

    // A page that leaves the stack by a pop also leaves the list of the entries.
    Connections {
        target: root.pageStack

        function onDepthChanged(): void {
            if (root.stackEntries.length > root.pageStack.depth) {
                root.stackEntries = root.stackEntries.slice(0, root.pageStack.depth);
            }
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
        id: backAction

        icon.name: "go-previous"
        text: i18nc("@action:button", "Back")
        enabled: root.canGoBack
        onTriggered: root.goBack()
    }

    Kirigami.Action {
        id: homeAction

        icon.name: "go-home"
        text: i18nc("@action:button", "Home")
        onTriggered: root.goHome()
    }

    // The back button of the mouse.
    TapHandler {
        acceptedButtons: Qt.BackButton
        onTapped: root.goBack()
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
        onTriggered: root.openSettings("")
    }

    Kirigami.Action {
        id: sidePanelAction

        icon.name: checked ? "sidebar-collapse-right" : "sidebar-expand-right"
        text: i18nc("@action:button", "Side panel")
        checkable: true
        enabled: root.ready
        onToggled: AppSettings.sidePanelVisible = checked
    }

    // Use Shortcut items for header actions instead of Action.shortcut.
    // QQuickAction and ToolButton both register shortcuts when Action.shortcut changes dynamically.
    Shortcut {
        sequence: AppShortcuts.back
        enabled: AppShortcuts.back.length > 0 && root.canGoBack
        onActivated: root.goBack()
    }
    Shortcut {
        sequence: AppShortcuts.home
        enabled: AppShortcuts.home.length > 0
        onActivated: root.goHome()
    }
    Shortcut {
        sequence: AppShortcuts.miniPlayer
        enabled: AppShortcuts.miniPlayer.length > 0
        onActivated: root.toggleMiniPlayer()
    }
    Shortcut {
        sequence: AppShortcuts.settings
        enabled: AppShortcuts.settings.length > 0
        onActivated: root.openSettings("")
    }
    Shortcut {
        sequence: AppShortcuts.sidePanel
        enabled: AppShortcuts.sidePanel.length > 0 && root.ready
        onActivated: AppSettings.sidePanelVisible = !AppSettings.sidePanelVisible
    }

    Shortcut {
        sequence: AppShortcuts.playPause
        enabled: AppShortcuts.playPause.length > 0
        onActivated: Player.controller.togglePlayPause()
    }
    Shortcut {
        sequence: AppShortcuts.next
        enabled: AppShortcuts.next.length > 0
        onActivated: Player.controller.next()
    }
    Shortcut {
        sequence: AppShortcuts.previous
        enabled: AppShortcuts.previous.length > 0
        onActivated: Player.controller.previous()
    }
    Shortcut {
        sequence: AppShortcuts.stop
        enabled: AppShortcuts.stop.length > 0
        onActivated: Player.controller.stop()
    }
    Shortcut {
        sequence: AppShortcuts.volumeUp
        enabled: AppShortcuts.volumeUp.length > 0
        onActivated: Player.controller.stepVolume(1)
    }
    Shortcut {
        sequence: AppShortcuts.volumeDown
        enabled: AppShortcuts.volumeDown.length > 0
        onActivated: Player.controller.stepVolume(-1)
    }
    Shortcut {
        sequence: AppShortcuts.speedUp
        enabled: AppShortcuts.speedUp.length > 0
        onActivated: Player.controller.stepSpeed(1)
    }
    Shortcut {
        sequence: AppShortcuts.speedDown
        enabled: AppShortcuts.speedDown.length > 0
        onActivated: Player.controller.stepSpeed(-1)
    }
    Shortcut {
        sequence: AppShortcuts.sleepTimer
        enabled: AppShortcuts.sleepTimer.length > 0
        onActivated: SleepTimer.toggle()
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

    Connections {
        target: Bookmarks

        function onMessage(text: string): void {
            root.showPassiveNotification(text);
        }

        function onErrorOccurred(text: string): void {
            root.showPassiveNotification(text);
        }
    }

    Connections {
        target: Radio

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

        function onMessage(text: string): void {
            root.showPassiveNotification(text);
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

    globalDrawer: ResizableSidebar {
        id: mainDrawer

        settingName: "Sidebar"
        label: i18nc("@info:whatsthis accessible name", "Resize the sidebar")

        // Without a server the sidebar is closed and cannot be opened.
        // With a server the sidebar stays open next to the page. The button "Close Sidebar" collapses it.
        // A handle at the top would show a second close button.
        modal: !root.ready
        collapsible: root.ready
        collapseButtonVisible: root.ready
        handleVisible: false
        showHeaderWhenCollapsed: false

        // The drawer sets "drawerOpen" itself, for example when it becomes modal. That would end a plain binding,
        // and the sidebar would stay closed after the next sign-in.
        Binding {
            target: mainDrawer
            property: "drawerOpen"
            value: root.ready
        }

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
                objectName: "homeSidebarAction"
                text: i18nc("@action:button navigation", "Home")
                icon.name: "go-home"
                checked: root.currentSection === "HomePage"
                onTriggered: root.openPage("HomePage")
            },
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
                checked: root.currentSection === "PlaylistsPage"
                onTriggered: root.openPlaylistsPage(false)
            },
            Kirigami.Action {
                text: i18nc("@action:button navigation", "Favorites")
                icon.name: "emblem-favorite-symbolic"
                checked: root.currentSection === "FavoritesPage"
                onTriggered: root.openPage("FavoritesPage")
            },
            Kirigami.Action {
                objectName: "historyAction"
                text: i18nc("@action:button navigation", "History")
                icon.name: "view-history"
                checked: root.currentSection === "HistoryPage"
                onTriggered: root.openPage("HistoryPage")
            },
            Kirigami.Action {
                objectName: "statsAction"
                text: i18nc("@action:button navigation", "Statistics")
                icon.name: "view-statistics"
                checked: root.currentSection === "StatsPage"
                onTriggered: root.openPage("StatsPage")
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
            },
            Kirigami.Action {
                objectName: "bookmarksAction"
                text: i18nc("@action:button navigation", "Bookmarks")
                icon.name: "bookmarks"
                checked: root.currentSection === "BookmarksPage"
                onTriggered: root.openPage("BookmarksPage")
            },
            Kirigami.Action {
                objectName: "radioAction"
                text: i18nc("@action:button navigation", "Radio")
                icon.name: "radio"
                checked: root.currentSection === "RadioPage"
                onTriggered: root.openPage("RadioPage")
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
                    QQC2.ToolButton {
                        objectName: "backButton"
                        action: backAction
                        display: QQC2.AbstractButton.IconOnly
                        QQC2.ToolTip.text: AppShortcuts.back ? i18nc("@info:tooltip", "Go back (%1)", AppShortcuts.back) : i18nc("@info:tooltip", "Go back")
                        QQC2.ToolTip.visible: hovered
                        QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                    }
                    QQC2.ToolButton {
                        objectName: "homeButton"
                        action: homeAction
                        display: QQC2.AbstractButton.IconOnly
                        QQC2.ToolTip.text: AppShortcuts.home ? i18nc("@info:tooltip", "Go to the main view (%1)", AppShortcuts.home) : i18nc("@info:tooltip", "Go to the main view")
                        QQC2.ToolTip.visible: hovered
                        QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                    }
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
                        focusSequences: AppShortcuts.focusSearch.length > 0 ? [AppShortcuts.focusSearch] : []
                        onSearchRequested: text => root.search(text)
                        onCleared: {
                            Search.clear();
                            root.forgetSearch();
                        }
                    }
                    OfflineButton {
                    }
                    QQC2.ToolButton {
                        objectName: "miniPlayerButton"
                        action: miniPlayerAction
                        display: QQC2.AbstractButton.IconOnly
                        QQC2.ToolTip.text: AppShortcuts.miniPlayer ? i18nc("@info:tooltip", "Show or hide the mini player (%1)", AppShortcuts.miniPlayer) : i18nc("@info:tooltip", "Show or hide the mini player")
                        QQC2.ToolTip.visible: hovered
                        QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                    }
                    QQC2.ToolButton {
                        objectName: "settingsButton"
                        action: settingsAction
                        display: QQC2.AbstractButton.IconOnly
                        QQC2.ToolTip.text: AppShortcuts.settings ? i18nc("@info:tooltip", "Open the settings (%1)", AppShortcuts.settings) : i18nc("@info:tooltip", "Open the settings")
                        QQC2.ToolTip.visible: hovered
                        QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                    }
                    QQC2.ToolButton {
                        action: sidePanelAction
                        display: QQC2.AbstractButton.IconOnly
                        QQC2.ToolTip.text: AppShortcuts.sidePanel ? i18nc("@info:tooltip", "Show or hide the side panel (%1)", AppShortcuts.sidePanel) : i18nc("@info:tooltip", "Show or hide the side panel")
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
                onGroupRequested: root.openPage("GroupPage")
            }
        }
    }
}
