// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import local.arae.flutterplay.app

/// The square image of an artist. The initials of the name show in its place when the setting is off,
/// when the artist has no image, and while the image loads.
CoverArt {
    objectName: "artistImage"

    property string artistName
    /// The cover art id of the artist. The image is not requested when the setting "artist images" is off.
    property string artistCoverArtId

    coverArtId: AppSettings.artistImages ? artistCoverArtId : ""
    fallbackIcon: "view-media-artist"
    fallbackText: Backend.artistInitials(artistName)
}
