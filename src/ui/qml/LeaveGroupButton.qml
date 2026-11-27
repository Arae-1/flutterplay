// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The button that leaves the group. A member leaves at once. The host first confirms, because the group ends for everyone.
QQC2.Button {
    id: root

    readonly property bool hosting: Player.group.role === GroupPlayback.Host

    objectName: "leaveGroupButton"
    icon.name: hosting ? "user-group-delete" : "application-exit"
    text: hosting ? i18nc("@action:button", "End group") : i18nc("@action:button", "Leave group")
    onClicked: hosting ? endDialog.open() : Player.group.leave()

    Kirigami.PromptDialog {
        id: endDialog

        objectName: "endGroupDialog"
        title: i18nc("@title:dialog", "End group")
        subtitle: i18nc("@info", "The group ends for everyone. All members leave the group.")
        standardButtons: Kirigami.Dialog.Cancel
        customFooterActions: [
            Kirigami.Action {
                objectName: "endGroupConfirmAction"
                text: i18nc("@action:button", "End group")
                icon.name: "user-group-delete"
                onTriggered: {
                    endDialog.close();
                    Player.group.leave();
                }
            }
        ]
    }
}
