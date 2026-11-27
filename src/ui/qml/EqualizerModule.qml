// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The module of the side panel with the graphic equalizer: a switch, the presets, and one slider for each band and for the preamp.
PanelModule {
    moduleId: "equalizer"
    title: i18nc("@title:tab side panel", "Equalizer")
    iconName: "view-media-equalizer"

    /// One slider with its value above and its name below.
    component GainSlider: ColumnLayout {
        id: gain

        property alias from: slider.from
        property alias to: slider.to
        property real value
        property string label
        /// The text of the tooltip, for example "Gain at 125 Hz".
        property string description
        signal moved(real value)

        function format(db: real): string {
            const text = Math.abs(db).toFixed(db % 1 === 0 ? 0 : 1);
            return db > 0 ? "+" + text : db < 0 ? "−" + text : text;
        }

        spacing: 0

        QQC2.Label {
            Layout.fillWidth: true
            Layout.preferredWidth: 0
            horizontalAlignment: Text.AlignHCenter
            font: Kirigami.Theme.smallFont
            fontSizeMode: Text.HorizontalFit
            minimumPointSize: 6
            text: gain.format(gain.value)
        }
        QQC2.Slider {
            id: slider

            objectName: "gainSlider"
            Layout.alignment: Qt.AlignHCenter
            Layout.fillHeight: true
            orientation: Qt.Vertical
            stepSize: 0.5
            Kirigami.StyleHints.tickMarkStepSize: -1 // The style draws no tick marks. The slider keeps its step.
            snapMode: QQC2.Slider.SnapAlways
            value: gain.value
            onMoved: gain.moved(value)
            Accessible.name: gain.description

            QQC2.ToolTip.text: gain.description + ": " + i18nc("@info:tooltip gain in decibels", "%1 dB", gain.format(gain.value))
            QQC2.ToolTip.visible: hovered || pressed
            QQC2.ToolTip.delay: pressed ? 0 : Kirigami.Units.toolTipDelay

            // A double click puts the slider back to 0 dB.
            TapHandler {
                acceptedButtons: Qt.LeftButton
                gesturePolicy: TapHandler.WithinBounds
                onDoubleTapped: gain.moved(0)
            }
        }
        QQC2.Label {
            Layout.fillWidth: true
            Layout.preferredWidth: 0
            horizontalAlignment: Text.AlignHCenter
            font: Kirigami.Theme.smallFont
            fontSizeMode: Text.HorizontalFit
            minimumPointSize: 6
            opacity: 0.7
            text: gain.label
        }
    }

    component: ColumnLayout {
        id: view

        readonly property var equalizer: Player.equalizer

        function presetIndex(): int {
            const presets = equalizer.presets;
            for (let i = 0; i < presets.length; ++i) {
                if (presets[i].id === equalizer.currentPreset) {
                    return i;
                }
            }
            return -1;
        }

        spacing: Kirigami.Units.largeSpacing

        Kirigami.Dialog {
            id: saveDialog

            title: i18nc("@title:dialog", "Save preset")
            standardButtons: Kirigami.Dialog.Cancel
            customFooterActions: [
                Kirigami.Action {
                    text: i18nc("@action:button", "Save")
                    icon.name: "document-save"
                    enabled: view.equalizer.canSavePreset(nameField.text)
                    onTriggered: saveDialog.accept()
                }
            ]
            onOpened: {
                nameField.text = "";
                nameField.forceActiveFocus();
            }
            onAccepted: view.equalizer.savePreset(nameField.text)

            ColumnLayout {
                spacing: Kirigami.Units.smallSpacing

                QQC2.TextField {
                    id: nameField

                    Layout.preferredWidth: Kirigami.Units.gridUnit * 16
                    Layout.margins: Kirigami.Units.largeSpacing
                    placeholderText: i18nc("@info:placeholder", "Name of the preset")
                    onAccepted: if (view.equalizer.canSavePreset(text)) saveDialog.accept()
                }
            }
        }

        QQC2.Switch {
            objectName: "equalizerSwitch"
            Layout.fillWidth: true
            Layout.leftMargin: Kirigami.Units.largeSpacing
            Layout.rightMargin: Kirigami.Units.largeSpacing
            Layout.topMargin: Kirigami.Units.largeSpacing
            text: i18nc("@option:check", "Use the equalizer")
            checked: view.equalizer.enabled
            onToggled: view.equalizer.enabled = checked
        }

        RowLayout {
            Layout.fillWidth: true
            Layout.leftMargin: Kirigami.Units.largeSpacing
            Layout.rightMargin: Kirigami.Units.largeSpacing
            spacing: Kirigami.Units.smallSpacing

            QQC2.ComboBox {
                id: presetBox

                objectName: "equalizerPresetBox"
                Layout.fillWidth: true
                model: view.equalizer.presets
                textRole: "name"
                currentIndex: view.presetIndex()
                displayText: currentIndex >= 0 ? currentText : i18nc("@item:inlistbox equalizer, the gains are not a preset", "Custom")
                onActivated: index => view.equalizer.applyPreset(view.equalizer.presets[index].id)
                Accessible.name: i18nc("@label:listbox", "Preset")
            }
            QQC2.ToolButton {
                icon.name: "document-save"
                display: QQC2.AbstractButton.IconOnly
                text: i18nc("@action:button", "Save preset…")
                QQC2.ToolTip.text: text
                QQC2.ToolTip.visible: hovered
                QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                onClicked: saveDialog.open()
            }
            QQC2.ToolButton {
                readonly property var current: presetBox.currentIndex >= 0 ? view.equalizer.presets[presetBox.currentIndex] : null

                icon.name: "edit-delete"
                display: QQC2.AbstractButton.IconOnly
                text: i18nc("@action:button", "Delete preset")
                enabled: current !== null && !current.builtIn
                QQC2.ToolTip.text: text
                QQC2.ToolTip.visible: hovered
                QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                onClicked: view.equalizer.deletePreset(current.id)
            }
        }

        RowLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.leftMargin: Kirigami.Units.smallSpacing
            Layout.rightMargin: Kirigami.Units.smallSpacing
            spacing: 0
            opacity: view.equalizer.enabled ? 1 : 0.5

            GainSlider {
                objectName: "preampSlider"
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.preferredWidth: 1
                from: -12
                to: 12
                value: view.equalizer.preampDb
                label: i18nc("@label:slider preamp, short", "Pre")
                description: i18nc("@info:tooltip", "Preamp")
                onMoved: value => view.equalizer.preampDb = value
            }
            Kirigami.Separator {
                Layout.fillHeight: true
                Layout.margins: Kirigami.Units.smallSpacing
            }
            Repeater {
                model: view.equalizer.bandLabels

                delegate: GainSlider {
                    required property int index
                    required property string modelData

                    objectName: "bandSlider" + index
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    Layout.preferredWidth: 1
                    from: view.equalizer.minGainDb
                    to: view.equalizer.maxGainDb
                    value: view.equalizer.gainsDb[index]
                    label: modelData
                    description: i18nc("@info:tooltip %1 is a frequency, for example 125 or 1k", "Gain at %1 Hz", modelData)
                    onMoved: value => view.equalizer.setGain(index, value)
                }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            Layout.leftMargin: Kirigami.Units.largeSpacing
            Layout.rightMargin: Kirigami.Units.largeSpacing

            QQC2.CheckBox {
                Layout.fillWidth: true
                text: i18nc("@option:check", "Lower the volume for boosts")
                checked: view.equalizer.autoHeadroom
                onToggled: view.equalizer.autoHeadroom = checked
                QQC2.ToolTip.text: i18nc("@info:tooltip", "Lowers the volume by the highest boost of the curve. A boost then cannot distort the sound.")
                QQC2.ToolTip.visible: hovered
                QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            }
            QQC2.Label {
                visible: view.equalizer.autoHeadroom && view.equalizer.headroomDb > 0.05
                opacity: 0.7
                text: i18nc("@info volume change in decibels", "−%1 dB", view.equalizer.headroomDb.toFixed(1))
            }
        }

        QQC2.Button {
            objectName: "audioSettingsLink"
            Layout.alignment: Qt.AlignRight
            Layout.rightMargin: Kirigami.Units.largeSpacing
            Layout.bottomMargin: Kirigami.Units.largeSpacing
            flat: true
            icon.name: "configure"
            text: i18nc("@action:button opens the audio settings page", "Audio settings…")
            onClicked: Window.window.openSettings("audio")
        }
    }
}
