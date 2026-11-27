// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The settings of the visualiser. The visualiser is off by default.
SettingsPage {
    title: i18nc("@title", "Visualiser")

    onResetConfirmed: Visualiser.resetToDefaults()

    Kirigami.FormLayout {
        QQC2.Switch {
            objectName: "visualiserEnabledBox"
            Kirigami.FormData.label: i18nc("@label:switch", "Visualiser:")
            text: i18nc("@option:check", "Show in the player bar")
            checked: Visualiser.enabled
            onToggled: Visualiser.enabled = checked
        }

        QQC2.ComboBox {
            objectName: "visualiserStyleBox"
            Kirigami.FormData.label: i18nc("@label:listbox", "Style:")
            enabled: Visualiser.enabled
            model: Visualiser.styleNames
            currentIndex: Visualiser.style
            onActivated: index => Visualiser.style = index
        }

        QQC2.ComboBox {
            objectName: "visualiserColourModeBox"
            Kirigami.FormData.label: i18nc("@label:listbox", "Colour:")
            enabled: Visualiser.enabled
            model: [i18nc("@item:inlistbox", "Theme accent"), i18nc("@item:inlistbox", "Custom")]
            currentIndex: Visualiser.colourMode
            onActivated: index => Visualiser.colourMode = index
        }

        ColourButton {
            objectName: "visualiserCustomColourButton"
            Kirigami.FormData.label: Visualiser.gradient ? i18nc("@label", "Base:") : i18nc("@label", "Custom colour:")
            visible: Visualiser.colourMode === 1
            enabled: Visualiser.enabled
            value: Visualiser.customColour
            dialogTitle: i18nc("@title:dialog", "Colour of the visualiser")
            onPicked: colour => Visualiser.customColour = colour
        }

        QQC2.Switch {
            objectName: "visualiserGradientBox"
            Kirigami.FormData.label: i18nc("@label:switch", "Gradient:")
            text: i18nc("@option:check", "Second colour at the tips")
            visible: Visualiser.colourMode === 1
            enabled: Visualiser.enabled
            checked: Visualiser.gradient
            onToggled: Visualiser.gradient = checked
        }

        ColourButton {
            objectName: "visualiserSecondColourButton"
            Kirigami.FormData.label: i18nc("@label", "Tip:")
            visible: Visualiser.colourMode === 1 && Visualiser.gradient
            enabled: Visualiser.enabled
            value: Visualiser.secondColour
            dialogTitle: i18nc("@title:dialog", "Tip colour of the visualiser")
            onPicked: colour => Visualiser.secondColour = colour
        }
    }
}
