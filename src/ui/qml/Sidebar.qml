// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import Aero
import local.arae.araeplay.app

/// The list of the main pages and the name of the server.
GlassPanel {
    id: root

    property string currentPage

    signal pageRequested(string page)

    readonly property var pages: [
        {page: "AlbumsPage", icon: "media-optical-audio", text: i18nc("@action:button navigation", "Albums")},
        {page: "ArtistsPage", icon: "view-media-artist", text: i18nc("@action:button navigation", "Artists")},
        {page: "SongsPage", icon: "audio-x-generic", text: i18nc("@action:button navigation", "Songs")},
        {page: "GenresPage", icon: "view-media-genre", text: i18nc("@action:button navigation", "Genres")},
        {page: "PlaylistsPage", icon: "view-media-playlist", text: i18nc("@action:button navigation", "Playlists")},
        {page: "FavoritesPage", icon: "starred-symbolic", text: i18nc("@action:button navigation", "Favorites")}
    ]

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: Theme.spacingMedium
        spacing: Theme.spacingSmall

        RowLayout {
            Layout.fillWidth: true
            Layout.margins: Theme.spacingSmall
            spacing: Theme.spacingSmall

            QQC2.Label {
                text: Backend.serverName
                font.bold: true
                font.pointSize: Theme.fontSizeTitle
                elide: Text.ElideRight
                // The name takes the width that the sidebar has. A long name does not make the sidebar wider.
                Layout.fillWidth: true
                Layout.preferredWidth: 0

                QQC2.ToolTip.text: Backend.serverUrl
                QQC2.ToolTip.visible: nameHover.hovered
                QQC2.ToolTip.delay: 500
                HoverHandler {
                    id: nameHover
                }
            }

            Glyph {
                visible: Backend.usesPlainHttp
                name: "dialog-warning"
                color: "transparent"

                QQC2.ToolTip.text: i18nc("@info:tooltip", "The connection to this server is not encrypted.")
                QQC2.ToolTip.visible: warningHover.hovered
                QQC2.ToolTip.delay: 500
                HoverHandler {
                    id: warningHover
                }
            }
        }

        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: 1
            color: Theme.divider
        }

        Repeater {
            model: root.pages

            delegate: QQC2.ItemDelegate {
                required property var modelData

                Layout.fillWidth: true
                text: modelData.text
                icon.name: modelData.icon
                highlighted: root.currentPage === modelData.page
                onClicked: root.pageRequested(modelData.page)
            }
        }

        Item {
            Layout.fillHeight: true
        }

        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: 1
            color: Theme.divider
        }

        QQC2.ItemDelegate {
            Layout.fillWidth: true
            text: i18nc("@action:button navigation", "Server")
            icon.name: "network-server"
            highlighted: root.currentPage === "ServerPage"
            onClicked: root.pageRequested("ServerPage")
        }
    }
}
