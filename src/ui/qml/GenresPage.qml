// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import org.kde.kirigami as Kirigami
import local.arae.araeplay.app

Kirigami.Page {
    title: i18nc("@title", "Genres")
    padding: 0
    actions: RefreshAction {}

    GenreList {
        anchors.fill: parent
        onGenreActivated: genreName => applicationWindow().pageStack.push(Qt.resolvedUrl("AlbumsPage.qml"), {
            genre: genreName,
            title: genreName
        })
    }
}
