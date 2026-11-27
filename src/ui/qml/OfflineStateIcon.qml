// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The offline state of a row or a tile: waiting, downloading, ready, or failed. An item that is not stored shows nothing.
Kirigami.Icon {
    id: root

    /// A value of Offline.ItemState.
    property int itemState: Offline.NotPinned
    /// The song, for the reason in the tooltip of a failed song.
    property string songId

    readonly property bool shown: itemState !== Offline.NotPinned
    readonly property string stateText: Offline.stateText(itemState, songId)

    implicitWidth: Kirigami.Units.iconSizes.small
    implicitHeight: implicitWidth
    visible: shown
    source: itemState === Offline.Ready ? "state-ok" : itemState === Offline.Failed ? "state-error" : "state-download"
    opacity: itemState === Offline.Waiting ? 0.5 : 1

    Accessible.role: Accessible.Graphic
    Accessible.name: stateText

    HoverHandler {
        id: hover
    }
    QQC2.ToolTip.text: stateText
    QQC2.ToolTip.visible: hover.hovered && shown
    QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
}
