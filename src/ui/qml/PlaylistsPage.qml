// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.araeplay.app

Kirigami.Page {
    id: root

    property bool sharedOnly: false

    onSharedOnlyChanged: {
        const index = sharedOnly ? 1 : 0;
        if (tabs.currentIndex !== index) {
            tabs.currentIndex = index;
        }
    }

    title: i18nc("@title", "Playlists")
    padding: 0
    actions: [
        Kirigami.Action {
            objectName: "newPlaylistAction"
            icon.name: "list-add"
            text: i18nc("@action:button", "New playlist…")
            enabled: !Backend.offlineMode.offline
            tooltip: Backend.offlineMode.offline ? i18nc("@info:tooltip", "Not available in offline mode") : ""
            onTriggered: newPlaylistDialog.openEmpty()
        },
        Kirigami.Action {
            objectName: "importPlaylistAction"
            icon.name: "document-open"
            text: i18nc("@action:button", "Load code or file…")
            enabled: !Backend.offlineMode.offline
            tooltip: Backend.offlineMode.offline ? i18nc("@info:tooltip", "Not available in offline mode") : ""
            onTriggered: importDialog.open()
        },
        RefreshAction {}
    ]

    NewPlaylistDialog {
        id: newPlaylistDialog
    }

    QueueImportDialog {
        id: importDialog
    }

    header: QQC2.TabBar {
        id: tabs

        currentIndex: root.sharedOnly ? 1 : 0
        onCurrentIndexChanged: {
            const shared = currentIndex === 1;
            if (root.sharedOnly !== shared) {
                root.sharedOnly = shared;
            }
            if (applicationWindow()) {
                applicationWindow().sharedPlaylistsSection = shared;
            }
        }

        QQC2.TabButton {
            objectName: "myPlaylistsTab"
            text: i18nc("@title:tab", "My playlists")
        }
        QQC2.TabButton {
            objectName: "sharedPlaylistsTab"
            text: i18nc("@title:tab", "Shared playlists")
        }
    }

    StackLayout {
        anchors.fill: parent
        currentIndex: tabs.currentIndex

        PlaylistList {
            objectName: "myPlaylistList"
            sharedOnly: false
            onPlaylistActivated: (playlistId, playlistName) => applicationWindow().pushPage("SongsPage", {
                playlistId: playlistId,
                title: playlistName
            })
        }
        PlaylistList {
            objectName: "sharedPlaylistList"
            sharedOnly: true
            onPlaylistActivated: (playlistId, playlistName) => applicationWindow().pushPage("SongsPage", {
                playlistId: playlistId,
                title: playlistName
            })
        }
    }
}
