// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

SettingsPage {
    id: page

    readonly property var replayGain: Player.replayGain
    readonly property bool replayGainOn: replayGain.mode !== 0

    function bitRateText(kbps: int): string {
        return kbps === 0 ? i18nc("@item:inlistbox", "Original (no limit)") : i18nc("@item:inlistbox bit rate", "%1 kbps", kbps);
    }

    function formatDb(db: real): string {
        const text = Math.abs(db).toFixed(1);
        return db > 0 ? "+" + text : db < 0 ? "−" + text : text;
    }

    title: i18nc("@title", "Audio")

    onResetConfirmed: AppSettings.resetAudio()

    Kirigami.FormLayout {
        QQC2.ComboBox {
            objectName: "maxStreamBitRateBox"
            Kirigami.FormData.label: i18nc("@label:listbox", "Max. streaming bitrate:")
            model: Player.streamBitRates.map(kbps => page.bitRateText(kbps))
            currentIndex: Player.streamBitRates.indexOf(Player.maxStreamBitRate)
            onActivated: index => Player.maxStreamBitRate = Player.streamBitRates[index]

            QQC2.ToolTip.text: i18nc("@info:tooltip", "Applies to songs that start after the change.")
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
        }

        QQC2.SpinBox {
            id: crossfadeBox

            objectName: "crossfadeSpinBox"
            Kirigami.FormData.label: i18nc("@label:spinbox", "Crossfade:")
            from: 0
            to: Player.maxCrossfadeSeconds
            editable: true
            textFromValue: (value, locale) => value === 0
                ? i18nc("@label crossfade off", "Off")
                : i18ncp("@label crossfade length", "%1 second", "%1 seconds", value)
            valueFromText: (text, locale) => {
                const trimmed = text.trim();
                if (trimmed.toLowerCase() === i18nc("@label crossfade off", "Off").toLowerCase()) {
                    return 0;
                }
                const parsed = parseInt(trimmed);
                return isNaN(parsed) ? crossfadeBox.value : Math.min(Math.max(parsed, crossfadeBox.from), crossfadeBox.to);
            }
            onValueModified: Player.crossfadeSeconds = value

            Binding {
                target: crossfadeBox
                property: "value"
                value: Player.crossfadeSeconds
            }

            QQC2.ToolTip.text: i18nc("@info:tooltip", "Fades the end of one song into the start of the next song. Does not run in a group.")
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
        }

        Kirigami.Heading {
            Kirigami.FormData.isSection: true
            level: 3
            text: i18nc("@title:group", "ReplayGain")
        }

        QQC2.ComboBox {
            id: modeBox

            objectName: "replayGainModeBox"
            Kirigami.FormData.label: i18nc("@label:listbox", "Mode:")
            model: page.replayGain.modes
            textRole: "name"
            // The list has the modes in the order of their numbers, so the index is the mode.
            currentIndex: page.replayGain.mode
            onActivated: index => page.replayGain.mode = index
        }

        RowLayout {
            Kirigami.FormData.label: i18nc("@label:slider", "Preamp:")
            enabled: page.replayGainOn
            spacing: Kirigami.Units.smallSpacing

            QQC2.Slider {
                objectName: "replayGainPreampSlider"
                Layout.preferredWidth: Kirigami.Units.gridUnit * 12
                from: page.replayGain.minPreampDb
                to: page.replayGain.maxPreampDb
                stepSize: 0.5
                Kirigami.StyleHints.tickMarkStepSize: -1 // The style draws no tick marks. The slider keeps its step.
                snapMode: QQC2.Slider.SnapAlways
                value: page.replayGain.preampDb
                onMoved: page.replayGain.preampDb = value
                Accessible.name: i18nc("@label:slider", "Preamp")
            }
            QQC2.Label {
                Layout.preferredWidth: Kirigami.Units.gridUnit * 4
                text: i18nc("@info gain in decibels", "%1 dB", page.formatDb(page.replayGain.preampDb))
            }
        }

        RowLayout {
            Kirigami.FormData.label: i18nc("@label:slider", "Songs without data:")
            enabled: page.replayGainOn
            spacing: Kirigami.Units.smallSpacing

            QQC2.Slider {
                objectName: "replayGainFallbackSlider"
                Layout.preferredWidth: Kirigami.Units.gridUnit * 12
                from: page.replayGain.minFallbackDb
                to: page.replayGain.maxFallbackDb
                stepSize: 0.5
                Kirigami.StyleHints.tickMarkStepSize: -1 // The style draws no tick marks. The slider keeps its step.
                snapMode: QQC2.Slider.SnapAlways
                value: page.replayGain.fallbackDb
                onMoved: page.replayGain.fallbackDb = value
                Accessible.name: i18nc("@label:slider", "Gain of songs without ReplayGain data")

                QQC2.ToolTip.text: i18nc("@info:tooltip", "The gain of a song that has no ReplayGain data.")
                QQC2.ToolTip.visible: hovered
                QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            }
            QQC2.Label {
                Layout.preferredWidth: Kirigami.Units.gridUnit * 4
                text: i18nc("@info gain in decibels", "%1 dB", page.formatDb(page.replayGain.fallbackDb))
            }
        }

        QQC2.CheckBox {
            objectName: "replayGainClippingBox"
            enabled: page.replayGainOn
            text: i18nc("@option:check", "Prevent clipping")
            checked: page.replayGain.preventClipping
            onToggled: page.replayGain.preventClipping = checked

            QQC2.ToolTip.text: i18nc("@info:tooltip", "Lowers the gain of a song so that its loudest peak stays below full scale. A song without a peak value is not made louder.")
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
        }
    }
}
