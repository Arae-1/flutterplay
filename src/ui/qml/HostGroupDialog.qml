// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The dialog that starts a group on this device.
Kirigami.Dialog {
    id: root

    readonly property int minPort: 1024
    readonly property int maxPort: 65535
    /// The port that the text means: 0 for automatic, or -1 when the text is not a valid port.
    readonly property int port: {
        const text = portField.text.trim();
        if (text.length === 0 || text === "0") {
            return 0;
        }
        const value = Number(text);
        return Number.isInteger(value) && value >= minPort && value <= maxPort ? value : -1;
    }
    readonly property bool valid: nameField.text.trim().length > 0 && displayNameField.text.trim().length > 0 && port >= 0

    /// Start the group with the values of the form. The dialog closes when the group runs.
    function start(): void {
        if (!valid) {
            return;
        }
        const mode = modeBox.currentValue;
        if (Player.group.host(nameField.text.trim(), displayNameField.text.trim(), mode, port)) {
            close();
        } else {
            errorText = i18nc("@info", "The group cannot start. The port is in use, or the device cannot accept connections. Try another port.");
        }
    }

    property string errorText

    objectName: "hostGroupDialog"
    title: i18nc("@title:dialog", "Host a group")
    preferredWidth: Kirigami.Units.gridUnit * 26
    standardButtons: Kirigami.Dialog.Cancel
    customFooterActions: [
        Kirigami.Action {
            objectName: "hostStartAction"
            text: i18nc("@action:button", "Start")
            icon.name: "media-playback-start"
            enabled: root.valid
            onTriggered: root.start()
        }
    ]
    onAboutToShow: {
        errorText = "";
        nameField.text = i18nc("@label default name of a group, %1 is the user name", "%1’s group", Backend.userName);
        displayNameField.text = Backend.userName;
        modeBox.currentIndex = 0;
        portField.text = "";
    }

    ColumnLayout {
        spacing: Kirigami.Units.largeSpacing

        Kirigami.InlineMessage {
            objectName: "hostError"
            Layout.fillWidth: true
            type: Kirigami.MessageType.Error
            visible: root.errorText.length > 0
            text: root.errorText
        }

        Kirigami.FormLayout {
            Layout.fillWidth: true

            QQC2.TextField {
                id: nameField

                objectName: "groupNameField"
                Kirigami.FormData.label: i18nc("@label:textbox", "Group name:")
                maximumLength: 32
                onAccepted: root.start()
            }
            QQC2.TextField {
                id: displayNameField

                objectName: "hostDisplayNameField"
                Kirigami.FormData.label: i18nc("@label:textbox", "Your name:")
                maximumLength: 32
                onAccepted: root.start()
            }
            QQC2.ComboBox {
                id: modeBox

                objectName: "groupModeBox"
                Kirigami.FormData.label: i18nc("@label:listbox", "Mode:")
                textRole: "text"
                valueRole: "value"
                model: [
                    {
                        text: GroupText.mode(GroupMode.Equal),
                        value: GroupMode.Equal
                    },
                    {
                        text: GroupText.mode(GroupMode.HostControl),
                        value: GroupMode.HostControl
                    }
                ]
            }
            QQC2.TextField {
                id: portField

                objectName: "groupPortField"
                Kirigami.FormData.label: i18nc("@label:textbox", "Port:")
                placeholderText: i18nc("@info:placeholder", "Automatic")
                inputMethodHints: Qt.ImhDigitsOnly
                maximumLength: 5
                onAccepted: root.start()
            }
            QQC2.Label {
                objectName: "portHint"
                Layout.fillWidth: true
                visible: root.port < 0
                wrapMode: Text.Wrap
                color: Kirigami.Theme.negativeTextColor
                text: i18nc("@info", "Enter a port from %1 to %2, or leave the field empty.", root.minPort, root.maxPort)
            }
        }
    }
}
