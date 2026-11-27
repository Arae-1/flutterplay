// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The submenu of the sleep timer: the lengths, a custom length, and the ends of a song, an album, and the queue.
QQC2.Menu {
    id: root

    /// The user picked "Custom…". The owner opens the dialog.
    signal customRequested

    objectName: "sleepTimerMenu"
    title: i18nc("@title:menu", "Sleep timer")

    QQC2.MenuItem {
        objectName: "sleepTimerCancelItem"
        icon.name: "dialog-cancel"
        text: i18nc("@action:inmenu", "Cancel timer")
        enabled: SleepTimer.active
        onTriggered: SleepTimer.cancel()
    }
    QQC2.MenuSeparator {}
    Repeater {
        model: [5, 10, 15, 30, 45, 60]

        QQC2.MenuItem {
            required property int modelData

            objectName: "sleepTimerMinutes" + modelData
            text: i18ncp("@action:inmenu", "%1 minute", "%1 minutes", modelData)
            enabled: SleepTimer.timeAvailable
            onTriggered: SleepTimer.startMinutes(modelData)
        }
    }
    QQC2.MenuItem {
        objectName: "sleepTimerCustomItem"
        text: i18nc("@action:inmenu", "Custom…")
        enabled: SleepTimer.timeAvailable
        onTriggered: root.customRequested()
    }
    QQC2.MenuSeparator {}
    ModeMenuItem {
        objectName: "sleepTimerSongItem"
        active: SleepTimer.mode === SleepTimer.EndOfSong
        enabled: SleepTimer.endAvailable
        text: i18nc("@action:inmenu", "End of song")
        onActivated: active ? SleepTimer.cancel() : SleepTimer.startAtEnd(SleepTimer.EndOfSong)
    }
    ModeMenuItem {
        objectName: "sleepTimerAlbumItem"
        active: SleepTimer.mode === SleepTimer.EndOfAlbum
        enabled: SleepTimer.endAvailable
        text: i18nc("@action:inmenu", "End of album")
        onActivated: active ? SleepTimer.cancel() : SleepTimer.startAtEnd(SleepTimer.EndOfAlbum)
    }
    ModeMenuItem {
        objectName: "sleepTimerQueueItem"
        active: SleepTimer.mode === SleepTimer.EndOfQueue
        enabled: SleepTimer.endAvailable
        text: i18nc("@action:inmenu", "End of queue")
        onActivated: active ? SleepTimer.cancel() : SleepTimer.startAtEnd(SleepTimer.EndOfQueue)
    }
}
