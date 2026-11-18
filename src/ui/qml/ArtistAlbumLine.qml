// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts

/// The artist of a song, and with `showAlbum` also its album, as two links with a dash between them (see NameLink).
/// A name without an id is plain text. The links only take the room of their text, so a click on the rest of the line goes to the row.
RowLayout {
    id: root

    property string artistId
    property string artistName
    property string albumId
    property string albumName
    property bool showAlbum: false
    /// The page that shows the line is the page of the artist. Then the artist is not a link.
    property bool artistLinked: true

    spacing: 0

    NameLink {
        text: root.artistName
        artistId: root.artistLinked ? root.artistId : ""
    }
    QQC2.Label {
        visible: root.showAlbum
        text: i18nc("@item between artist and album", " — ")
    }
    NameLink {
        visible: root.showAlbum
        text: root.albumName
        albumId: root.albumId
    }
    Item {
        Layout.fillWidth: true
    }
}
