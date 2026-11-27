// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

SettingsPage {
    title: i18nc("@title", "Playback")

    onResetConfirmed: AppSettings.resetPlayback()

    Kirigami.FormLayout {
        Kirigami.Heading {
            Kirigami.FormData.isSection: true
            level: 3
            text: i18nc("@title:group", "Scrobbling")
        }

        QQC2.CheckBox {
            objectName: "scrobbleBox"
            text: i18nc("@option:check", "Scrobble plays")
            checked: Scrobbler.enabled
            onToggled: Scrobbler.enabled = checked

            QQC2.ToolTip.text: i18nc("@info:tooltip", "Tells the server which songs you play. The server counts a play when you have heard half of a song or 4 minutes of it.")
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
        }

        QQC2.CheckBox {
            objectName: "privateModeBox"
            text: i18nc("@option:check", "Private mode")
            checked: Scrobbler.privateMode
            onToggled: Scrobbler.privateMode = checked

            QQC2.ToolTip.text: i18nc("@info:tooltip", "No plays are sent to the server while this is on.")
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
        }

        QQC2.Label {
            objectName: "pendingPlaysLabel"
            visible: Scrobbler.pendingCount > 0
            text: i18ncp("@info", "%1 play waits for the server.", "%1 plays wait for the server.", Scrobbler.pendingCount)
            opacity: 0.7
        }

        Kirigami.InlineMessage {
            Kirigami.FormData.isSection: true
            Layout.fillWidth: true
            type: Kirigami.MessageType.Error
            visible: Scrobbler.errorMessage.length > 0
            text: Scrobbler.errorMessage
        }

        Kirigami.Heading {
            Kirigami.FormData.isSection: true
            level: 3
            text: i18nc("@title:group", "Lyrics")
        }

        QQC2.CheckBox {
            objectName: "lyricsLookupBox"
            text: i18nc("@option:check", "Look up missing lyrics on lrclib.net")
            checked: Lyrics.lookupOnLrclib
            onToggled: Lyrics.lookupOnLrclib = checked

            QQC2.ToolTip.text: i18nc("@info:tooltip", "Sends the artist, title, album, and length of the song to lrclib.net.")
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
        }

        Kirigami.Heading {
            Kirigami.FormData.isSection: true
            level: 3
            text: i18nc("@title:group", "Notifications")
        }

        QQC2.CheckBox {
            objectName: "notifyOnSongChangeBox"
            text: i18nc("@option:check", "Notify on song change")
            checked: AppSettings.notifyOnSongChange
            onToggled: AppSettings.notifyOnSongChange = checked

            QQC2.ToolTip.text: i18nc("@info:tooltip", "Shows a notification for each new song while the window is not active.")
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
        }

        QQC2.CheckBox {
            objectName: "notifyGroupEventsBox"
            text: i18nc("@option:check", "Notify about group events")
            checked: AppSettings.notifyGroupEvents
            onToggled: AppSettings.notifyGroupEvents = checked

            QQC2.ToolTip.text: i18nc("@info:tooltip", "Shows when members join, leave, or use the group. Errors always show.")
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
        }

        Kirigami.Heading {
            Kirigami.FormData.isSection: true
            level: 3
            text: i18nc("@title:group", "Play queue")
        }

        QQC2.ComboBox {
            objectName: "queueWriteIntervalBox"
            Kirigami.FormData.label: i18nc("@label:listbox", "Save to server every:")
            model: Player.queueWriteIntervals.map(seconds => i18ncp("@item:inlistbox", "%1 second", "%1 seconds", seconds))
            currentIndex: Player.queueWriteIntervals.indexOf(Player.queueWriteInterval)
            onActivated: index => Player.queueWriteInterval = Player.queueWriteIntervals[index]

            QQC2.ToolTip.text: i18nc("@info:tooltip", "The time between two saves of the queue to the server while a song plays.")
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
        }
    }
}
