// SPDX-License-Identifier: GPL-3.0-or-later
pragma Singleton
import QtQuick

/// The one way to open the page of a library item from a name. The main window owns the page stack and sets `window`.
/// Other windows (the mini player) use the same function, so the main window comes to the front.
QtObject {
    /// The main window. `Main.qml` sets it.
    property var window: null

    /// Open the page of an item.
    /// - `albumId` and `songId`: the page of the album, with the song marked.
    /// - `albumId` only: the page of the album.
    /// - `artistId` only: the page of the artist.
    /// `title` is the name that the page shows. For a song it is the name of the album.
    function open(artistId: string, albumId: string, songId: string, title: string): void {
        if (!window) {
            return;
        }
        if (albumId.length > 0) {
            window.openAlbum(albumId, title, songId);
        } else if (artistId.length > 0) {
            window.openArtist(artistId, title);
        } else {
            return;
        }
        if (!window.active) {
            window.showMainWindow();
        }
    }
}
