// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2

/// A line with two names and a separator between them: the artist of a song, and then the album (a link with `albumId`), or a text
/// (without an id). The second name and the separator show only when `secondText` is not empty. Names without an id are plain text (see NameLink).
/// The line is as wide as its names need, but not wider than its own width. A line that is too narrow shortens the names with an ellipsis:
/// each name keeps at least half of the room, and a short name gives its unused room to the other name.
/// A click on the room next to the names goes to the row below, because only the text of a name is a link.
Item {
    id: root

    property string artistId
    property string artistName
    property string secondText
    property string albumId
    property string separator: i18nc("@item between artist and album", " — ")

    readonly property bool hasSecond: secondText.length > 0
    readonly property real separatorWidth: hasSecond ? dash.implicitWidth : 0
    /// The room for the names, without the separator.
    readonly property real room: Math.max(0, width - separatorWidth)
    readonly property real artistWidth: hasSecond ? Math.min(artist.implicitWidth, Math.max(room / 2, room - second.implicitWidth)) : Math.min(artist.implicitWidth, width)
    readonly property real secondWidth: hasSecond ? Math.min(second.implicitWidth, room - artistWidth) : 0

    implicitWidth: artist.implicitWidth + (hasSecond ? separatorWidth + second.implicitWidth : 0)
    implicitHeight: artist.implicitHeight

    NameLink {
        id: artist

        objectName: "nameLineFirst"
        width: root.artistWidth
        text: root.artistName
        artistId: root.artistId
    }
    QQC2.Label {
        id: dash

        x: artist.width
        visible: root.hasSecond
        text: root.separator
    }
    NameLink {
        id: second

        objectName: "nameLineSecond"
        x: artist.width + root.separatorWidth
        width: root.secondWidth
        visible: root.hasSecond
        text: root.secondText
        albumId: root.albumId
    }
}
