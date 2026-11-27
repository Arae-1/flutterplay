// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// An action of a page that plays a list of songs, plays it in a random order, plays it after the current song,
/// or adds it to the end of the queue.
/// The property "list" selects the songs. The keys are the ones of Player.play().
Kirigami.Action {
    id: root

    enum Mode {
        Play,
        ShufflePlay,
        PlayNext,
        AddToQueue
    }

    property int mode: PlayAction.Mode.Play
    property var list: ({})

    icon.name: mode === PlayAction.Mode.Play ? "media-playback-start" : mode === PlayAction.Mode.ShufflePlay ? "media-playlist-shuffle" : mode === PlayAction.Mode.PlayNext ? "go-next" : "media-playlist-append"
    text: mode === PlayAction.Mode.Play ? i18nc("@action:button", "Play") : mode === PlayAction.Mode.ShufflePlay ? i18nc("@action:button", "Shuffle play") : mode === PlayAction.Mode.PlayNext ? i18nc("@action:button", "Play next") : i18nc("@action:button", "Add to queue")
    onTriggered: {
        if (mode === PlayAction.Mode.Play) {
            Player.play(list);
        } else if (mode === PlayAction.Mode.ShufflePlay) {
            Player.shufflePlay(list);
        } else if (mode === PlayAction.Mode.PlayNext) {
            Player.playNext(list);
        } else {
            Player.addToQueue(list);
        }
    }
}
