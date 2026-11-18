// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami

/// A name of an artist, an album, or a song. With an id it is a link to the page of the item. Without an id it is plain text.
/// - `artistId` only: the link opens the page of the artist.
/// - `albumId`: the link opens the page of the album. With `songId` the page marks the song.
/// A click on the text or the key Enter or Return on the focused name opens the page (`Navigation.open()`). A click on the space
/// next to the text goes to the item below, so a row keeps its own click.
/// The text has the normal colour. While the pointer is over a link or the link has the focus, the text is underlined and has the link colour.
Item {
    id: root

    property alias text: label.text
    property alias font: label.font
    property alias elide: label.elide
    property alias wrapMode: label.wrapMode
    property string artistId
    property string albumId
    property string songId
    /// The name that the opened page shows. By default this is the text. For a song it must be the name of the album.
    property string pageTitle: text

    readonly property bool linked: artistId.length > 0 || albumId.length > 0
    /// The pointer is over the text of a link.
    readonly property bool hovered: area.containsMouse

    /// Open the page of the item.
    function open(): void {
        Navigation.open(artistId, albumId, songId, pageTitle);
    }

    activeFocusOnTab: linked
    implicitWidth: label.implicitWidth
    implicitHeight: label.implicitHeight

    Accessible.role: linked ? Accessible.Link : Accessible.StaticText
    Accessible.name: text
    Accessible.onPressAction: root.open()

    Keys.onReturnPressed: event => {
        event.accepted = root.linked;
        if (root.linked) {
            root.open();
        }
    }
    Keys.onEnterPressed: event => {
        event.accepted = root.linked;
        if (root.linked) {
            root.open();
        }
    }

    QQC2.Label {
        id: label

        // The label is as wide as its text, but not wider than the item. The mouse area belongs to the label, so only the text is a link.
        width: Math.min(implicitWidth, root.width)
        elide: Text.ElideRight
        color: root.linked && (root.hovered || root.activeFocus) ? Kirigami.Theme.linkColor : Kirigami.Theme.textColor
        font.underline: root.linked && (root.hovered || root.activeFocus)

        // A MouseArea takes the click, so the row below does not get it. A TapHandler with a passive grab does not stop the row.
        // A TapHandler with an exclusive grab had a wrong position at the release inside a ListView (test with Qt 6.11), and the tap was cancelled.
        MouseArea {
            id: area

            anchors.fill: parent
            enabled: root.linked
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onClicked: root.open()
        }
    }
}
