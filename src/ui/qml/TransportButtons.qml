// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The buttons Previous, Play or Pause, Stop, and Next. They act on the controller of the player. The buttons are off when the
/// queue has nothing to do for them.
RowLayout {
    id: root

    readonly property var controller: Player.controller
    /// A member cannot control the playback of a group in which the host controls.
    readonly property bool blocked: !Player.group.canControl
    readonly property string blockedReason: i18nc("@info:tooltip", "Only the host controls this group.")

    /// The Stop button shows in the bar. The mini player has no room for it.
    property bool showStop: true

    spacing: 0

    QQC2.ToolButton {
        objectName: "previousButton"
        icon.name: "media-skip-backward"
        enabled: root.controller.hasSong && !root.blocked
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
        enabled: root.controller.hasSong && !root.blocked
        display: QQC2.AbstractButton.IconOnly
        text: root.controller.playing ? i18nc("@action:button", "Pause") : i18nc("@action:button", "Play")
        QQC2.ToolTip.text: text
        QQC2.ToolTip.visible: hovered
        QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
        onClicked: root.controller.togglePlayPause()
    }
    QQC2.ToolButton {
        objectName: "stopButton"
        visible: root.showStop
        icon.name: "media-playback-stop"
        // Stop ends the playback and goes back to the start of the song. The queue stays.
        enabled: root.controller.hasSong && !root.blocked && (root.controller.playing || root.controller.positionMs > 0)
        display: QQC2.AbstractButton.IconOnly
        text: i18nc("@action:button", "Stop")
        QQC2.ToolTip.text: text
        QQC2.ToolTip.visible: hovered
        QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
        onClicked: root.controller.stop()
    }
    QQC2.ToolButton {
        objectName: "nextButton"
        icon.name: "media-skip-forward"
        enabled: root.controller.hasNext && !root.blocked
        display: QQC2.AbstractButton.IconOnly
        text: i18nc("@action:button", "Next")
        QQC2.ToolTip.text: text
        QQC2.ToolTip.visible: hovered
        QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
        onClicked: root.controller.next()
    }

    // A disabled button gets no pointer events, so the row shows why the buttons are off.
    HoverHandler {
        id: rowHover
    }
    QQC2.ToolTip.text: blockedReason
    QQC2.ToolTip.visible: root.blocked && rowHover.hovered
    QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
}
