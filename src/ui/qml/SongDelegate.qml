// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2

/// The row of a song in every list of songs. It defines how the user acts on a song, so that all lists work the same way:
/// a double click or Enter activates the row (the song plays), a right click or the menu key asks for the menu.
/// A single click only selects the row. The list gives the content and reacts to the signals.
QQC2.ItemDelegate {
    id: root

    /// The user wants to play the song of the row.
    signal activated
    /// The user wants the menu of the song of the row.
    signal menuRequested

    onDoubleClicked: activated()
    Keys.onReturnPressed: activated()
    Keys.onEnterPressed: activated()
    Keys.onMenuPressed: menuRequested()

    TapHandler {
        acceptedButtons: Qt.RightButton
        onTapped: root.menuRequested()
    }
}
