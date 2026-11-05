// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import Aero
import local.arae.araeplay.app

/// The songs that play now and next.
AppPage {
    id: root

    title: i18nc("@title", "Queue")
    refreshable: false

    barContent: [
        QQC2.ToolButton {
            icon.name: "media-playlist-shuffle"
            checked: Player.queue.shuffle
            display: QQC2.AbstractButton.IconOnly
            text: i18nc("@action:button", "Shuffle")
            QQC2.ToolTip.text: text
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: 500
            onClicked: Player.queue.shuffle = !Player.queue.shuffle
        },
        QQC2.ToolButton {
            // The repeat mode of the queue: 0 off, 1 all, 2 one song.
            icon.name: Player.queue.repeat === 2 ? "media-playlist-repeat-song" : "media-playlist-repeat"
            checked: Player.queue.repeat !== 0
            display: QQC2.AbstractButton.IconOnly
            text: Player.queue.repeat === 0 ? i18nc("@action:button", "Repeat") : Player.queue.repeat === 1 ? i18nc("@action:button", "Repeat all") : i18nc("@action:button", "Repeat one")
            QQC2.ToolTip.text: text
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: 500
            onClicked: Player.queue.repeat = (Player.queue.repeat + 1) % 3
        },
        QQC2.ToolButton {
            icon.name: "edit-clear-list"
            enabled: Player.queue.count > 0
            display: QQC2.AbstractButton.IconOnly
            text: i18nc("@action:button", "Clear queue")
            QQC2.ToolTip.text: text
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: 500
            onClicked: Player.queue.clear()
        }
    ]

    ListView {
        id: list

        /// The width without the scroll bar. The scroll bar covers the right edge of the view.
        readonly property real contentAreaWidth: width - (QQC2.ScrollBar.vertical.visible ? QQC2.ScrollBar.vertical.width : 0)

        anchors.fill: parent
        clip: true
        keyNavigationEnabled: true
        activeFocusOnTab: true
        reuseItems: true
        model: Player.queue

        Component.onCompleted: {
            positionViewAtIndex(Math.max(0, Player.queue.currentIndex), ListView.Center);
            currentIndex = Player.queue.currentIndex;
        }

        QQC2.Menu {
            id: menu

            property int row: -1

            QQC2.MenuItem {
                icon.name: "media-playback-start"
                text: i18nc("@action:inmenu", "Play")
                onTriggered: Player.controller.playIndex(menu.row)
            }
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

        delegate: QQC2.ItemDelegate {
            id: delegate

            required property int index
            required property string title
            required property string artistName
            required property real durationMs
            required property bool isCurrent

            width: list.contentAreaWidth
            highlighted: ListView.isCurrentItem && list.activeFocus
            onClicked: list.currentIndex = index
            onDoubleClicked: Player.controller.playIndex(index)
            Keys.onReturnPressed: Player.controller.playIndex(index)
            Keys.onEnterPressed: Player.controller.playIndex(index)
            Keys.onDeletePressed: Player.queue.removeAt(index)
            Keys.onMenuPressed: {
                menu.row = index;
                menu.popup();
            }
            Keys.onPressed: event => {
                if (event.modifiers & Qt.AltModifier && event.key === Qt.Key_Up && Player.queue.move(index, index - 1)) {
                    list.currentIndex = index - 1;
                    event.accepted = true;
                } else if (event.modifiers & Qt.AltModifier && event.key === Qt.Key_Down && Player.queue.move(index, index + 1)) {
                    list.currentIndex = index + 1;
                    event.accepted = true;
                }
            }

            TapHandler {
                acceptedButtons: Qt.RightButton
                onTapped: {
                    list.currentIndex = delegate.index;
                    menu.row = delegate.index;
                    menu.popup();
                }
            }

            contentItem: RowLayout {
                spacing: Theme.spacingLarge

                Item {
                    Layout.preferredWidth: 36
                    Layout.preferredHeight: Theme.iconSmall

                    Glyph {
                        anchors.centerIn: parent
                        visible: delegate.isCurrent
                        name: Player.controller.playing ? "media-playback-start" : "media-playback-pause"
                    }
                    QQC2.Label {
                        anchors.fill: parent
                        visible: !delegate.isCurrent
                        horizontalAlignment: Text.AlignRight
                        text: delegate.index + 1
                        color: Theme.textMuted
                    }
                }
                QQC2.Label {
                    Layout.fillWidth: true
                    Layout.preferredWidth: 3
                    text: delegate.title
                    font.bold: delegate.isCurrent
                    elide: Text.ElideRight
                }
                QQC2.Label {
                    Layout.fillWidth: true
                    Layout.preferredWidth: 2
                    text: delegate.artistName
                    color: Theme.textMuted
                    elide: Text.ElideRight
                }
                QQC2.Label {
                    text: Backend.formatDuration(delegate.durationMs)
                    color: Theme.textMuted
                }
            }
        }

        Placeholder {
            anchors.centerIn: parent
            width: parent.width - Theme.sidebarWidth
            visible: Player.queue.count === 0
            text: i18nc("@info:placeholder", "The queue is empty")
        }

        QQC2.ScrollBar.vertical: QQC2.ScrollBar {}
    }
}
