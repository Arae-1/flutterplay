// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The menu item "Play similar": replace the queue with songs that are like a song or an artist (see Playback::playSimilar()).
/// The server finds the songs, so the item is off in offline mode.
QQC2.MenuItem {
    id: root

    /// The id of the song or the artist.
    property string itemId
    /// The song as a Song value when the item is a song. The queue then starts with this song.
    property var song
    readonly property bool isRadio: root.song !== undefined && root.song !== null && root.song.radio === true

    objectName: "playSimilarItem"
    icon.name: "radio"
    text: i18nc("@action:inmenu", "Play similar")
    enabled: itemId.length > 0 && !isRadio && !Backend.offlineMode.offline
    onTriggered: Player.playSimilar(itemId, song)

    QQC2.ToolTip.text: i18nc("@info:tooltip", "Not available in offline mode")
    QQC2.ToolTip.visible: hovered && Backend.offlineMode.offline
    QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
}
