// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The plays of the user, one row for each play (see PlayHistoryModel). In the order of the time the rows are in groups, one for each day.
ListView {
    id: root

    objectName: "historyList"

    /// The width without the scroll bar. The scroll bar covers the right edge of the view.
    readonly property real contentAreaWidth: width - (QQC2.ScrollBar.vertical.visible ? QQC2.ScrollBar.vertical.width : 0)
    /// The sort order. An empty field gives the default order: the newest play first.
    property sortSpec sort
    readonly property PlayHistoryModel history: plays

    /// Play the songs of the list from a row. The queue gets the songs in the order of the rows.
    function playRow(row: int): void {
        Player.playSongList(plays.songs(), row);
    }

    clip: true
    keyNavigationEnabled: true
    activeFocusOnTab: true
    reuseItems: true

    model: PlayHistoryModel {
        id: plays

        session: Backend
        sort: root.sort
    }

    // The rows are in groups of one day only in the order of the time. Another order has no groups.
    section.property: plays.grouped ? "dayKey" : ""
    section.criteria: ViewSection.FullString
    section.delegate: Kirigami.ListSectionHeader {
        required property string section

        width: root.contentAreaWidth
        text: plays.dayLabel(section)
    }

    SongMenu {
        id: menu

        onPlayRequested: root.playRow(row)
    }

    delegate: SongDelegate {
        id: delegate

        required property int index
        required property string id
        required property string title
        required property string artistId
        required property string artistName
        required property string albumId
        required property string albumName
        required property real durationMs
        required property bool starred
        required property real playedAt

        /// The song of this row is the current song of the queue.
        readonly property bool isCurrentSong: Player.controller.hasSong && Player.controller.currentSong.id === id

        width: root.contentAreaWidth
        highlighted: ListView.isCurrentItem && root.activeFocus
        // In offline mode a song that is not ready cannot play. The row stays, because the history is the record of the plays.
        opacity: Backend.offlineMode.offline && Offline.revision >= 0 && Offline.songState(id) !== Offline.Ready ? 0.5 : 1
        onClicked: root.currentIndex = index
        onActivated: root.playRow(index)
        onMenuRequested: {
            root.currentIndex = index;
            menu.openFor(plays.item(index), index);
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
                    visible: delegate.isCurrentSong
                    source: "media-playback-start"
                }
            }
            // The time of the play. Under a day heading the time is enough. Another order has no headings, so the row shows the date too.
            QQC2.Label {
                objectName: "historyTime"
                Layout.preferredWidth: plays.grouped ? Kirigami.Units.gridUnit * 3.5 : Kirigami.Units.gridUnit * 9
                text: plays.grouped ? Qt.formatTime(new Date(delegate.playedAt), Locale.ShortFormat) : Qt.formatDateTime(new Date(delegate.playedAt), Locale.ShortFormat)
                opacity: 0.7
            }
            NameLink {
                objectName: "songTitleLink"
                Layout.fillWidth: true
                Layout.preferredWidth: 3
                text: delegate.title
                albumId: delegate.albumId
                songId: delegate.id
                pageTitle: delegate.albumName
            }
            NameLine {
                objectName: "songSourceLine"
                Layout.fillWidth: true
                Layout.preferredWidth: 2
                artistId: delegate.artistId
                artistName: delegate.artistName
                secondText: delegate.albumName
                albumId: delegate.albumId
                opacity: 0.7
            }
            FavoriteButton {
                item: plays.item(delegate.index)
                starred: delegate.starred
                revealed: delegate.hovered || delegate.highlighted
            }
            QQC2.Label {
                text: Backend.formatDuration(delegate.durationMs)
                opacity: 0.7
            }
        }
    }

    Kirigami.PlaceholderMessage {
        objectName: "historyPlaceholder"
        anchors.centerIn: parent
        width: parent.width - Kirigami.Units.gridUnit * 4
        visible: plays.loaded && plays.count === 0
        text: i18nc("@info:placeholder", "No plays")
    }

    QQC2.ScrollBar.vertical: QQC2.ScrollBar {}
}
