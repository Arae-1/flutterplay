// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// Metadata provider priority, toggles, optional TheAudioDB API key, and cache controls.
SettingsPage {
    id: page

    function providerLabel(id: string): string {
        switch (id) {
        case "subsonic":
            return i18nc("@option:check metadata provider", "Subsonic Server");
        case "musicbrainz":
            return i18nc("@option:check metadata provider", "MusicBrainz");
        case "wikipedia":
            return i18nc("@option:check metadata provider", "Wikipedia / Wikidata");
        case "listenbrainz":
            return i18nc("@option:check metadata provider", "ListenBrainz");
        case "coverartarchive":
            return i18nc("@option:check metadata provider", "Cover Art Archive");
        case "theaudiodb":
            return i18nc("@option:check metadata provider", "TheAudioDB");
        default:
            return id;
        }
    }

    title: i18nc("@title", "Metadata")

    onResetConfirmed: AppSettings.resetMetadata()

    Kirigami.FormLayout {
        Kirigami.Heading {
            Kirigami.FormData.isSection: true
            level: 3
            text: i18nc("@title:group", "Providers")
        }

        ColumnLayout {
            objectName: "metadataProvidersList"
            Kirigami.FormData.label: i18nc("@label", "Priority:")
            spacing: Kirigami.Units.smallSpacing

            Repeater {
                model: AppSettings.metadataProviders

                RowLayout {
                    required property string modelData
                    required property int index

                    objectName: "metadataProviderRow-" + modelData
                    Layout.fillWidth: true
                    spacing: Kirigami.Units.smallSpacing

                    QQC2.Switch {
                        objectName: "metadataProviderSwitch-" + modelData
                        Layout.fillWidth: true
                        text: page.providerLabel(modelData)
                        checked: AppSettings.isMetadataProviderEnabled(modelData)
                        onToggled: AppSettings.setMetadataProviderEnabled(modelData, checked)
                    }

                    QQC2.ToolButton {
                        objectName: "metadataProviderUp-" + modelData
                        icon.name: "go-up"
                        display: QQC2.AbstractButton.IconOnly
                        text: i18nc("@action:button", "Move up")
                        enabled: index > 0
                        onClicked: AppSettings.moveMetadataProvider(index, index - 1)

                        QQC2.ToolTip.text: text
                        QQC2.ToolTip.visible: hovered
                        QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                    }

                    QQC2.ToolButton {
                        objectName: "metadataProviderDown-" + modelData
                        icon.name: "go-down"
                        display: QQC2.AbstractButton.IconOnly
                        text: i18nc("@action:button", "Move down")
                        enabled: index < AppSettings.metadataProviders.length - 1
                        onClicked: AppSettings.moveMetadataProvider(index, index + 1)

                        QQC2.ToolTip.text: text
                        QQC2.ToolTip.visible: hovered
                        QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                    }
                }
            }
        }

        Kirigami.Heading {
            Kirigami.FormData.isSection: true
            level: 3
            text: i18nc("@title:group", "TheAudioDB")
        }

        RowLayout {
            Kirigami.FormData.label: i18nc("@label:textbox", "API key:")
            spacing: Kirigami.Units.smallSpacing

            QQC2.TextField {
                id: apiKeyField

                objectName: "theAudioDbApiKeyField"
                Layout.minimumWidth: Kirigami.Units.gridUnit * 14
                echoMode: TextInput.Password
                placeholderText: AppSettings.hasTheAudioDbApiKey ? i18nc("@info:placeholder", "Saved") : ""
                onAccepted: {
                    if (text.trim().length > 0) {
                        AppSettings.setTheAudioDbApiKey(text);
                        clear();
                    }
                }
            }

            QQC2.Button {
                objectName: "saveTheAudioDbKeyButton"
                text: i18nc("@action:button", "Save")
                enabled: apiKeyField.text.trim().length > 0
                onClicked: {
                    AppSettings.setTheAudioDbApiKey(apiKeyField.text);
                    apiKeyField.clear();
                }
            }

            QQC2.Button {
                objectName: "clearTheAudioDbKeyButton"
                text: i18nc("@action:button", "Clear")
                enabled: AppSettings.hasTheAudioDbApiKey || apiKeyField.text.length > 0
                onClicked: {
                    AppSettings.setTheAudioDbApiKey("");
                    apiKeyField.clear();
                }
            }
        }

        Kirigami.Heading {
            Kirigami.FormData.isSection: true
            level: 3
            text: i18nc("@title:group", "Cache")
        }

        QQC2.Button {
            objectName: "clearMetadataCacheButton"
            Kirigami.FormData.label: ""
            icon.name: "edit-clear"
            text: i18nc("@action:button", "Clear metadata cache")
            enabled: Backend.state === Backend.Ready
            onClicked: AppSettings.clearMetadataCache()
        }
    }
}
