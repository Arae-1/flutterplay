// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The settings of the visualiser with a live preview, presets, placements, shape, colour, and audio controls.
SettingsPage {
    id: page

    readonly property var barCountValues: [0, 16, 24, 32, 48, 64]

    function barCountIndex(count: int): int {
        const idx = barCountValues.indexOf(count);
        return idx >= 0 ? idx : 0;
    }

    function formatSignedDb(value: real): string {
        const text = Math.abs(value).toFixed(value % 1 === 0 ? 0 : 1);
        const signed = value > 0 ? "+" + text : value < 0 ? "−" + text : text;
        return i18nc("@info decibels", "%1 dB", signed);
    }

    title: i18nc("@title", "Visualiser")

    onResetConfirmed: Visualiser.resetToDefaults()

    component SliderRow: RowLayout {
        id: row

        property alias from: slider.from
        property alias to: slider.to
        property alias stepSize: slider.stepSize
        property real value
        property string valueText
        property string accessibleName
        signal moved(real value)

        Layout.fillWidth: true
        spacing: Kirigami.Units.smallSpacing

        QQC2.Slider {
            id: slider

            Layout.fillWidth: true
            Layout.minimumWidth: Kirigami.Units.gridUnit * 10
            Kirigami.StyleHints.tickMarkStepSize: -1
            snapMode: QQC2.Slider.SnapAlways
            value: row.value
            onMoved: row.moved(value)
            Accessible.name: row.accessibleName
        }

        QQC2.Label {
            Layout.minimumWidth: Kirigami.Units.gridUnit * 3.5
            horizontalAlignment: Text.AlignRight
            font.features: ({ "tnum": 1 })
            text: row.valueText
        }
    }

    Kirigami.Dialog {
        id: savePresetDialog

        title: i18nc("@title:dialog", "Save preset")
        standardButtons: Kirigami.Dialog.Cancel
        customFooterActions: [
            Kirigami.Action {
                text: i18nc("@action:button", "Save")
                icon.name: "document-save"
                enabled: presetNameField.text.trim().length > 0
                onTriggered: savePresetDialog.accept()
            }
        ]
        onOpened: {
            presetNameField.text = "";
            presetNameField.forceActiveFocus();
        }
        onAccepted: Visualiser.saveCustomPreset(presetNameField.text.trim())

        ColumnLayout {
            spacing: Kirigami.Units.smallSpacing

            QQC2.TextField {
                id: presetNameField

                Layout.preferredWidth: Kirigami.Units.gridUnit * 16
                Layout.margins: Kirigami.Units.largeSpacing
                placeholderText: i18nc("@info:placeholder", "Preset name")
                onAccepted: if (text.trim().length > 0) savePresetDialog.accept()
            }
        }
    }

    ColumnLayout {
        width: parent.width
        spacing: Kirigami.Units.largeSpacing

        // Live preview card
        Rectangle {
            objectName: "visualiserPreviewCard"
            Layout.fillWidth: true
            Layout.maximumWidth: Kirigami.Units.gridUnit * 36
            Layout.alignment: Qt.AlignHCenter
            Layout.preferredHeight: 120
            radius: Kirigami.Units.cornerRadius * 2
            color: Kirigami.Theme.backgroundColor
            border.width: 1
            border.color: Kirigami.ColorUtils.linearInterpolation(Kirigami.Theme.backgroundColor, Kirigami.Theme.textColor, 0.15)
            clip: true

            VisualiserView {
                objectName: "visualiserPreview"
                anchors.fill: parent
                anchors.margins: Kirigami.Units.smallSpacing
                previewMode: true
                interactive: true
            }

            Rectangle {
                anchors.top: parent.top
                anchors.right: parent.right
                anchors.margins: Kirigami.Units.smallSpacing
                radius: Kirigami.Units.cornerRadius
                color: Qt.alpha(Kirigami.Theme.backgroundColor, 0.78)
                implicitWidth: previewStyleLabel.implicitWidth + Kirigami.Units.largeSpacing
                implicitHeight: previewStyleLabel.implicitHeight + Kirigami.Units.smallSpacing

                QQC2.Label {
                    id: previewStyleLabel

                    anchors.centerIn: parent
                    font: Kirigami.Theme.smallFont
                    opacity: 0.85
                    text: Visualiser.styleName
                }
            }
        }

        Kirigami.FormLayout {
            Layout.fillWidth: true

            QQC2.Switch {
                objectName: "visualiserEnabledBox"
                Kirigami.FormData.label: i18nc("@label:switch", "Visualiser:")
                text: i18nc("@option:check", "Enable visualiser")
                checked: Visualiser.enabled
                onToggled: Visualiser.enabled = checked
            }

            // --- Presets ---
            Kirigami.Separator {
                Kirigami.FormData.isSection: true
                Kirigami.FormData.label: i18nc("@title:group", "Presets")
            }

            RowLayout {
                Kirigami.FormData.label: i18nc("@label:listbox", "Preset:")
                Layout.fillWidth: true
                spacing: Kirigami.Units.smallSpacing

                QQC2.ComboBox {
                    id: presetBox

                    objectName: "visualiserPresetBox"
                    Layout.fillWidth: true
                    enabled: Visualiser.enabled
                    model: Visualiser.presetNames
                    currentIndex: -1
                    displayText: currentIndex >= 0 ? currentText : i18nc("@item:inlistbox", "Select preset…")
                    onActivated: index => {
                        Visualiser.applyPreset(Visualiser.presetNames[index]);
                        currentIndex = -1;
                    }
                    Accessible.name: i18nc("@label:listbox", "Preset")
                }

                QQC2.ToolButton {
                    objectName: "visualiserSavePresetButton"
                    enabled: Visualiser.enabled
                    icon.name: "document-save"
                    display: QQC2.AbstractButton.IconOnly
                    text: i18nc("@action:button", "Save preset…")
                    QQC2.ToolTip.text: text
                    QQC2.ToolTip.visible: hovered
                    QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                    onClicked: savePresetDialog.open()
                }

                QQC2.ToolButton {
                    objectName: "visualiserResetButton"
                    icon.name: "edit-reset"
                    display: QQC2.AbstractButton.IconOnly
                    text: i18nc("@action:button", "Reset defaults")
                    QQC2.ToolTip.text: text
                    QQC2.ToolTip.visible: hovered
                    QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                    onClicked: Visualiser.resetToDefaults()
                }
            }

            RowLayout {
                Kirigami.FormData.label: i18nc("@label:listbox", "Custom presets:")
                visible: Visualiser.customPresetNames.length > 0
                Layout.fillWidth: true
                spacing: Kirigami.Units.smallSpacing

                QQC2.ComboBox {
                    id: customPresetBox

                    objectName: "visualiserCustomPresetBox"
                    Layout.fillWidth: true
                    enabled: Visualiser.enabled
                    model: Visualiser.customPresetNames
                    onActivated: index => {
                        if (index >= 0 && index < Visualiser.customPresetNames.length) {
                            Visualiser.applyPreset(Visualiser.customPresetNames[index]);
                        }
                    }
                    Accessible.name: i18nc("@label:listbox", "Custom presets")
                }

                QQC2.ToolButton {
                    objectName: "visualiserDeletePresetButton"
                    enabled: Visualiser.enabled && customPresetBox.currentIndex >= 0
                    icon.name: "edit-delete"
                    display: QQC2.AbstractButton.IconOnly
                    text: i18nc("@action:button", "Delete preset")
                    QQC2.ToolTip.text: text
                    QQC2.ToolTip.visible: hovered
                    QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                    onClicked: {
                        const idx = customPresetBox.currentIndex;
                        if (idx >= 0 && idx < Visualiser.customPresetNames.length) {
                            Visualiser.deleteCustomPreset(Visualiser.customPresetNames[idx]);
                        }
                    }
                }
            }

            // --- Placement ---
            Kirigami.Separator {
                Kirigami.FormData.isSection: true
                Kirigami.FormData.label: i18nc("@title:group", "Placement")
            }

            QQC2.Switch {
                objectName: "visualiserSidePanelBox"
                Kirigami.FormData.label: i18nc("@label:switch", "Side panel:")
                text: i18nc("@option:check", "Show side panel tab")
                enabled: Visualiser.enabled
                checked: Visualiser.showInSidePanel
                onToggled: Visualiser.showInSidePanel = checked
            }

            QQC2.Switch {
                objectName: "visualiserBottomBarBackdropBox"
                Kirigami.FormData.label: i18nc("@label:switch", "Bottom bar:")
                text: i18nc("@option:check", "Backdrop behind player bar")
                enabled: Visualiser.enabled
                checked: Visualiser.showInBottomBarBackdrop
                onToggled: Visualiser.showInBottomBarBackdrop = checked
            }

            QQC2.Switch {
                objectName: "visualiserBottomBarStripBox"
                text: i18nc("@option:check", "Strip below seek bar")
                enabled: Visualiser.enabled
                checked: Visualiser.showInBottomBarStrip
                onToggled: Visualiser.showInBottomBarStrip = checked
            }

            SliderRow {
                objectName: "visualiserStripHeightSlider"
                Kirigami.FormData.label: i18nc("@label:slider", "Strip height:")
                visible: Visualiser.showInBottomBarStrip
                enabled: Visualiser.enabled
                from: 18
                to: 96
                stepSize: 2
                value: Visualiser.stripHeight
                valueText: i18nc("@info pixels", "%1 px", Visualiser.stripHeight)
                accessibleName: i18nc("@label:slider", "Strip height")
                onMoved: value => Visualiser.stripHeight = Math.round(value)
            }

            QQC2.Switch {
                objectName: "visualiserNowPlayingBox"
                Kirigami.FormData.label: i18nc("@label:switch", "Now playing:")
                text: i18nc("@option:check", "Show in Now playing panel")
                enabled: Visualiser.enabled
                checked: Visualiser.showInNowPlaying
                onToggled: Visualiser.showInNowPlaying = checked
            }

            QQC2.Switch {
                objectName: "visualiserMiniPlayerBox"
                Kirigami.FormData.label: i18nc("@label:switch", "Mini player:")
                text: i18nc("@option:check", "Backdrop in mini player")
                enabled: Visualiser.enabled
                checked: Visualiser.showInMiniPlayer
                onToggled: Visualiser.showInMiniPlayer = checked
            }

            SliderRow {
                objectName: "visualiserBackdropOpacitySlider"
                Kirigami.FormData.label: i18nc("@label:slider", "Backdrop opacity:")
                enabled: Visualiser.enabled
                from: 0.05
                to: 0.80
                stepSize: 0.01
                value: Visualiser.backdropOpacity
                valueText: i18nc("@info percent", "%1%", Math.round(Visualiser.backdropOpacity * 100))
                accessibleName: i18nc("@label:slider", "Backdrop opacity")
                onMoved: value => Visualiser.backdropOpacity = value
            }

            // --- Style ---
            Kirigami.Separator {
                Kirigami.FormData.isSection: true
                Kirigami.FormData.label: i18nc("@title:group", "Style")
            }

            QQC2.ComboBox {
                objectName: "visualiserStyleBox"
                Kirigami.FormData.label: i18nc("@label:listbox", "Style:")
                enabled: Visualiser.enabled
                model: Visualiser.styleNames
                currentIndex: Visualiser.style
                onActivated: index => Visualiser.style = index
            }

            // --- Shape ---
            Kirigami.Separator {
                Kirigami.FormData.isSection: true
                Kirigami.FormData.label: i18nc("@title:group", "Shape")
            }

            QQC2.ComboBox {
                objectName: "visualiserBarCountBox"
                Kirigami.FormData.label: i18nc("@label:listbox", "Band density:")
                enabled: Visualiser.enabled
                model: [i18nc("@item:inlistbox", "Auto"), "16", "24", "32", "48", "64"]
                currentIndex: page.barCountIndex(Visualiser.barCount)
                onActivated: index => Visualiser.barCount = page.barCountValues[index]
            }

            SliderRow {
                objectName: "visualiserBarGapSlider"
                Kirigami.FormData.label: i18nc("@label:slider", "Spacing:")
                enabled: Visualiser.enabled
                from: 0.0
                to: 0.6
                stepSize: 0.02
                value: Visualiser.barGap
                valueText: i18nc("@info percent", "%1%", Math.round(Visualiser.barGap * 100))
                accessibleName: i18nc("@label:slider", "Spacing")
                onMoved: value => Visualiser.barGap = value
            }

            SliderRow {
                objectName: "visualiserCornerRadiusSlider"
                Kirigami.FormData.label: i18nc("@label:slider", "Corner roundness:")
                enabled: Visualiser.enabled
                from: 0.0
                to: 1.0
                stepSize: 0.05
                value: Visualiser.cornerRadius
                valueText: i18nc("@info percent", "%1%", Math.round(Visualiser.cornerRadius * 100))
                accessibleName: i18nc("@label:slider", "Corner roundness")
                onMoved: value => Visualiser.cornerRadius = value
            }

            QQC2.Switch {
                objectName: "visualiserPeakHoldBox"
                Kirigami.FormData.label: i18nc("@label:switch", "Peak hold:")
                text: i18nc("@option:check", "Show falling peak caps")
                enabled: Visualiser.enabled
                checked: Visualiser.peakHold
                onToggled: Visualiser.peakHold = checked
            }

            SliderRow {
                objectName: "visualiserPeakHoldMsSlider"
                Kirigami.FormData.label: i18nc("@label:slider", "Hold time:")
                visible: Visualiser.peakHold
                enabled: Visualiser.enabled
                from: 100
                to: 2000
                stepSize: 50
                value: Visualiser.peakHoldMs
                valueText: i18nc("@info milliseconds", "%1 ms", Visualiser.peakHoldMs)
                accessibleName: i18nc("@label:slider", "Hold time")
                onMoved: value => Visualiser.peakHoldMs = Math.round(value)
            }

            SliderRow {
                objectName: "visualiserPeakFallSpeedSlider"
                Kirigami.FormData.label: i18nc("@label:slider", "Fall speed:")
                visible: Visualiser.peakHold
                enabled: Visualiser.enabled
                from: 0.2
                to: 3.0
                stepSize: 0.1
                value: Visualiser.peakFallSpeed
                valueText: i18nc("@info multiplier", "%1×", Visualiser.peakFallSpeed.toFixed(1))
                accessibleName: i18nc("@label:slider", "Fall speed")
                onMoved: value => Visualiser.peakFallSpeed = value
            }

            QQC2.ComboBox {
                objectName: "visualiserSymmetryBox"
                Kirigami.FormData.label: i18nc("@label:listbox", "Symmetry:")
                enabled: Visualiser.enabled
                model: [
                    i18nc("@item:inlistbox", "None"),
                    i18nc("@item:inlistbox", "Centre out"),
                    i18nc("@item:inlistbox", "Edges in"),
                    i18nc("@item:inlistbox", "Reversed")
                ]
                currentIndex: Visualiser.symmetry
                onActivated: index => Visualiser.symmetry = index
            }

            QQC2.ComboBox {
                objectName: "visualiserIdleStyleBox"
                Kirigami.FormData.label: i18nc("@label:listbox", "Idle style:")
                enabled: Visualiser.enabled
                model: [
                    i18nc("@item:inlistbox", "Hidden"),
                    i18nc("@item:inlistbox", "Baseline"),
                    i18nc("@item:inlistbox", "Dots")
                ]
                currentIndex: Visualiser.idleStyle
                onActivated: index => Visualiser.idleStyle = index
            }

            QQC2.Switch {
                objectName: "visualiserWaveformSmoothBox"
                Kirigami.FormData.label: i18nc("@label:switch", "Waveform:")
                text: i18nc("@option:check", "Smooth curve")
                enabled: Visualiser.enabled
                checked: Visualiser.waveformSmooth
                onToggled: Visualiser.waveformSmooth = checked
            }

            QQC2.Switch {
                objectName: "visualiserGlowBox"
                Kirigami.FormData.label: i18nc("@label:switch", "Glow:")
                text: i18nc("@option:check", "Soft halo around shapes")
                enabled: Visualiser.enabled
                checked: Visualiser.glow
                onToggled: Visualiser.glow = checked
            }

            SliderRow {
                objectName: "visualiserOpacitySlider"
                Kirigami.FormData.label: i18nc("@label:slider", "Opacity:")
                enabled: Visualiser.enabled
                from: 0.1
                to: 1.0
                stepSize: 0.05
                value: Visualiser.opacity
                valueText: i18nc("@info percent", "%1%", Math.round(Visualiser.opacity * 100))
                accessibleName: i18nc("@label:slider", "Opacity")
                onMoved: value => Visualiser.opacity = value
            }

            // --- Colour ---
            Kirigami.Separator {
                Kirigami.FormData.isSection: true
                Kirigami.FormData.label: i18nc("@title:group", "Colour")
            }

            QQC2.ComboBox {
                objectName: "visualiserColourModeBox"
                Kirigami.FormData.label: i18nc("@label:listbox", "Colour mode:")
                enabled: Visualiser.enabled
                model: [
                    i18nc("@item:inlistbox", "Theme accent"),
                    i18nc("@item:inlistbox", "Custom solid"),
                    i18nc("@item:inlistbox", "Custom gradient"),
                    i18nc("@item:inlistbox", "Album palette"),
                    i18nc("@item:inlistbox", "Spectrum"),
                    i18nc("@item:inlistbox", "Energy reactive")
                ]
                currentIndex: Visualiser.colourMode
                onActivated: index => Visualiser.colourMode = index
            }

            QQC2.ComboBox {
                objectName: "visualiserGradientModeBox"
                Kirigami.FormData.label: i18nc("@label:listbox", "Gradient direction:")
                enabled: Visualiser.enabled
                model: [
                    i18nc("@item:inlistbox", "None"),
                    i18nc("@item:inlistbox", "Vertical"),
                    i18nc("@item:inlistbox", "Per bar"),
                    i18nc("@item:inlistbox", "Horizontal"),
                    i18nc("@item:inlistbox", "Radial")
                ]
                currentIndex: Visualiser.gradientMode
                onActivated: index => Visualiser.gradientMode = index
            }

            ColourButton {
                objectName: "visualiserCustomColourButton"
                Kirigami.FormData.label: i18nc("@label", "Base colour:")
                visible: Visualiser.colourMode === Visualiser.CustomColour || Visualiser.colourMode === Visualiser.CustomGradient
                enabled: Visualiser.enabled
                value: Visualiser.customColour
                dialogTitle: i18nc("@title:dialog", "Base colour of the visualiser")
                onPicked: colour => Visualiser.customColour = colour
            }

            QQC2.Switch {
                objectName: "visualiserThreeStopBox"
                Kirigami.FormData.label: i18nc("@label:switch", "Three-stop gradient:")
                text: i18nc("@option:check", "Include middle colour")
                visible: Visualiser.colourMode === Visualiser.CustomGradient || Visualiser.gradientMode !== Visualiser.NoGradient
                enabled: Visualiser.enabled
                checked: Visualiser.useThreeStop
                onToggled: Visualiser.useThreeStop = checked
            }

            ColourButton {
                objectName: "visualiserMidColourButton"
                Kirigami.FormData.label: i18nc("@label", "Middle colour:")
                visible: Visualiser.useThreeStop && (Visualiser.colourMode === Visualiser.CustomGradient || Visualiser.gradientMode !== Visualiser.NoGradient)
                enabled: Visualiser.enabled
                value: Visualiser.midColour
                dialogTitle: i18nc("@title:dialog", "Middle colour of the visualiser")
                onPicked: colour => Visualiser.midColour = colour
            }

            ColourButton {
                objectName: "visualiserSecondColourButton"
                Kirigami.FormData.label: i18nc("@label", "Second colour:")
                visible: Visualiser.colourMode === Visualiser.CustomGradient || (Visualiser.colourMode === Visualiser.CustomColour && Visualiser.gradientMode !== Visualiser.NoGradient)
                enabled: Visualiser.enabled
                value: Visualiser.secondColour
                dialogTitle: i18nc("@title:dialog", "Second colour of the visualiser")
                onPicked: colour => Visualiser.secondColour = colour
            }

            QQC2.Switch {
                objectName: "visualiserVerticalFadeBox"
                Kirigami.FormData.label: i18nc("@label:switch", "Vertical fade:")
                text: i18nc("@option:check", "Fade towards the base")
                enabled: Visualiser.enabled
                checked: Visualiser.verticalFade
                onToggled: Visualiser.verticalFade = checked
            }

            QQC2.Switch {
                objectName: "visualiserEnforceContrastBox"
                Kirigami.FormData.label: i18nc("@label:switch", "Contrast clamp:")
                text: i18nc("@option:check", "Keep colours readable on the background")
                enabled: Visualiser.enabled
                checked: Visualiser.enforceContrast
                onToggled: Visualiser.enforceContrast = checked
            }

            // --- Audio & Motion ---
            Kirigami.Separator {
                Kirigami.FormData.isSection: true
                Kirigami.FormData.label: i18nc("@title:group", "Audio & Motion")
            }

            SliderRow {
                objectName: "visualiserSensitivitySlider"
                Kirigami.FormData.label: i18nc("@label:slider", "Sensitivity:")
                enabled: Visualiser.enabled
                from: -12.0
                to: 12.0
                stepSize: 0.5
                value: Visualiser.sensitivityDb
                valueText: page.formatSignedDb(Visualiser.sensitivityDb)
                accessibleName: i18nc("@label:slider", "Sensitivity")
                onMoved: value => Visualiser.sensitivityDb = value
            }

            SliderRow {
                objectName: "visualiserTiltSlider"
                Kirigami.FormData.label: i18nc("@label:slider", "Frequency tilt:")
                enabled: Visualiser.enabled
                from: -6.0
                to: 12.0
                stepSize: 0.5
                value: Visualiser.frequencyTiltDb
                valueText: page.formatSignedDb(Visualiser.frequencyTiltDb)
                accessibleName: i18nc("@label:slider", "Frequency tilt")
                onMoved: value => Visualiser.frequencyTiltDb = value
            }

            SliderRow {
                objectName: "visualiserAttackSlider"
                Kirigami.FormData.label: i18nc("@label:slider", "Attack:")
                enabled: Visualiser.enabled
                from: 5
                to: 120
                stepSize: 5
                value: Visualiser.attackMs
                valueText: i18nc("@info milliseconds", "%1 ms", Visualiser.attackMs)
                accessibleName: i18nc("@label:slider", "Attack")
                onMoved: value => Visualiser.attackMs = Math.round(value)
            }

            SliderRow {
                objectName: "visualiserReleaseSlider"
                Kirigami.FormData.label: i18nc("@label:slider", "Release:")
                enabled: Visualiser.enabled
                from: 60
                to: 800
                stepSize: 10
                value: Visualiser.releaseMs
                valueText: i18nc("@info milliseconds", "%1 ms", Visualiser.releaseMs)
                accessibleName: i18nc("@label:slider", "Release")
                onMoved: value => Visualiser.releaseMs = Math.round(value)
            }

            SliderRow {
                objectName: "visualiserSyncOffsetSlider"
                Kirigami.FormData.label: i18nc("@label:slider", "Sync offset:")
                enabled: Visualiser.enabled
                from: 0
                to: 400
                stepSize: 10
                value: Visualiser.syncOffsetMs
                valueText: i18nc("@info milliseconds", "%1 ms", Visualiser.syncOffsetMs)
                accessibleName: i18nc("@label:slider", "Sync offset")
                onMoved: value => Visualiser.syncOffsetMs = Math.round(value)
            }

            QQC2.Switch {
                objectName: "visualiserHighRefreshBox"
                Kirigami.FormData.label: i18nc("@label:switch", "Frame rate:")
                text: i18nc("@option:check", "High refresh rate (60 Hz)")
                enabled: Visualiser.enabled
                checked: Visualiser.highRefresh
                onToggled: Visualiser.highRefresh = checked
            }
        }
    }
}
