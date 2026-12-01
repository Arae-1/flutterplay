// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The Home page: rows of albums that the server lists. A row with no album is hidden.
Kirigami.ScrollablePage {
    id: root

    readonly property var rows: [recentRow, frequentRow, newestRow, discoverRow]
    readonly property bool loaded: rows.every(row => row.albums.loaded)
    readonly property bool loading: rows.some(row => row.albums.loading)
    readonly property bool empty: rows.every(row => row.albums.count === 0)

    title: i18nc("@title", "Home")
    actions: Kirigami.Action {
        objectName: "refreshHomeAction"
        icon.name: "view-refresh"
        text: i18nc("@action:button", "Refresh")
        tooltip: Backend.offlineMode.offline ? i18nc("@info:tooltip", "Not available in offline mode") : i18nc("@info:tooltip", "Read the library and lists from the server again")
        enabled: !Backend.offlineMode.offline && !Backend.syncing && !root.loading
        shortcut: AppShortcuts.refresh
        onTriggered: Backend.refresh(true)
    }

    /// Open the page of all albums in the order that matches a row of the page.
    function openAlbums(field: string): void {
        AppSettings.albumsSort = SortOptions.make(field, true);
        applicationWindow().openPage("AlbumsPage");
    }

    ColumnLayout {
        spacing: Kirigami.Units.largeSpacing

        AlbumRow {
            id: recentRow

            Layout.fillWidth: true
            kind: "recent"
            title: i18nc("@title:group", "Recently played")
        }
        AlbumRow {
            id: frequentRow

            Layout.fillWidth: true
            kind: "frequent"
            title: i18nc("@title:group", "Most played")
            headerOpens: true
            onHeaderClicked: root.openAlbums("plays")
        }
        AlbumRow {
            id: newestRow

            Layout.fillWidth: true
            kind: "newest"
            title: i18nc("@title:group", "Recently added")
            headerOpens: true
            onHeaderClicked: root.openAlbums("added")
        }
        AlbumRow {
            id: discoverRow

            Layout.fillWidth: true
            kind: "random"
            title: i18nc("@title:group", "Discover")
            refreshable: true
        }
    }

    Kirigami.PlaceholderMessage {
        objectName: "homePlaceholder"
        anchors.centerIn: parent
        width: parent.width - Kirigami.Units.gridUnit * 4
        visible: root.loaded && !root.loading && root.empty
        text: Backend.offlineMode.offline ? i18nc("@info:placeholder", "No albums are available offline") : i18nc("@info:placeholder", "No albums")
    }
}
