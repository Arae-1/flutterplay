// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.araeplay.app

/// The songs that play now and next.
Kirigami.Page {
    id: root

    title: i18nc("@title", "Queue")
    padding: 0

    actions: [
        Kirigami.Action {
            id: shuffleAction

            icon.name: "media-playlist-shuffle"
            text: i18nc("@action:button", "Shuffle")
            checkable: true
            onTriggered: Player.queue.shuffle = checked
        },
        Kirigami.Action {
            id: repeatAction

            // The repeat mode of the queue: 0 off, 1 all, 2 one song.
            icon.name: Player.queue.repeat === 2 ? "media-playlist-repeat-song" : "media-playlist-repeat"
            text: Player.queue.repeat === 0 ? i18nc("@action:button", "Repeat") : Player.queue.repeat === 1 ? i18nc("@action:button", "Repeat all") : i18nc("@action:button", "Repeat one")
            checkable: true
            onTriggered: Player.queue.repeat = (Player.queue.repeat + 1) % 3
        },
        Kirigami.Action {
            icon.name: "edit-clear-list"
            text: i18nc("@action:button", "Clear queue")
            enabled: Player.queue.count > 0
            onTriggered: Player.queue.clear()
        }
    ]

    // A click toggles "checked" and ends its binding. These bindings keep the buttons in step with the queue.
    Binding {
        target: shuffleAction
        property: "checked"
        value: Player.queue.shuffle
    }
    Binding {
        target: repeatAction
        property: "checked"
        value: Player.queue.repeat !== 0
    }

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
                    opacity: 0.7
                    elide: Text.ElideRight
                }
                QQC2.Label {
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
}
