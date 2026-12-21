// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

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
            objectName: "newSmartPlaylistAction"
            icon.name: "view-filter"
            text: i18nc("@action:button", "New smart playlist…")
            enabled: !Backend.offlineMode.offline
            tooltip: Backend.offlineMode.offline ? i18nc("@info:tooltip", "Not available in offline mode") : ""
            onTriggered: smartPlaylistDialog.openCreate()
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

    SmartPlaylistDialog {
        id: smartPlaylistDialog
    }

    QueueImportDialog {
        id: importDialog
    }

    header: ColumnLayout {
        spacing: 0

        QQC2.TabBar {
            id: tabs

            Layout.fillWidth: true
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

        SortBar {
            Layout.fillWidth: true
            sortState: playlistSort
        }
    }

    SortState {
        id: playlistSort

        context: "playlists"
    }

    StackLayout {
        anchors.fill: parent
        currentIndex: tabs.currentIndex

        PlaylistList {
            objectName: "myPlaylistList"
            sort: playlistSort.sort
            sharedOnly: false
            onPlaylistActivated: (playlistId, playlistName) => applicationWindow().pushPage("SongsPage", {
                playlistId: playlistId,
                title: playlistName
            })
        }
        PlaylistList {
            objectName: "sharedPlaylistList"
            sort: playlistSort.sort
            sharedOnly: true
            onPlaylistActivated: (playlistId, playlistName) => applicationWindow().pushPage("SongsPage", {
                playlistId: playlistId,
                title: playlistName
            })
        }
    }
}
