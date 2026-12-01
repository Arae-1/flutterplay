// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The head of the page of an artist: the image and the name.
RowLayout {
    id: root

    property string artistId
    property string artistName
    property string fallbackCoverArtId

    spacing: Kirigami.Units.largeSpacing

    ArtistImage {
        id: image

        Layout.preferredWidth: Kirigami.Units.gridUnit * 8
        Layout.preferredHeight: Layout.preferredWidth
        artistName: root.artistName
        artistFallbackCoverArtId: root.fallbackCoverArtId
    }

    // The model has one row for the artist, when the library has it. The row gives the cover art id of the image.
    Repeater {
        model: LibraryModel {
            library: Backend.library
            entity: "artist"
            artistId: root.artistId
        }

        Item {
            required property string coverArtId

            Binding {
                target: image
                property: "artistCoverArtId"
                value: coverArtId
            }
        }
    }

    Kirigami.Heading {
        Layout.fillWidth: true
        text: root.artistName
        elide: Text.ElideRight
    }
}
