// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import local.arae.araeplay.app

/// The heart that marks a song, an album, or an artist as a favorite. A click toggles the mark.
/// The owner gives the item (a Song, Album, or Artist value) and its state. The state changes when the owner sees the new data.
/// The heart is a character of the text and not an icon, because the icon themes have no heart that is full and one that is empty.
QQC2.ToolButton {
    id: root

    /// The item as a value, for example from LibraryModel::item().
    property var item
    property bool starred: false
    /// The heart of an item that is not a favorite shows only on request, for example while the pointer is over the row.
    property bool revealed: true

    /// The text of the action for the tool tip and for screen readers. The button itself shows only the heart.
    readonly property string label: root.starred ? i18nc("@action:button", "Remove from favorites") : i18nc("@action:button", "Add to favorites")

    display: QQC2.AbstractButton.IconOnly
    opacity: root.starred || root.revealed || root.hovered || root.activeFocus ? 1 : 0
    Accessible.name: root.label
    QQC2.ToolTip.text: root.label
    QQC2.ToolTip.visible: hovered
    QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
    onClicked: Annotations.setStarred(root.item, !root.starred)

    contentItem: QQC2.Label {
        horizontalAlignment: Text.AlignHCenter
        verticalAlignment: Text.AlignVCenter
        font.pixelSize: Kirigami.Units.iconSizes.smallMedium
        // U+2665 is the full heart and U+2661 is the empty heart.
        text: root.starred ? "♥" : "♡"
        color: root.starred ? Kirigami.Theme.negativeTextColor : Kirigami.Theme.textColor
        opacity: root.starred ? 1 : 0.6
    }
}
