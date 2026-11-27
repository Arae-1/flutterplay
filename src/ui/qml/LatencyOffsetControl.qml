// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The offset of the audio device of this device, in milliseconds. A member plays its audio earlier or later by this time.
QQC2.SpinBox {
    id: root

    objectName: "latencyOffsetSpinBox"
    editable: true
    from: Player.group.minLatencyOffsetMs
    to: Player.group.maxLatencyOffsetMs
    stepSize: 10
    textFromValue: value => i18nc("@label audio offset in milliseconds", "%1 ms", value)
    valueFromText: text => {
        const value = parseInt(text);
        return isNaN(value) ? Player.group.latencyOffsetMs : value;
    }
    onValueModified: Player.group.latencyOffsetMs = value

    // A change by the user ends a plain binding of "value".
    Binding {
        target: root
        property: "value"
        value: Player.group.latencyOffsetMs
    }

    QQC2.ToolTip.text: i18nc("@info:tooltip", "Moves the audio of this device earlier or later. Use it when the output has a delay, for example a Bluetooth speaker.")
    QQC2.ToolTip.visible: hovered
    QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
}
