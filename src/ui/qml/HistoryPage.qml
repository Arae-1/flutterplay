// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The page "History": the plays of the user, newest first, in groups of one day.
Kirigami.Page {
    id: root

    title: i18nc("@title", "History")
    padding: 0
    header: SortBar {
        sortState: historySort
    }
    actions: [
        Kirigami.Action {
            objectName: "playHistoryAction"
            icon.name: "media-playback-start"
            text: i18nc("@action:button", "Play")
            enabled: list.history.count > 0
            onTriggered: list.playRow(0)
        },
        Kirigami.Action {
            objectName: "clearHistoryAction"
            icon.name: "edit-clear-history"
            text: i18nc("@action:button", "Clear history…")
            enabled: list.history.count > 0
            onTriggered: clearDialog.open()
        }
    ]

    SortState {
        id: historySort

        context: "history"
    }

    HistoryList {
        id: list

        anchors.fill: parent
        sort: historySort.sort
    }

    Kirigami.PromptDialog {
        id: clearDialog

        objectName: "clearHistoryDialog"
        title: i18nc("@title:dialog", "Clear history")
        subtitle: i18nc("@info", "All plays are removed from the history.")
        standardButtons: Kirigami.Dialog.Cancel
        customFooterActions: [
            Kirigami.Action {
                objectName: "clearHistoryConfirmAction"
                text: i18nc("@action:button", "Clear history")
                icon.name: "edit-clear-history"
                onTriggered: {
                    list.history.clear();
                    clearDialog.close();
                }
            }
        ]
    }
}
