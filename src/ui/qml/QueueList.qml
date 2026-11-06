// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.araeplay.app

/// The list of the songs in the play queue. The side panel shows it.
ListView {
    id: root

    objectName: "queueList"

    /// The width without the scroll bar. The scroll bar covers the right edge of the view.
    readonly property real contentAreaWidth: width - (QQC2.ScrollBar.vertical.visible ? QQC2.ScrollBar.vertical.width : 0)

    /// A narrow list: the artist is below the title, and the duration is not shown.
    property bool compact: false

    /// In a group the list shows the queue of the group, and every change goes to the group as a command with the id of the item.
    /// The queue of the player is a copy of it, so the commands never write to the queue of the player.
    readonly property bool grouped: Player.group.inGroup
    /// The user can change the queue. A member cannot when the host controls the group.
    readonly property bool canEdit: Player.group.canControl

    /// The item id of a row of the group queue.
    function itemIdAt(row: int): real {
        return Player.group.queue.itemIdAt(row);
    }
    function removeRow(row: int): void {
        if (grouped) {
            Player.group.remove(itemIdAt(row));
        } else {
            Player.queue.removeAt(row);
        }
    }
    /// Move a row one place up or down. Return true when the move was sent or done.
    function moveRow(row: int, offset: int): bool {
        const target = row + offset;
        if (target < 0 || target >= root.count) {
            return false;
        }
        if (!grouped) {
            return Player.queue.move(row, target);
        }
        // The group names the place by the item that the moved item follows (0 is the front).
        const after = offset < 0 ? (target > 0 ? itemIdAt(target - 1) : 0) : itemIdAt(target);
        Player.group.move(itemIdAt(row), after);
        return true;
    }

    clip: true
    keyNavigationEnabled: true
    activeFocusOnTab: true
    reuseItems: true
    model: grouped ? Player.group.queue : Player.queue

    Component.onCompleted: {
        positionViewAtIndex(Math.max(0, Player.queue.currentIndex), ListView.Center);
        currentIndex = Player.queue.currentIndex;
    }

    SongMenu {
        id: menu

        onPlayRequested: Player.controller.playIndex(row)

        QQC2.MenuSeparator {}
        QQC2.MenuItem {
            icon.name: "go-up"
            text: i18nc("@action:inmenu", "Move up")
            enabled: root.canEdit && menu.row > 0
            onTriggered: root.moveRow(menu.row, -1)
        }
        QQC2.MenuItem {
            icon.name: "go-down"
            text: i18nc("@action:inmenu", "Move down")
            enabled: root.canEdit && menu.row < root.count - 1
            onTriggered: root.moveRow(menu.row, 1)
        }
        QQC2.MenuItem {
            icon.name: "list-remove"
            text: i18nc("@action:inmenu", "Remove from queue")
            enabled: root.canEdit
            onTriggered: root.removeRow(menu.row)
        }
    }

    delegate: SongDelegate {
        id: delegate

        required property int index
        required property var model
        required property string title
        required property bool isCurrent
        // The queue of the player has the names of the song record, and the queue of the group has its own names.
        readonly property string artistText: (root.grouped ? model.artist : model.artistName) ?? ""
        readonly property string addedBy: root.grouped ? model.addedBy : ""

        width: root.contentAreaWidth
        highlighted: ListView.isCurrentItem && root.activeFocus
        onClicked: root.currentIndex = index
        onActivated: Player.controller.playIndex(index)
        onMenuRequested: {
            root.currentIndex = index;
            menu.openFor(Player.queue.item(index), index);
        }
        Keys.onDeletePressed: {
            if (root.canEdit) {
                root.removeRow(index);
            }
        }
        Keys.onPressed: event => {
            if (!root.canEdit) {
                return;
            }
            if (event.modifiers & Qt.AltModifier && event.key === Qt.Key_Up && root.moveRow(index, -1)) {
                root.currentIndex = index - 1;
                event.accepted = true;
            } else if (event.modifiers & Qt.AltModifier && event.key === Qt.Key_Down && root.moveRow(index, 1)) {
                root.currentIndex = index + 1;
                event.accepted = true;
            }
        }

        contentItem: RowLayout {
            spacing: Kirigami.Units.largeSpacing

            Item {
                Layout.preferredWidth: Kirigami.Units.gridUnit * 2
                Layout.preferredHeight: Kirigami.Units.iconSizes.small

                Kirigami.Icon {
                    anchors.centerIn: parent
                    width: Kirigami.Units.iconSizes.small
                    height: width
                    visible: delegate.isCurrent
                    source: Player.controller.playing ? "media-playback-start" : "media-playback-pause"
                }
                QQC2.Label {
                    anchors.fill: parent
                    visible: !delegate.isCurrent
                    horizontalAlignment: Text.AlignRight
                    text: delegate.index + 1
                    opacity: 0.7
                }
            }
            ColumnLayout {
                Layout.fillWidth: true
                Layout.preferredWidth: 3
                spacing: 0

                QQC2.Label {
                    Layout.fillWidth: true
                    text: delegate.title
                    font.bold: delegate.isCurrent
                    elide: Text.ElideRight
                }
                QQC2.Label {
                    Layout.fillWidth: true
                    visible: root.compact
                    text: delegate.addedBy.length > 0 ? i18nc("@info:artist and the member who added the song", "%1 · %2", delegate.artistText, delegate.addedBy) : delegate.artistText
                    opacity: 0.7
                    elide: Text.ElideRight
                }
            }
            QQC2.Label {
                Layout.fillWidth: true
                Layout.preferredWidth: 2
                visible: !root.compact
                text: delegate.artistText
                opacity: 0.7
                elide: Text.ElideRight
            }
            QQC2.Label {
                Layout.fillWidth: true
                Layout.preferredWidth: 1
                visible: !root.compact && delegate.addedBy.length > 0
                text: delegate.addedBy
                opacity: 0.7
                elide: Text.ElideRight
            }
            // The group queue has no favorite state and no length. The records of the group are the song id and the texts.
            FavoriteButton {
                visible: !root.grouped
                item: Player.queue.item(delegate.index)
                starred: !root.grouped && delegate.model.starred
                revealed: delegate.hovered || delegate.highlighted
            }
            QQC2.Label {
                visible: !root.compact && !root.grouped
                text: root.grouped ? "" : Backend.formatDuration(delegate.model.durationMs)
                opacity: 0.7
            }
        }
    }

    Kirigami.PlaceholderMessage {
        anchors.centerIn: parent
        width: parent.width - Kirigami.Units.gridUnit * 4
        visible: root.count === 0
        text: i18nc("@info:placeholder", "The queue is empty")
    }

    QQC2.ScrollBar.vertical: QQC2.ScrollBar {}
}
