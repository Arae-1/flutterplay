// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import local.arae.araeplay.app

/// The menu of a song row in every list of songs. "Play next" and "Add to queue" act on the song.
/// "Play" depends on the list, so the list reacts to playRequested(). A list can add more items.
PlayMenu {
    id: root

    /// The song of the row that the menu is for, as a Song value.
    property var song
    /// The row of the song in its list.
    property int row: -1

    /// Open the menu for the song in a row.
    function openFor(song: var, row: int): void {
        root.song = song;
        root.row = row;
        popup();
    }

    canShuffle: false

    onPlayNextRequested: Player.playSongNext(song)
    onAddToQueueRequested: Player.addSongToQueue(song)
}
