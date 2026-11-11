// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import org.kde.kirigami as Kirigami
import local.arae.araeplay.app

/// The window with the settings of the application. It is not modal. The main window makes one instance and shows it again when
/// the user asks for the settings. The window closes into hiding, so the pages keep their state.
Kirigami.ApplicationWindow {
    id: root

    /// The id of the category that the window shows: general, playback, audio, library, or server.
    property string currentCategory

    readonly property bool hasServer: Backend.state === Backend.Ready

    /// The page of each category.
    readonly property var pages: ({
            general: "GeneralSettingsPage",
            playback: "PlaybackSettingsPage",
            audio: "AudioSettingsPage",
            library: "LibrarySettingsPage",
            server: "ServerSettingsPage"
        })

    /// Show a category. The categories that need a server are not available without one: the window then shows the first category.
    /// A category that has no page shows the first category too.
    function openCategory(category: string): void {
        const needsServer = category === "library" || category === "server";
        const id = (needsServer && !hasServer) || !(category in pages) ? "general" : category;
        if (id === currentCategory) {
            return;
        }
        currentCategory = id;
        const component = Qt.createComponent("local.arae.araeplay.app", pages[id]);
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

    Component.onCompleted: openCategory("general")

    onHasServerChanged: {
        if (!hasServer && (currentCategory === "library" || currentCategory === "server")) {
            openCategory("general");
        }
    }

    Shortcut {
        sequences: [StandardKey.Cancel]
        onActivated: root.close()
    }

    globalDrawer: Kirigami.GlobalDrawer {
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
