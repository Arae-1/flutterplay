// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import local.arae.araeplay.app

AppPage {
    id: root

    title: i18nc("@title", "Genres")

    GenreList {
        anchors.fill: parent
        onGenreActivated: genreName => root.shell.pushPage("AlbumsPage", {
            genre: genreName,
            title: genreName
        })
    }
}
