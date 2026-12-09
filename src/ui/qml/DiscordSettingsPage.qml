// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The settings of the Discord presence. The feature is off by default.
SettingsPage {
    id: page

    /// The text of the state of the connection (see DiscordController::connectionState).
    function connectionText(state: int): string {
        switch (state) {
        case 1:
            return i18nc("@info:status", "Discord not found");
        case 2:
            return i18nc("@info:status", "Connecting");
        case 3:
            return i18nc("@info:status", "Connected");
        case 4:
            return i18nc("@info:status", "Invalid application ID");
        default:
            return "";
        }
    }

    /// The placeholders that the templates accept.
    readonly property string placeholderList: "{title} {artist} {album} {year} {track} {duration} {genre} {speed}"

    title: i18nc("@title", "Discord")

    onResetConfirmed: Discord.resetToDefaults()

    Kirigami.FormLayout {
        // The tool tip sits on a wrapper, because a switch that is off or disabled does not get the hover.
        Item {
            objectName: "discordEnabledRow"
            readonly property string hint: Discord.canEnable ? i18nc("@info:tooltip", "Shows the title and the artist of the song on your public Discord profile.") : i18nc("@info:tooltip", "Enter an application ID first.")

            Kirigami.FormData.label: i18nc("@label:switch", "Presence:")
            implicitWidth: enabledBox.implicitWidth
            implicitHeight: enabledBox.implicitHeight

            HoverHandler {
                id: enabledHover
            }
            QQC2.Switch {
                id: enabledBox

                objectName: "discordEnabledBox"
                text: i18nc("@option:check", "Show on Discord")
                enabled: Discord.canEnable || Discord.enabled
                checked: Discord.enabled
                onToggled: Discord.enabled = checked
            }

            QQC2.ToolTip.text: hint
            QQC2.ToolTip.visible: enabledHover.hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
        }

        QQC2.Label {
            objectName: "discordStatusLabel"
            Kirigami.FormData.label: i18nc("@label", "Status:")
            visible: Discord.enabled
            text: page.connectionText(Discord.connectionState)
        }

        QQC2.TextField {
            objectName: "discordIdField"
            Kirigami.FormData.label: i18nc("@label:textbox", "Application ID:")
            Layout.minimumWidth: Kirigami.Units.gridUnit * 18
            inputMethodHints: Qt.ImhDigitsOnly | Qt.ImhNoPredictiveText
            text: Discord.applicationId
            onTextEdited: Discord.applicationId = text.trim()
            onEditingFinished: Discord.applicationId = text.trim()
        }

        QQC2.TextField {
            objectName: "discordLargeKeyField"
            Kirigami.FormData.label: i18nc("@label:textbox", "Large image key:")
            Layout.minimumWidth: Kirigami.Units.gridUnit * 18
            text: Discord.largeImageKey
            onEditingFinished: Discord.largeImageKey = text
        }

        QQC2.TextField {
            objectName: "discordSmallKeyField"
            Kirigami.FormData.label: i18nc("@label:textbox", "Small image key:")
            Layout.minimumWidth: Kirigami.Units.gridUnit * 18
            text: Discord.smallImageKey
            onEditingFinished: Discord.smallImageKey = text
        }

        QQC2.Switch {
            objectName: "discordCoverArtBox"
            Kirigami.FormData.label: i18nc("@label:switch", "Album art:")
            text: i18nc("@option:check", "Show album cover")
            checked: Discord.showCoverArt
            onToggled: Discord.showCoverArt = checked
        }

        RowLayout {
            Kirigami.FormData.isSection: true
            spacing: Kirigami.Units.smallSpacing

            Kirigami.Heading {
                level: 3
                text: i18nc("@title:group", "Playing")
            }
            QQC2.ToolButton {
                objectName: "discordPlaceholderHelp"
                icon.name: "help-contextual"
                display: QQC2.AbstractButton.IconOnly
                text: i18nc("@action:button", "Placeholders")
                focusPolicy: Qt.StrongFocus
                QQC2.ToolTip.text: page.placeholderList
                QQC2.ToolTip.visible: hovered || activeFocus
                QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            }
        }

        DiscordTemplateField {
            name: "playingDetails"
            Kirigami.FormData.label: i18nc("@label:textbox", "First line:")
            value: Discord.playingDetails
            onEdited: text => Discord.playingDetails = text
        }

        DiscordTemplateField {
            name: "playingState"
            Kirigami.FormData.label: i18nc("@label:textbox", "Second line:")
            value: Discord.playingState
            onEdited: text => Discord.playingState = text
        }

        DiscordTemplateField {
            name: "playingLarge"
            Kirigami.FormData.label: i18nc("@label:textbox", "Large image text:")
            value: Discord.playingLargeText
            onEdited: text => Discord.playingLargeText = text
        }

        DiscordPreviewCard {
            objectName: "playingPreviewCard"
            Layout.fillWidth: true
            detailsLine: Discord.playingDetails
            stateLine: Discord.playingState
            largeText: Discord.playingLargeText
        }

        RowLayout {
            Kirigami.FormData.isSection: true
            spacing: Kirigami.Units.smallSpacing

            Kirigami.Heading {
                level: 3
                text: i18nc("@title:group", "Paused")
            }
            QQC2.ToolButton {
                objectName: "discordPlaceholderHelp"
                icon.name: "help-contextual"
                display: QQC2.AbstractButton.IconOnly
                text: i18nc("@action:button", "Placeholders")
                focusPolicy: Qt.StrongFocus
                QQC2.ToolTip.text: page.placeholderList
                QQC2.ToolTip.visible: hovered || activeFocus
                QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            }
        }

        DiscordTemplateField {
            name: "pausedDetails"
            Kirigami.FormData.label: i18nc("@label:textbox", "First line:")
            value: Discord.pausedDetails
            onEdited: text => Discord.pausedDetails = text
        }

        DiscordTemplateField {
            name: "pausedState"
            Kirigami.FormData.label: i18nc("@label:textbox", "Second line:")
            value: Discord.pausedState
            onEdited: text => Discord.pausedState = text
        }

        DiscordTemplateField {
            name: "pausedLarge"
            Kirigami.FormData.label: i18nc("@label:textbox", "Large image text:")
            value: Discord.pausedLargeText
            onEdited: text => Discord.pausedLargeText = text
        }

        DiscordTemplateField {
            name: "pausedSmall"
            Kirigami.FormData.label: i18nc("@label:textbox", "Small image text:")
            value: Discord.pausedSmallText
            onEdited: text => Discord.pausedSmallText = text
        }

        DiscordPreviewCard {
            objectName: "pausedPreviewCard"
            Layout.fillWidth: true
            detailsLine: Discord.pausedDetails
            stateLine: Discord.pausedState
            largeText: Discord.pausedLargeText
            smallText: Discord.pausedSmallText
        }

        Kirigami.Heading {
            Kirigami.FormData.isSection: true
            level: 3
            text: i18nc("@title:group", "Time")
        }

        QQC2.Switch {
            objectName: "discordTimerBox"
            Kirigami.FormData.label: i18nc("@label:switch", "Timer:")
            text: i18nc("@option:check", "Show time")
            checked: Discord.showTimer
            onToggled: Discord.showTimer = checked
        }

        QQC2.ComboBox {
            objectName: "discordTimerModeBox"
            Kirigami.FormData.label: i18nc("@label:listbox", "Time shown:")
            enabled: Discord.showTimer
            model: [i18nc("@item:inlistbox", "Elapsed"), i18nc("@item:inlistbox", "Remaining"), i18nc("@item:inlistbox", "Bar")]
            currentIndex: Discord.timer
            onActivated: index => Discord.timer = index
        }

        QQC2.ComboBox {
            objectName: "discordStatusDisplayBox"
            Kirigami.FormData.label: i18nc("@label:listbox", "Status text:")
            model: [i18nc("@item:inlistbox", "Application name"), i18nc("@item:inlistbox", "Second line"), i18nc("@item:inlistbox", "First line")]
            currentIndex: Discord.statusDisplay
            onActivated: index => Discord.statusDisplay = index
        }
    }
}
