// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.araeplay.app

/// The list of the songs in the play queue. The side panel shows it.
ListView {
    id: root

    /// The width without the scroll bar. The scroll bar covers the right edge of the view.
    readonly property real contentAreaWidth: width - (QQC2.ScrollBar.vertical.visible ? QQC2.ScrollBar.vertical.width : 0)

    /// A narrow list: the artist is below the title, and the duration is not shown.
    property bool compact: false

    clip: true
    keyNavigationEnabled: true
    activeFocusOnTab: true
    reuseItems: true
    model: Player.queue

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
            enabled: menu.row > 0
            onTriggered: Player.queue.move(menu.row, menu.row - 1)
        }
        QQC2.MenuItem {
            icon.name: "go-down"
            text: i18nc("@action:inmenu", "Move down")
            enabled: menu.row < Player.queue.count - 1
            onTriggered: Player.queue.move(menu.row, menu.row + 1)
        }
        QQC2.MenuItem {
            icon.name: "list-remove"
            text: i18nc("@action:inmenu", "Remove from queue")
            onTriggered: Player.queue.removeAt(menu.row)
        }
    }

    delegate: SongDelegate {
        id: delegate

        required property int index
        required property string title
        required property string artistName
        required property real durationMs
        required property bool isCurrent
        required property bool starred

        width: root.contentAreaWidth
        highlighted: ListView.isCurrentItem && root.activeFocus
        onClicked: root.currentIndex = index
        onActivated: Player.controller.playIndex(index)
        onMenuRequested: {
            root.currentIndex = index;
            menu.openFor(Player.queue.item(index), index);
        }
        Keys.onDeletePressed: Player.queue.removeAt(index)
        Keys.onPressed: event => {
            if (event.modifiers & Qt.AltModifier && event.key === Qt.Key_Up && Player.queue.move(index, index - 1)) {
                root.currentIndex = index - 1;
                event.accepted = true;
            } else if (event.modifiers & Qt.AltModifier && event.key === Qt.Key_Down && Player.queue.move(index, index + 1)) {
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
                    text: delegate.artistName
                    opacity: 0.7
                    elide: Text.ElideRight
                }
            }
            QQC2.Label {
                Layout.fillWidth: true
                Layout.preferredWidth: 2
                visible: !root.compact
                text: delegate.artistName
                opacity: 0.7
                elide: Text.ElideRight
            }
            FavoriteButton {
                item: Player.queue.item(delegate.index)
                starred: delegate.starred
                revealed: delegate.hovered || delegate.highlighted
            }
            QQC2.Label {
                visible: !root.compact
                text: Backend.formatDuration(delegate.durationMs)
                opacity: 0.7
            }
        }
    }

    Kirigami.PlaceholderMessage {
        anchors.centerIn: parent
        width: parent.width - Kirigami.Units.gridUnit * 4
        visible: Player.queue.count === 0
        text: i18nc("@info:placeholder", "The queue is empty")
    }

    QQC2.ScrollBar.vertical: QQC2.ScrollBar {}
}
