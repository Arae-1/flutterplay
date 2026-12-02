// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The module of the side panel dedicated to a full-bleed audio visualiser.
PanelModule {
    moduleId: "visualiser"
    title: i18nc("@title:tab side panel", "Visualiser")
    iconName: "view-media-visualization"
    component: ColumnLayout {
        id: view

        spacing: 0

        Item {
            Layout.fillWidth: true
            Layout.fillHeight: true

            VisualiserView {
                objectName: "sidePanelVisualiser"
                anchors.fill: parent
                anchors.margins: Kirigami.Units.largeSpacing
                visible: Visualiser.enabled
                interactive: true
            }

            Kirigami.PlaceholderMessage {
                anchors.centerIn: parent
                width: parent.width - Kirigami.Units.gridUnit * 4
                visible: !Visualiser.enabled
                icon.name: "view-media-visualization"
                text: i18nc("@info:placeholder", "Visualiser is off")
                helpfulAction: Kirigami.Action {
                    icon.name: "view-media-visualization"
                    text: i18nc("@action:button", "Turn on")
                    onTriggered: Visualiser.enabled = true
                }
            }
        }

        Kirigami.Separator {
            Layout.fillWidth: true
        }

        RowLayout {
            Layout.fillWidth: true
            Layout.margins: Kirigami.Units.smallSpacing
            spacing: Kirigami.Units.smallSpacing

            QQC2.ComboBox {
                objectName: "panelVisualiserStyleBox"
                Layout.fillWidth: true
                Layout.preferredWidth: 1
                enabled: Visualiser.enabled
                model: Visualiser.styleNames
                currentIndex: Visualiser.style
                onActivated: index => Visualiser.style = index
                Accessible.name: i18nc("@label:listbox", "Style")
            }

            QQC2.ComboBox {
                objectName: "panelVisualiserPresetBox"
                Layout.fillWidth: true
                Layout.preferredWidth: 1
                enabled: Visualiser.enabled
                model: Visualiser.presetNames
                currentIndex: -1
                displayText: currentIndex >= 0 ? currentText : i18nc("@item:inlistbox", "Preset…")
                onActivated: index => {
                    Visualiser.applyPreset(Visualiser.presetNames[index]);
                    currentIndex = -1;
                }
                Accessible.name: i18nc("@label:listbox", "Preset")
            }

            ModeToggle {
                objectName: "panelVisualiserToggle"
                active: Visualiser.enabled
                icon.name: "view-media-visualization"
                text: Visualiser.enabled ? i18nc("@action:button", "Turn off visualiser") : i18nc("@action:button", "Turn on visualiser")
                onActivated: Visualiser.enabled = !Visualiser.enabled
            }

            QQC2.ToolButton {
                objectName: "panelVisualiserSettingsButton"
                icon.name: "configure"
                display: QQC2.AbstractButton.IconOnly
                text: i18nc("@action:button", "Visualiser settings…")
                QQC2.ToolTip.text: text
                QQC2.ToolTip.visible: hovered
                QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                onClicked: Window.window.openSettings("visualiser")
            }
        }
    }
}
