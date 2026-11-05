// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami

/// A button of the bar that shows a state of the model, for example a mode that is on or off. The button does not
/// keep a state of its own. The owner changes the model when the signal "activated" comes.
QQC2.ToolButton {
    id: root

    /// The state is on.
    property bool active: false

    signal activated

    display: QQC2.AbstractButton.IconOnly
    // The button is not checkable. A click then never ends the binding of "checked" to "active".
    checked: active
    highlighted: active
    icon.color: active ? Kirigami.Theme.highlightColor : Kirigami.Theme.textColor
    Accessible.checkable: true
    Accessible.checked: active
    QQC2.ToolTip.text: text
    QQC2.ToolTip.visible: hovered
    QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
    onClicked: activated()

    // A line under the icon marks a mode that is on, also for a user who cannot see the colour.
    Rectangle {
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.bottom: parent.bottom
        anchors.bottomMargin: Kirigami.Units.smallSpacing / 2
        width: Kirigami.Units.iconSizes.small
        height: 2
        radius: 1
        color: Kirigami.Theme.highlightColor
        visible: root.active
    }
}
