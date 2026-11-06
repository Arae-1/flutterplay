// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import local.arae.araeplay.app

/// The buttons Previous, Play or Pause, and Next. They act on the controller of the player. The buttons are off when the
/// queue has nothing to do for them.
RowLayout {
    id: root

    readonly property var controller: Player.controller

    spacing: 0

    QQC2.ToolButton {
        objectName: "previousButton"
        icon.name: "media-skip-backward"
        enabled: root.controller.hasSong
        display: QQC2.AbstractButton.IconOnly
        text: i18nc("@action:button", "Previous")
        QQC2.ToolTip.text: text
        QQC2.ToolTip.visible: hovered
        QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
        onClicked: root.controller.previous()
    }
    QQC2.ToolButton {
        objectName: "playPauseButton"
        icon.name: root.controller.playing ? "media-playback-pause" : "media-playback-start"
        enabled: root.controller.hasSong
        display: QQC2.AbstractButton.IconOnly
        text: root.controller.playing ? i18nc("@action:button", "Pause") : i18nc("@action:button", "Play")
        QQC2.ToolTip.text: text
        QQC2.ToolTip.visible: hovered
        QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
        onClicked: root.controller.togglePlayPause()
    }
    QQC2.ToolButton {
        objectName: "nextButton"
        icon.name: "media-skip-forward"
        enabled: root.controller.hasNext
        display: QQC2.AbstractButton.IconOnly
        text: i18nc("@action:button", "Next")
        QQC2.ToolTip.text: text
        QQC2.ToolTip.visible: hovered
        QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
        onClicked: root.controller.next()
    }
}
