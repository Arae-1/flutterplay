// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.araeplay.app

ListView {
    id: root

    /// The width without the scroll bar. The scroll bar covers the right edge of the view.
    readonly property real contentAreaWidth: width - (QQC2.ScrollBar.vertical.visible ? QQC2.ScrollBar.vertical.width : 0)

    property string albumId
    property string playlistId
    property string genre
    property bool starredOnly: false
    /// Show the album name next to the artist. Off in the list of one album.
    property bool showAlbum: true
    property string sort

    clip: true
    keyNavigationEnabled: true
    activeFocusOnTab: true
    reuseItems: true

    model: LibraryModel {
        id: songs
        library: Backend.library
        entity: "song"
        sort: root.sort
        albumId: root.albumId
        playlistId: root.playlistId
        genre: root.genre
        starredOnly: root.starredOnly
    }

    delegate: QQC2.ItemDelegate {
        id: delegate

        required property int index
        required property string title
        required property string artistName
        required property string albumName
        required property int trackNumber
        required property real durationMs

        width: root.contentAreaWidth
        highlighted: ListView.isCurrentItem && root.activeFocus
        onClicked: root.currentIndex = index

        contentItem: RowLayout {
            spacing: Kirigami.Units.largeSpacing

            QQC2.Label {
                Layout.preferredWidth: Kirigami.Units.gridUnit * 2
                horizontalAlignment: Text.AlignRight
                text: delegate.trackNumber > 0 ? delegate.trackNumber : ""
                opacity: 0.7
                visible: !root.playlistId
            }
            QQC2.Label {
                Layout.fillWidth: true
                Layout.preferredWidth: 3
                text: delegate.title
                elide: Text.ElideRight
            }
            QQC2.Label {
                Layout.fillWidth: true
                Layout.preferredWidth: 2
                text: root.showAlbum ? i18nc("@item artist and album", "%1 — %2", delegate.artistName, delegate.albumName) : delegate.artistName
                elide: Text.ElideRight
                opacity: 0.7
            }
            QQC2.Label {
                text: Backend.formatDuration(delegate.durationMs)
                opacity: 0.7
            }
        }
    }

    Kirigami.PlaceholderMessage {
        anchors.centerIn: parent
        width: parent.width - Kirigami.Units.gridUnit * 4
        visible: songs.totalCount === 0
        text: i18nc("@info:placeholder", "No songs")
    }

    QQC2.ScrollBar.vertical: QQC2.ScrollBar {}
}
