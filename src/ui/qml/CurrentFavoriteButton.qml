// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import local.arae.araeplay.app

/// The heart of the song that plays. It is not there when the queue has no current song.
FavoriteButton {
    readonly property var controller: Player.controller

    visible: controller.hasSong
    item: controller.currentSong
    starred: controller.hasSong && controller.currentSong.starred
}
