// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.araeplay.app

/// The audio options of the application: the streaming bit rate and ReplayGain. The settings window can use this item as its audio page.
Kirigami.FormLayout {
    id: form

    readonly property var replayGain: Player.replayGain
    readonly property bool replayGainOn: replayGain.mode !== 0

    function bitRateText(kbps: int): string {
        return kbps === 0 ? i18nc("@item:inlistbox", "Original (no limit)") : i18nc("@item:inlistbox bit rate", "%1 kbps", kbps);
    }

    function formatDb(db: real): string {
        const text = Math.abs(db).toFixed(1);
        return db > 0 ? "+" + text : db < 0 ? "−" + text : text;
    }

    QQC2.ComboBox {
        objectName: "maxStreamBitRateBox"
        Kirigami.FormData.label: i18nc("@label:listbox", "Max. streaming bitrate:")
        model: Player.streamBitRates.map(kbps => form.bitRateText(kbps))
        currentIndex: Player.streamBitRates.indexOf(Player.maxStreamBitRate)
        onActivated: index => Player.maxStreamBitRate = Player.streamBitRates[index]

        QQC2.ToolTip.text: i18nc("@info:tooltip", "Applies to songs that start after the change.")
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
        model: form.replayGain.modes
        textRole: "name"
        // The list has the modes in the order of their numbers, so the index is the mode.
        currentIndex: form.replayGain.mode
        onActivated: index => form.replayGain.mode = index
    }

    RowLayout {
        Kirigami.FormData.label: i18nc("@label:slider", "Preamp:")
        enabled: form.replayGainOn
        spacing: Kirigami.Units.smallSpacing

        QQC2.Slider {
            objectName: "replayGainPreampSlider"
            Layout.preferredWidth: Kirigami.Units.gridUnit * 12
            from: form.replayGain.minPreampDb
            to: form.replayGain.maxPreampDb
            stepSize: 0.5
            snapMode: QQC2.Slider.SnapAlways
            value: form.replayGain.preampDb
            onMoved: form.replayGain.preampDb = value
            Accessible.name: i18nc("@label:slider", "Preamp")
        }
        QQC2.Label {
            Layout.preferredWidth: Kirigami.Units.gridUnit * 4
            text: i18nc("@info gain in decibels", "%1 dB", form.formatDb(form.replayGain.preampDb))
        }
    }

    RowLayout {
        Kirigami.FormData.label: i18nc("@label:slider", "Songs without data:")
        enabled: form.replayGainOn
        spacing: Kirigami.Units.smallSpacing

        QQC2.Slider {
            objectName: "replayGainFallbackSlider"
            Layout.preferredWidth: Kirigami.Units.gridUnit * 12
            from: form.replayGain.minFallbackDb
            to: form.replayGain.maxFallbackDb
            stepSize: 0.5
            snapMode: QQC2.Slider.SnapAlways
            value: form.replayGain.fallbackDb
            onMoved: form.replayGain.fallbackDb = value
            Accessible.name: i18nc("@label:slider", "Gain of songs without ReplayGain data")

            QQC2.ToolTip.text: i18nc("@info:tooltip", "The gain of a song that has no ReplayGain data.")
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
        }
        QQC2.Label {
            Layout.preferredWidth: Kirigami.Units.gridUnit * 4
            text: i18nc("@info gain in decibels", "%1 dB", form.formatDb(form.replayGain.fallbackDb))
        }
    }

    QQC2.CheckBox {
        objectName: "replayGainClippingBox"
        enabled: form.replayGainOn
        text: i18nc("@option:check", "Prevent clipping")
        checked: form.replayGain.preventClipping
        onToggled: form.replayGain.preventClipping = checked

        QQC2.ToolTip.text: i18nc("@info:tooltip", "Lowers the gain of a song so that its loudest peak stays below full scale. A song without a peak value is not made louder.")
        QQC2.ToolTip.visible: hovered
        QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
    }
}
