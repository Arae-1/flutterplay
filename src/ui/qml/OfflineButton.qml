// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The button of the top bar that opens the popup of the downloads. It shows when a pin exists or when the cache is active.
QQC2.ToolButton {
    id: root

    readonly property string tooltipText: {
        if (Offline.problem !== Offline.NoProblem) {
            return Offline.problemText;
        }
        if (Offline.downloading) {
            return i18nc("@info:tooltip", "Downloading %1 of %2", Math.min(Offline.batchDone + 1, Offline.batchTotal), Offline.batchTotal);
        }
        if (Offline.paused && Offline.waitingCount > 0) {
            return i18nc("@info:tooltip", "Downloads are paused");
        }
        if (Offline.failedCount > 0) {
            return i18ncp("@info:tooltip", "%1 download failed", "%1 downloads failed", Offline.failedCount);
        }
        return i18nc("@info:tooltip", "Downloads");
    }

    objectName: "offlineButton"
    visible: Offline.buttonVisible
    icon.name: "download"
    display: QQC2.AbstractButton.IconOnly
    text: i18nc("@action:button", "Downloads")
    // A click does not end this binding, because the button is not checkable.
    down: popup.visible
    onClicked: popup.visible ? popup.close() : popup.open()

    QQC2.ToolTip.text: tooltipText
    QQC2.ToolTip.visible: hovered && !popup.visible
    QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay

    // A thin bar at the lower edge while downloads run. The progress bar of the style has an inset above and below it, so it
    // does not draw at this height. Two rectangles draw the bar.
    Rectangle {
        id: bar

        objectName: "offlineButtonProgress"
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        anchors.margins: Kirigami.Units.smallSpacing
        height: Math.round(Kirigami.Units.smallSpacing / 2)
        visible: Offline.downloading
        color: Qt.alpha(Kirigami.Theme.textColor, 0.2)

        Rectangle {
            height: parent.height
            width: parent.width * Math.max(0, Offline.progress)
            color: Kirigami.Theme.highlightColor
        }
    }

    // A mark for a failure or a problem.
    Kirigami.Icon {
        objectName: "offlineButtonError"
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.margins: Kirigami.Units.smallSpacing / 2
        width: Kirigami.Units.iconSizes.small / 2
        height: width
        visible: Offline.failedCount > 0 || Offline.problem !== Offline.NoProblem
        source: "state-error"
    }

    OfflinePopup {
        id: popup

        objectName: "offlinePopup"
    }
}
