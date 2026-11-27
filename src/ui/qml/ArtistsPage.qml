// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

Kirigami.Page {
    title: i18nc("@title", "Artists")
    padding: 0
    actions: RefreshAction {}
    header: SortBar {
        sortState: artistSort
    }

    SortState {
        id: artistSort

        context: "artists"
    }

    ArtistList {
        anchors.fill: parent
        sort: artistSort.sort
        onArtistActivated: (artistId, artistName) => Navigation.open(artistId, "", "", artistName)
    }
}
