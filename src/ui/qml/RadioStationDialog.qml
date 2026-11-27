// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The dialog that adds or edits an internet radio station.
Kirigami.Dialog {
    id: root

    property string stationId
    readonly property bool editMode: stationId.length > 0
    readonly property bool validName: nameField.text.trim().length > 0
    readonly property bool validStreamUrl: Radio.isValidStreamUrl(streamUrlField.text)
    readonly property bool validHomePageUrl: homePageUrlField.text.trim().length === 0 || Radio.isValidStreamUrl(homePageUrlField.text)
    readonly property bool canConfirm: validName && validStreamUrl && validHomePageUrl && !Backend.offlineMode.offline

    function openAdd(): void {
        stationId = "";
        nameField.text = "";
        streamUrlField.text = "";
        homePageUrlField.text = "";
        open();
    }

    function openEdit(id: string, name: string, streamUrl: string, homePageUrl: string): void {
        stationId = id;
        nameField.text = name;
        streamUrlField.text = streamUrl;
        homePageUrlField.text = homePageUrl;
        open();
    }

    function confirm(): void {
        if (!canConfirm) {
            return;
        }
        if (editMode) {
            Radio.updateStation(stationId, nameField.text, streamUrlField.text, homePageUrlField.text);
        } else {
            Radio.createStation(nameField.text, streamUrlField.text, homePageUrlField.text);
        }
        close();
    }

    objectName: "radioStationDialog"
    title: editMode ? i18nc("@title:dialog", "Edit radio station") : i18nc("@title:dialog", "Add radio station")
    preferredWidth: Kirigami.Units.gridUnit * 22
    standardButtons: Kirigami.Dialog.Cancel
    customFooterActions: [
        Kirigami.Action {
            id: saveAction

            objectName: "radioStationSaveAction"
            text: root.editMode ? i18nc("@action:button", "Save") : i18nc("@action:button", "Add")
            icon.name: root.editMode ? "document-save" : "list-add"
            enabled: root.canConfirm
            onTriggered: root.confirm()
        }
    ]
    onOpened: nameField.forceActiveFocus()

    ColumnLayout {
        spacing: Kirigami.Units.smallSpacing

        QQC2.Label {
            Layout.fillWidth: true
            text: i18nc("@label:textbox", "Name")
            elide: Text.ElideRight
        }

        QQC2.TextField {
            id: nameField

            objectName: "radioNameField"
            Layout.fillWidth: true
            placeholderText: i18nc("@info:placeholder", "Station name")
            maximumLength: 200
            onAccepted: {
                if (saveAction.enabled) {
                    saveAction.trigger();
                }
            }
        }

        QQC2.Label {
            Layout.fillWidth: true
            Layout.topMargin: Kirigami.Units.smallSpacing
            text: i18nc("@label:textbox", "Stream URL")
            elide: Text.ElideRight
        }

        QQC2.TextField {
            id: streamUrlField

            objectName: "radioStreamUrlField"
            Layout.fillWidth: true
            placeholderText: i18nc("@info:placeholder", "https://example.com/stream")
            maximumLength: 2000
            onAccepted: {
                if (saveAction.enabled) {
                    saveAction.trigger();
                }
            }
        }

        QQC2.Label {
            objectName: "radioStreamUrlHint"
            Layout.fillWidth: true
            visible: streamUrlField.text.trim().length > 0 && !root.validStreamUrl
            text: i18nc("@info", "Use an http:// or https:// address.")
            font: Kirigami.Theme.smallFont
            color: Kirigami.Theme.negativeTextColor
            wrapMode: Text.WordWrap
        }

        QQC2.Label {
            Layout.fillWidth: true
            Layout.topMargin: Kirigami.Units.smallSpacing
            text: i18nc("@label:textbox", "Homepage URL (optional)")
            elide: Text.ElideRight
        }

        QQC2.TextField {
            id: homePageUrlField

            objectName: "radioHomePageUrlField"
            Layout.fillWidth: true
            placeholderText: i18nc("@info:placeholder", "https://example.com")
            maximumLength: 2000
            onAccepted: {
                if (saveAction.enabled) {
                    saveAction.trigger();
                }
            }
        }

        QQC2.Label {
            objectName: "radioHomePageUrlHint"
            Layout.fillWidth: true
            visible: homePageUrlField.text.trim().length > 0 && !root.validHomePageUrl
            text: i18nc("@info", "Use an http:// or https:// address.")
            font: Kirigami.Theme.smallFont
            color: Kirigami.Theme.negativeTextColor
            wrapMode: Text.WordWrap
        }
    }
}
