// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The window with the settings of the application. It is not modal. The main window makes one instance and shows it again when
/// the user asks for the settings. The window closes into hiding, so the pages keep their state.
Kirigami.ApplicationWindow {
    id: root

    /// The id of the category that the window shows: general, playback, audio, library, offline, visualiser, discord, shortcuts, or server.
    property string currentCategory

    readonly property bool hasServer: Backend.state === Backend.Ready

    /// The page of each category.
    readonly property var pages: ({
            general: "GeneralSettingsPage",
            playback: "PlaybackSettingsPage",
            audio: "AudioSettingsPage",
            library: "LibrarySettingsPage",
            metadata: "MetadataSettingsPage",
            offline: "OfflineSettingsPage",
            visualiser: "VisualiserSettingsPage",
            discord: "DiscordSettingsPage",
            httpApi: "HttpApiSettingsPage",
            shortcuts: "ShortcutsSettingsPage",
            server: "ServerSettingsPage"
        })

    /// The categories that need a server.
    readonly property var serverCategories: ["library", "offline", "server"]

    /// Show a category. The categories that need a server are not available without one: the window then shows the first category.
    /// A category that has no page shows the first category too.
    function openCategory(category: string): void {
        const needsServer = serverCategories.includes(category);
        const id = (needsServer && !hasServer) || !(category in pages) ? "general" : category;
        if (id === currentCategory) {
            return;
        }
        currentCategory = id;
        const component = Qt.createComponent("local.arae.flutterplay.app", pages[id]);
        pageStack.clear();
        pageStack.push(component.createObject(null));
    }

    title: i18nc("@title:window", "Settings")
    visible: false
    minimumWidth: Kirigami.Units.gridUnit * 36
    minimumHeight: Kirigami.Units.gridUnit * 22
    width: Kirigami.Units.gridUnit * 46
    height: Kirigami.Units.gridUnit * 30

    pageStack.globalToolBar.style: Kirigami.ApplicationHeaderStyle.ToolBar

    onVisibleChanged: {
        if (visible && currentCategory.length === 0) {
            openCategory("general");
        }
    }

    onHasServerChanged: {
        if (!hasServer && serverCategories.includes(currentCategory)) {
            openCategory("general");
        }
    }

    // The settings window is a second window. It shows the result of "Download all again" itself.
    Connections {
        target: Offline

        function onMessage(text: string): void {
            root.showPassiveNotification(text);
        }
    }

    Shortcut {
        sequences: [StandardKey.Cancel]
        enabled: !(root.activeFocusItem && root.activeFocusItem.capturing === true)
        onActivated: root.close()
    }

    globalDrawer: ResizableSidebar {
        settingName: "SettingsSidebar"
        label: i18nc("@info:whatsthis accessible name", "Resize the sidebar")
        // The widest field of a page (the Discord page) and the margins of the page need this width.
        minimumPageWidth: Kirigami.Units.gridUnit * 22
        modal: false
        collapsible: false
        handleVisible: false
        drawerOpen: true
        showHeaderWhenCollapsed: false

        actions: [
            Kirigami.Action {
                objectName: "generalCategory"
                text: i18nc("@action:button settings category", "General")
                icon.name: "configure"
                checked: root.currentCategory === "general"
                onTriggered: root.openCategory("general")
            },
            Kirigami.Action {
                objectName: "playbackCategory"
                text: i18nc("@action:button settings category", "Playback")
                icon.name: "media-playback-start"
                checked: root.currentCategory === "playback"
                onTriggered: root.openCategory("playback")
            },
            Kirigami.Action {
                objectName: "audioCategory"
                text: i18nc("@action:button settings category", "Audio")
                icon.name: "audio-volume-high"
                checked: root.currentCategory === "audio"
                onTriggered: root.openCategory("audio")
            },
            Kirigami.Action {
                objectName: "libraryCategory"
                text: i18nc("@action:button settings category", "Library")
                icon.name: "folder-music"
                visible: root.hasServer
                checked: root.currentCategory === "library"
                onTriggered: root.openCategory("library")
            },
            Kirigami.Action {
                objectName: "metadataCategory"
                text: i18nc("@action:button settings category", "Metadata")
                icon.name: "documentinfo"
                checked: root.currentCategory === "metadata"
                onTriggered: root.openCategory("metadata")
            },
            Kirigami.Action {
                objectName: "offlineCategory"
                text: i18nc("@action:button settings category", "Offline")
                icon.name: "folder-download"
                visible: root.hasServer
                checked: root.currentCategory === "offline"
                onTriggered: root.openCategory("offline")
            },
            Kirigami.Action {
                objectName: "visualiserCategory"
                text: i18nc("@action:button settings category", "Visualiser")
                icon.name: "view-media-visualization"
                checked: root.currentCategory === "visualiser"
                onTriggered: root.openCategory("visualiser")
            },
            Kirigami.Action {
                objectName: "discordCategory"
                text: i18nc("@action:button settings category", "Discord")
                icon.name: "network-connect"
                checked: root.currentCategory === "discord"
                onTriggered: root.openCategory("discord")
            },
            Kirigami.Action {
                objectName: "httpApiCategory"
                text: i18nc("@action:button settings category", "HTTP API")
                icon.name: "network-wired"
                checked: root.currentCategory === "httpApi"
                onTriggered: root.openCategory("httpApi")
            },
            Kirigami.Action {
                objectName: "shortcutsCategory"
                text: i18nc("@action:button settings category", "Shortcuts")
                icon.name: "configure-shortcuts"
                checked: root.currentCategory === "shortcuts"
                onTriggered: root.openCategory("shortcuts")
            },
            Kirigami.Action {
                objectName: "serverCategory"
                text: i18nc("@action:button settings category", "Server")
                icon.name: "network-server-symbolic"
                visible: root.hasServer
                checked: root.currentCategory === "server"
                onTriggered: root.openCategory("server")
            }
        ]
    }
}
