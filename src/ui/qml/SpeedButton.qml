// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The button of the bar that opens the popup of the playback speed. The button shows the speed when it is not 1.
/// A group sets the speed, so the button is off while the device is in a group.
Item {
    id: root

    readonly property var controller: Player.controller
    readonly property bool locked: controller.speedLocked
    readonly property bool normal: controller.speed === 1

    /// The speed as text: "1.25x", "1.3x", or "1x".
    function speedText(speed: real): string {
        return i18nc("@item speed factor, %1 is a number like 1.25", "%1x", Number(speed.toFixed(2)));
    }

    // The width is the width of the button with the widest text, so the bar and the popup do not move when the speed changes.
    implicitWidth: sizer.implicitWidth
    implicitHeight: button.implicitHeight

    QQC2.ToolButton {
        id: sizer

        visible: false
        icon.name: button.icon.name
        display: QQC2.AbstractButton.TextBesideIcon
        text: root.speedText(8.88)
    }

    QQC2.ToolButton {
        id: button

        objectName: "speedButton"
        anchors.fill: parent
        enabled: !root.locked
        icon.name: "speedometer"
        display: root.normal ? QQC2.AbstractButton.IconOnly : QQC2.AbstractButton.TextBesideIcon
        text: root.normal ? i18nc("@action:button", "Playback speed") : root.speedText(root.controller.speed)
        down: popup.visible
        Accessible.name: i18nc("@action:button", "Playback speed")
        onClicked: popup.visible ? popup.close() : popup.open()
    }

    HoverHandler {
        id: hover
    }
    QQC2.ToolTip {
        objectName: "speedButtonTip"
        text: root.locked ? i18nc("@info:tooltip", "The speed is fixed while you listen together.") : i18nc("@info:tooltip", "Playback speed")
        visible: hover.hovered && !popup.visible
        delay: Kirigami.Units.toolTipDelay
    }

    QQC2.Popup {
        id: popup

        objectName: "speedPopup"
        // Above the button, because the bar is at the lower edge of the window.
        x: Math.round((root.width - width) / 2)
        y: -height - Kirigami.Units.smallSpacing
        width: Kirigami.Units.gridUnit * 16
        margins: Kirigami.Units.largeSpacing
        padding: Kirigami.Units.largeSpacing
        modal: false
        focus: true
        // A press on the button must not close the popup: the click of the button then opens it again.
        closePolicy: QQC2.Popup.CloseOnEscape | QQC2.Popup.CloseOnPressOutsideParent
        // The group takes the speed while the popup is open.
        onVisibleChanged: if (visible && root.locked) close()

        contentItem: ColumnLayout {
            spacing: Kirigami.Units.smallSpacing

            RowLayout {
                Layout.fillWidth: true

                QQC2.Label {
                    Layout.fillWidth: true
                    text: i18nc("@label", "Speed")
                }
                QQC2.Label {
                    objectName: "speedValue"
                    font.bold: true
                    text: root.speedText(root.controller.speed)
                }
            }

            QQC2.Slider {
                id: slider

                objectName: "speedSlider"
                Layout.fillWidth: true
                from: root.controller.minSpeed
                to: root.controller.maxSpeed
                stepSize: root.controller.speedStep
                snapMode: QQC2.Slider.SnapAlways
                Kirigami.StyleHints.tickMarkStepSize: -1 // The style draws no tick marks. The slider keeps its step.
                // The value comes after the limits, so the position of the handle is right from the start.
                value: root.controller.speed
                // After a drag the handle goes to the speed, also when a snap kept the speed the same.
                onPressedChanged: {
                    if (!pressed) {
                        value = Qt.binding(() => root.controller.speed);
                    }
                }
                // A drag with the pointer snaps a value near 1 to 1, so the normal speed is easy to hit. A key moves by one step.
                // The property "pressed" is also true while a key is down, so the state of the keys tells the two apart.
                property bool keyDown: false
                Keys.onPressed: keyDown = true
                Keys.onReleased: keyDown = false
                onMoved: root.controller.speed = pressed && !keyDown && Math.abs(value - 1) < 2.5 * stepSize ? 1 : value
                QQC2.ToolTip.text: root.speedText(value)
                QQC2.ToolTip.visible: pressed

                // The mark of the normal speed.
                Rectangle {
                    objectName: "speedMark"
                    x: slider.leftPadding + slider.handle.width / 2 + (slider.availableWidth - slider.handle.width) * (1 - slider.from) / (slider.to - slider.from) - width / 2
                    y: slider.topPadding + slider.availableHeight / 2 + Kirigami.Units.gridUnit / 2
                    width: 2
                    height: Kirigami.Units.smallSpacing * 2
                    color: Kirigami.Theme.textColor
                    opacity: 0.6
                }
            }
            RowLayout {
                Layout.fillWidth: true
                Layout.topMargin: Kirigami.Units.smallSpacing

                QQC2.Switch {
                    objectName: "pitchSwitch"
                    Layout.fillWidth: true
                    text: i18nc("@option:check", "Pitch correction")
                    checked: root.controller.pitchCorrection
                    onToggled: root.controller.pitchCorrection = checked
                }
                QQC2.Button {
                    objectName: "speedReset"
                    icon.name: "edit-reset"
                    text: i18nc("@action:button", "Reset")
                    enabled: !root.normal
                    onClicked: root.controller.speed = 1
                }
            }
        }
    }
}
