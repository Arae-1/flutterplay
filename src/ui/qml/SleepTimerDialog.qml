// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The dialog for a sleep timer of a custom length in minutes.
Kirigami.Dialog {
    id: root

    function openDialog(): void {
        minutesBox.value = SleepTimer.lastMinutes;
        open();
    }

    objectName: "sleepTimerDialog"
    title: i18nc("@title:dialog", "Sleep timer")
    preferredWidth: Kirigami.Units.gridUnit * 18
    standardButtons: Kirigami.Dialog.Cancel
    customFooterActions: [
        Kirigami.Action {
            id: startAction

            objectName: "sleepTimerStartAction"
            text: i18nc("@action:button", "Start")
            icon.name: "chronometer"
            onTriggered: {
                SleepTimer.startMinutes(minutesBox.value);
                root.close();
            }
        }
    ]
    onOpened: minutesBox.forceActiveFocus()

    ColumnLayout {
        QQC2.SpinBox {
            id: minutesBox

            objectName: "sleepTimerMinutesBox"
            Layout.fillWidth: true
            from: 1
            to: 720
            editable: true
            textFromValue: (value, locale) => i18ncp("@label", "%1 minute", "%1 minutes", value)
            valueFromText: (text, locale) => {
                const number = parseInt(text);
                return isNaN(number) ? value : Math.min(Math.max(number, from), to);
            }
            Keys.onReturnPressed: startAction.trigger()
            Keys.onEnterPressed: startAction.trigger()
        }
    }
}
