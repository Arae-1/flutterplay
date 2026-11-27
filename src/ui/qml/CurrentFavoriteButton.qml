// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import local.arae.flutterplay.app

/// The heart of the song that plays. It is not there when the queue has no current song.
/// A song of a group has its data (the artist id, the star) from the library of the device after a short time.
/// Until then, and when the library has no such song, the heart is not there.
FavoriteButton {
    readonly property var controller: Player.controller
    readonly property bool songKnown: controller.hasSong && (controller.currentSong.artistId.length > 0 || controller.currentSong.albumId.length > 0)
    readonly property bool isRadio: controller.hasSong && controller.currentSong.radio === true

    visible: controller.hasSong && !isRadio && (!Player.group.inGroup || songKnown)
    enabled: controller.hasSong && !isRadio
    item: controller.currentSong
    starred: controller.hasSong && controller.currentSong.starred
}
