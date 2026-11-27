// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// Settings page for application shortcuts and global shortcuts.
SettingsPage {
    id: page

    title: i18nc("@title", "Shortcuts")

    onResetConfirmed: {
        AppShortcuts.resetAll();
        Shortcuts.resetAll();
    }

    Kirigami.FormLayout {
        Kirigami.Heading {
            Kirigami.FormData.isSection: true
            level: 3
            text: i18nc("@title:group", "Application shortcuts")
        }

        Repeater {
            model: AppShortcuts

            delegate: RowLayout {
                id: appRow

                required property string id
                required property string label
                required property string sequence
                required property string defaultSequence
                required property bool isDefault

                Kirigami.FormData.label: i18nc("@label", "%1:", appRow.label)
                spacing: Kirigami.Units.smallSpacing

                ShortcutCaptureButton {
                    objectName: "appShortcutButton_" + appRow.id
                    sequence: appRow.sequence
                    onCaptured: newSequence => {
                        if (AppShortcuts.setShortcut(appRow.id, newSequence)) {
                            const win = applicationWindow();
                            if (win) {
                                win.showPassiveNotification(i18nc("@info:status", "Removed the duplicate shortcut from another action."));
                            }
                        }
                    }
                }

                QQC2.ToolButton {
                    objectName: "appShortcutClear_" + appRow.id
                    icon.name: "edit-clear"
                    display: QQC2.AbstractButton.IconOnly
                    enabled: appRow.sequence.length > 0
                    text: i18nc("@info:tooltip", "Clear shortcut")
                    Accessible.name: text
                    onClicked: AppShortcuts.setShortcut(appRow.id, "")

                    QQC2.ToolTip.text: text
                    QQC2.ToolTip.visible: hovered
                    QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                }

                QQC2.ToolButton {
                    objectName: "appShortcutReset_" + appRow.id
                    icon.name: "edit-reset"
                    display: QQC2.AbstractButton.IconOnly
                    enabled: !appRow.isDefault
                    text: i18nc("@info:tooltip", "Reset to default")
                    Accessible.name: text
                    onClicked: AppShortcuts.resetShortcut(appRow.id)

                    QQC2.ToolTip.text: text
                    QQC2.ToolTip.visible: hovered
                    QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                }
            }
        }

        Kirigami.Heading {
            Kirigami.FormData.isSection: true
            level: 3
            text: i18nc("@title:group", "Global shortcuts")
        }

        Kirigami.InlineMessage {
            objectName: "globalShortcutsUnavailableNotice"
            Kirigami.FormData.isSection: true
            Layout.fillWidth: true
            type: Kirigami.MessageType.Information
            visible: !Shortcuts.available
            text: i18nc("@info", "Global shortcuts are not available on this desktop.")
        }

        Repeater {
            model: Shortcuts

            delegate: RowLayout {
                id: globalRow

                required property string id
                required property string label
                required property string sequence

                Kirigami.FormData.label: i18nc("@label", "%1:", globalRow.label)
                spacing: Kirigami.Units.smallSpacing

                ShortcutCaptureButton {
                    objectName: "globalShortcutButton_" + globalRow.id
                    enabled: Shortcuts.available
                    sequence: globalRow.sequence
                    onCaptured: newSequence => Shortcuts.setGlobalShortcut(globalRow.id, newSequence)
                }

                QQC2.ToolButton {
                    objectName: "globalShortcutClear_" + globalRow.id
                    icon.name: "edit-clear"
                    display: QQC2.AbstractButton.IconOnly
                    enabled: Shortcuts.available && globalRow.sequence.length > 0
                    text: i18nc("@info:tooltip", "Clear shortcut")
                    Accessible.name: text
                    onClicked: Shortcuts.setGlobalShortcut(globalRow.id, "")

                    QQC2.ToolTip.text: text
                    QQC2.ToolTip.visible: hovered
                    QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                }

                QQC2.ToolButton {
                    objectName: "globalShortcutReset_" + globalRow.id
                    icon.name: "edit-reset"
                    display: QQC2.AbstractButton.IconOnly
                    enabled: Shortcuts.available && globalRow.sequence.length > 0
                    text: i18nc("@info:tooltip", "Reset to default")
                    Accessible.name: text
                    onClicked: Shortcuts.setGlobalShortcut(globalRow.id, "")

                    QQC2.ToolTip.text: text
                    QQC2.ToolTip.visible: hovered
                    QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                }
            }
        }
    }
}
