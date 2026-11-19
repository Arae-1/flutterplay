// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami

/// The item of a menu that adds an item to the favorites or takes it away.
QQC2.MenuItem {
    id: root

    /// A Song, Album, or Artist value. The item is invalid before the menu has opened for an item.
    property var item

    readonly property bool isRadio: root.item !== undefined && root.item !== null && root.item.radio === true
    readonly property bool starred: root.item !== undefined && root.item !== null && root.item.starred === true

    enabled: root.item !== undefined && root.item !== null && !isRadio
    text: root.starred ? i18nc("@action:inmenu", "Remove from favorites") : i18nc("@action:inmenu", "Add to favorites")
    onTriggered: Annotations.setStarred(root.item, !root.starred)

    // The icon of a menu item cannot have the colour of the accent, so the item draws its own heart.
    contentItem: RowLayout {
        Item {
            Layout.preferredWidth: Kirigami.Units.smallSpacing
        }
        HeartIcon {
            Layout.alignment: Qt.AlignVCenter
            Layout.preferredWidth: Kirigami.Units.iconSizes.small
            Layout.preferredHeight: Kirigami.Units.iconSizes.small
            starred: root.starred
        }
        QQC2.Label {
            Layout.alignment: Qt.AlignVCenter
            Layout.fillWidth: true
            text: root.text
            font: root.font
            color: root.pressed ? Kirigami.Theme.highlightedTextColor : Kirigami.Theme.textColor
            elide: Text.ElideRight
        }
    }
}
