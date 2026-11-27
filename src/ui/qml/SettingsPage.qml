// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The base of the pages of the settings window. A page that has default values shows the action "Reset to defaults".
/// The action asks for a confirmation and then emits resetConfirmed().
Kirigami.ScrollablePage {
    id: page

    /// True when the page has default values to go back to.
    property bool resettable: true

    signal resetConfirmed

    actions: Kirigami.Action {
        objectName: "resetAction"
        visible: page.resettable
        icon.name: "edit-reset"
        text: i18nc("@action:button", "Reset to defaults")
        onTriggered: resetDialog.open()
    }

    Kirigami.PromptDialog {
        id: resetDialog

        objectName: "resetDialog"
        title: i18nc("@title:dialog", "Reset to defaults")
        subtitle: i18nc("@info", "The options of this page go back to their default values.")
        standardButtons: Kirigami.Dialog.Cancel
        customFooterActions: [
            Kirigami.Action {
                objectName: "resetConfirmAction"
                text: i18nc("@action:button", "Reset")
                icon.name: "edit-reset"
                onTriggered: {
                    resetDialog.close();
                    page.resetConfirmed();
                }
            }
        ]
    }
}
