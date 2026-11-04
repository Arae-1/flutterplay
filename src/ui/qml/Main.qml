// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami

Kirigami.ApplicationWindow {
    id: root

    title: i18nc("@title:window", "araeplay")
    minimumWidth: Kirigami.Units.gridUnit * 20
    minimumHeight: Kirigami.Units.gridUnit * 20
    width: Kirigami.Units.gridUnit * 60
    height: Kirigami.Units.gridUnit * 40

    globalDrawer: Kirigami.GlobalDrawer {
        modal: false
        collapsible: true
        collapseButtonVisible: true
        showHeaderWhenCollapsed: false

        actions: [
            Kirigami.Action {
                text: i18nc("@action:button navigation", "Albums")
                icon.name: "media-optical-audio"
                onTriggered: root.openLibraryPage(text)
            },
            Kirigami.Action {
                text: i18nc("@action:button navigation", "Artists")
                icon.name: "view-media-artist"
                onTriggered: root.openLibraryPage(text)
            },
            Kirigami.Action {
                text: i18nc("@action:button navigation", "Songs")
                icon.name: "audio-x-generic"
                onTriggered: root.openLibraryPage(text)
            },
            Kirigami.Action {
                text: i18nc("@action:button navigation", "Genres")
                icon.name: "view-media-genre"
                onTriggered: root.openLibraryPage(text)
            },
            Kirigami.Action {
                text: i18nc("@action:button navigation", "Playlists")
                icon.name: "view-media-playlist"
                onTriggered: root.openLibraryPage(text)
            },
            Kirigami.Action {
                text: i18nc("@action:button navigation", "Favorites")
                icon.name: "starred-symbolic"
                onTriggered: root.openLibraryPage(text)
            }
        ]
    }

    pageStack.initialPage: LibraryPage {
        title: i18nc("@title", "Albums")
    }

    footer: NowPlayingBar {}

    function openLibraryPage(pageTitle: string): void {
        pageStack.clear();
        pageStack.push(Qt.createComponent("local.arae.araeplay.app", "LibraryPage"), {
            title: pageTitle
        });
    }
}
