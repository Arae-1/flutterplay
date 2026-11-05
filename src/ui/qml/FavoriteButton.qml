// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import local.arae.araeplay.app

/// The heart that marks a song, an album, or an artist as a favorite. A click toggles the mark.
/// The owner gives the item (a Song, Album, or Artist value) and its state. The state changes when the owner sees the new data.
/// The two hearts are icons of the application, because the icon themes have no pair of a full and an empty heart.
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

    contentItem: Kirigami.Icon {
        implicitWidth: Kirigami.Units.iconSizes.smallMedium
        implicitHeight: Kirigami.Units.iconSizes.smallMedium
        source: root.starred ? "qrc:/icons/araeplay-favorite.svg" : "qrc:/icons/araeplay-unfavorite-symbolic.svg"
        // The full heart has its own colour. The empty heart takes the colour of the text.
        isMask: !root.starred
        color: Kirigami.Theme.textColor
    }
}
