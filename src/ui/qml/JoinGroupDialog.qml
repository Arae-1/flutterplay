// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The dialog that joins a group. The list shows the groups that the network search finds. The user can also type an address.
Kirigami.Dialog {
    id: root

    /// The index of the chosen group in the list, or -1.
    property int selected: -1
    property bool manual: false
    property string errorText
    property bool browsingFailed: false

    readonly property int manualPort: {
        const value = Number(portField.text.trim());
        return Number.isInteger(value) && value >= 1 && value <= 65535 ? value : -1;
    }
    readonly property bool keyValid: Player.group.isValidJoinKey(keyField.text)
    readonly property bool canJoin: !Player.group.joining && keyValid && nameField.text.trim().length > 0 && (manual ? hostField.text.trim().length > 0 && manualPort > 0 : selected >= 0)

    function join(): void {
        if (!canJoin) {
            return;
        }
        errorText = "";
        if (manual) {
            Player.group.join(hostField.text.trim(), manualPort, keyField.text, nameField.text.trim());
        } else {
            const item = groups.itemAtIndex(selected);
            Player.group.join(item.address, item.port, keyField.text, nameField.text.trim());
        }
    }

    /// The reason that a group cannot be joined, as a text. Empty for a group that can be joined.
    function unavailableReason(availability: int): string {
        switch (availability) {
        case GroupBrowser.Locked:
            return i18nc("@info", "Not accepting new members");
        case GroupBrowser.VersionMismatch:
            return i18nc("@info", "Uses a different version of the app");
        }
        return "";
    }

    objectName: "joinGroupDialog"
    title: i18nc("@title:dialog", "Join a group")
    preferredWidth: Kirigami.Units.gridUnit * 28
    standardButtons: Kirigami.Dialog.Cancel
    customFooterActions: [
        Kirigami.Action {
            objectName: "joinAction"
            text: i18nc("@action:button", "Join")
            icon.name: "list-add-user"
            enabled: root.canJoin
            onTriggered: root.join()
        }
    ]
    onAboutToShow: {
        errorText = "";
        selected = -1;
        manual = false;
        keyField.text = "";
        hostField.text = "";
        portField.text = "";
        nameField.text = Backend.userName;
        browsingFailed = !Player.group.startBrowsing();
    }
    onClosed: {
        Player.group.stopBrowsing();
        // A join that still runs ends when the user cancels the dialog.
        if (Player.group.joining) {
            Player.group.leave();
        }
    }

    // The dialog shows a failed join itself.
    Binding {
        target: GroupNotifier
        property: "joinDialogOpen"
        value: root.visible
    }

    Connections {
        target: Player.group

        function onJoinFailed(reason: int): void {
            root.errorText = GroupText.error(reason);
        }
        function onInGroupChanged(): void {
            if (Player.group.inGroup) {
                root.close();
            }
        }
    }

    ColumnLayout {
        spacing: Kirigami.Units.largeSpacing

        Kirigami.InlineMessage {
            objectName: "joinError"
            Layout.fillWidth: true
            type: Kirigami.MessageType.Error
            visible: root.errorText.length > 0
            text: root.errorText
        }
        Kirigami.InlineMessage {
            Layout.fillWidth: true
            type: Kirigami.MessageType.Information
            visible: root.browsingFailed && !root.manual
            text: i18nc("@info", "The search for groups on the network is not available. Enter the address of the group.")
        }

        QQC2.ScrollView {
            Layout.fillWidth: true
            Layout.preferredHeight: Kirigami.Units.gridUnit * 9
            visible: !root.manual && !root.browsingFailed

            ListView {
                id: groups

                objectName: "foundGroups"
                clip: true
                model: Player.group.browser
                currentIndex: root.selected

                delegate: QQC2.ItemDelegate {
                    id: groupDelegate

                    required property int index
                    required property string groupName
                    required property string hostName
                    required property var addresses
                    required property int port
                    required property int memberCount
                    required property int availability
                    required property bool joinable
                    /// An IPv4 address is preferred. An IPv6 link-local address needs a scope that the list does not know.
                    readonly property string address: addresses.find(a => !a.includes(":")) ?? addresses[0] ?? hostName
                    readonly property string reason: root.unavailableReason(availability)

                    width: ListView.view.width
                    enabled: joinable
                    highlighted: ListView.isCurrentItem
                    onClicked: root.selected = index

                    contentItem: ColumnLayout {
                        spacing: 0

                        QQC2.Label {
                            Layout.fillWidth: true
                            text: groupDelegate.groupName
                            elide: Text.ElideRight
                        }
                        QQC2.Label {
                            Layout.fillWidth: true
                            opacity: 0.7
                            elide: Text.ElideRight
                            text: groupDelegate.reason.length > 0 ? groupDelegate.reason : i18ncp("@info %2 is a host name", "%2 · %1 member", "%2 · %1 members", groupDelegate.memberCount, groupDelegate.hostName)
                        }
                    }
                }

                Kirigami.PlaceholderMessage {
                    anchors.centerIn: parent
                    width: parent.width - Kirigami.Units.gridUnit * 2
                    visible: groups.count === 0
                    text: i18nc("@info:placeholder", "No groups found")
                }
            }
        }

        QQC2.CheckBox {
            id: manualBox

            objectName: "manualAddressBox"
            text: i18nc("@option:check", "Enter address manually")
            checked: root.manual
            onToggled: root.manual = checked
        }

        Kirigami.FormLayout {
            Layout.fillWidth: true

            QQC2.TextField {
                id: hostField

                objectName: "manualHostField"
                Kirigami.FormData.label: i18nc("@label:textbox", "Address:")
                visible: root.manual
                onAccepted: root.join()
            }
            QQC2.TextField {
                id: portField

                objectName: "manualPortField"
                Kirigami.FormData.label: i18nc("@label:textbox", "Port:")
                visible: root.manual
                inputMethodHints: Qt.ImhDigitsOnly
                maximumLength: 5
                onAccepted: root.join()
            }
            QQC2.TextField {
                id: keyField

                objectName: "joinKeyField"
                Kirigami.FormData.label: i18nc("@label:textbox", "Join key:")
                maximumLength: 6
                // The key has digits and letters, and the case matters.
                validator: RegularExpressionValidator {
                    regularExpression: /[0-9A-Za-z]*/
                }
                font.family: Kirigami.Theme.fixedWidthFont.family
                onAccepted: root.join()
            }
            QQC2.TextField {
                id: nameField

                objectName: "displayNameField"
                Kirigami.FormData.label: i18nc("@label:textbox", "Your name:")
                maximumLength: 32
                onAccepted: root.join()
            }
        }

        RowLayout {
            Layout.fillWidth: true
            visible: Player.group.joining
            spacing: Kirigami.Units.largeSpacing

            QQC2.BusyIndicator {
                running: Player.group.joining
            }
            QQC2.Label {
                text: i18nc("@info:status", "Joining…")
            }
        }
    }
}
