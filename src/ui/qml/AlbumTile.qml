// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The tile of an album: the cover, the name, and the artist. A click opens the album. The name of the artist is a link.
/// The grid of the albums and the rows of the Home page use the tile.
QQC2.ItemDelegate {
    id: root

    property string albumId
    property string albumName
    property string albumArtistId
    property string albumArtistName
    property string albumCoverArtId
    property int albumYear
    /// The artist that the page is about. The name of that artist is plain text, because its link would open the page that is already there.
    property string pageArtistId

    /// The user asked for the menu: a right click or the menu key.
    signal menuRequested

    Keys.onMenuPressed: root.menuRequested()

    TapHandler {
        acceptedButtons: Qt.RightButton
        onTapped: root.menuRequested()
    }

    contentItem: ColumnLayout {
        spacing: Kirigami.Units.smallSpacing

        CoverArt {
            Layout.fillWidth: true
            Layout.preferredHeight: width
            coverArtId: root.albumCoverArtId
            albumId: root.albumId

            OfflineBadge {
                iconObjectName: "albumOfflineIcon"
                itemState: Offline.revision >= 0 ? Offline.albumState(root.albumId) : Offline.NotPinned
            }
        }
        QQC2.Label {
            Layout.fillWidth: true
            text: root.albumName
            elide: Text.ElideRight
            font.weight: Font.DemiBold
        }
        // The tile opens the page of the album. The artist is a link, except on the page of that artist.
        NameLink {
            objectName: "albumArtistLink"
            Layout.fillWidth: true
            text: root.albumArtistName
            artistId: root.albumArtistId !== root.pageArtistId ? root.albumArtistId : ""
            opacity: 0.7
        }
    }

    QQC2.ToolTip.text: root.albumYear > 0 ? i18nc("@info:tooltip album name, artist, year", "%1 — %2 (%3)", root.albumName, root.albumArtistName, root.albumYear) : i18nc("@info:tooltip album name, artist", "%1 — %2", root.albumName, root.albumArtistName)
    QQC2.ToolTip.visible: hovered
    QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
}
