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

    function selectedSongs(): var {
        const indices = selection.selectedIndices();
        const result = [];
        for (let i = 0; i < indices.length; ++i) {
            const s = plays.item(indices[i]);
            if (s) {
                result.push(s);
            }
        }
        return result;
    }

    function selectedSongIds(): var {
        const list = selectedSongs();
        const result = [];
        for (let i = 0; i < list.length; ++i) {
            if (list[i].id) {
                result.push(list[i].id);
            }
        }
        return result;
    }

    function selectedSongNames(): var {
        const list = selectedSongs();
        const result = [];
        for (let i = 0; i < list.length; ++i) {
            result.push(list[i].title ?? "");
        }
        return result;
    }

    function allSelectedStarred(): bool {
        const list = selectedSongs();
        if (list.length === 0) {
            return false;
        }
        for (let i = 0; i < list.length; ++i) {
            if (!list[i].starred) {
                return false;
            }
        }
        return true;
    }

    function allSelectedPinned(): bool {
        const ids = selectedSongIds();
        if (ids.length === 0) {
            return false;
        }
        for (let i = 0; i < ids.length; ++i) {
            if (!Offline.isPinned(Offline.Song, ids[i])) {
                return false;
            }
        }
        return true;
    }

    clip: true
    keyNavigationEnabled: true
    activeFocusOnTab: true
    reuseItems: true
    bottomMargin: selectionBar.visible ? selectionBar.height : 0

    SelectionModel {
        id: selection

        itemCount: root.count
        model: root.model
        idForIndex: i => {
            const s = root.model.item(i);
            return s ? s.id : "";
        }
    }

    Keys.onPressed: event => {
        if ((event.modifiers & Qt.ControlModifier) && event.key === Qt.Key_A) {
            selection.selectAll();
            event.accepted = true;
        }
    }
    Keys.onEscapePressed: event => {
        if (selection.hasSelection) {
            selection.clear();
            event.accepted = true;
        } else {
            event.accepted = false;
        }
    }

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
        highlighted: (ListView.isCurrentItem && root.activeFocus) || (selection.revision >= 0 && selection.isSelected(index))
        // In offline mode a song that is not ready cannot play. The row stays, because the history is the record of the plays.
        opacity: Backend.offlineMode.offline && Offline.revision >= 0 && Offline.songState(id) !== Offline.Ready ? 0.5 : 1
        onClicked: {
            root.currentIndex = index;
            selection.handleClick(index, Qt.application.keyboardModifiers);
        }
        onActivated: root.playRow(index)
        onMenuRequested: {
            root.currentIndex = index;
            if (!selection.isSelected(index)) {
                selection.clear();
            }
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

    NewPlaylistDialog {
        id: batchNewPlaylistDialog
    }

    AddToPlaylistMenu {
        id: batchPlaylistMenu

        songIds: selection.revision >= 0 ? root.selectedSongIds() : []
        onNewPlaylistRequested: batchNewPlaylistDialog.openForIds(root.selectedSongIds(), "")
    }

    SelectionBar {
        id: selectionBar

        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        selection: selection

        QQC2.ToolButton {
            icon.name: Offline.revision >= 0 && selection.revision >= 0 && root.allSelectedPinned() ? "edit-delete" : "download"
            text: Offline.revision >= 0 && selection.revision >= 0 && root.allSelectedPinned() ? i18nc("@action:button", "Unpin") : i18nc("@action:button", "Pin offline")
            display: selectionBar.width > Kirigami.Units.gridUnit * 38 ? QQC2.AbstractButton.TextBesideIcon : QQC2.AbstractButton.IconOnly
            QQC2.ToolTip.text: text
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            onClicked: Offline.setPinnedMany(Offline.Song, root.selectedSongIds(), root.selectedSongNames(), !root.allSelectedPinned())
        }
        QQC2.ToolButton {
            icon.name: selection.revision >= 0 && root.allSelectedStarred() ? "favorite" : "non-starred"
            text: selection.revision >= 0 && root.allSelectedStarred() ? i18nc("@action:button", "Unfavorite") : i18nc("@action:button", "Favorite")
            display: selectionBar.width > Kirigami.Units.gridUnit * 38 ? QQC2.AbstractButton.TextBesideIcon : QQC2.AbstractButton.IconOnly
            enabled: !Backend.offlineMode.offline
            QQC2.ToolTip.text: text
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            onClicked: Annotations.setStarredMany(root.selectedSongs(), !root.allSelectedStarred())
        }
        QQC2.ToolButton {
            icon.name: "list-add"
            text: i18nc("@action:button", "Add to playlist")
            display: selectionBar.width > Kirigami.Units.gridUnit * 38 ? QQC2.AbstractButton.TextBesideIcon : QQC2.AbstractButton.IconOnly
            enabled: !Backend.offlineMode.offline
            QQC2.ToolTip.text: text
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            onClicked: batchPlaylistMenu.popup(this, 0, -batchPlaylistMenu.implicitHeight)
        }
        QQC2.ToolButton {
            icon.name: "media-playlist-append"
            text: i18nc("@action:button", "Add to queue")
            display: selectionBar.width > Kirigami.Units.gridUnit * 38 ? QQC2.AbstractButton.TextBesideIcon : QQC2.AbstractButton.IconOnly
            QQC2.ToolTip.text: text
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            onClicked: Player.addSongsToQueue(root.selectedSongs())
        }
        QQC2.ToolButton {
            icon.name: "media-skip-forward"
            text: i18nc("@action:button", "Play next")
            display: selectionBar.width > Kirigami.Units.gridUnit * 38 ? QQC2.AbstractButton.TextBesideIcon : QQC2.AbstractButton.IconOnly
            QQC2.ToolTip.text: text
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            onClicked: Player.playSongsNext(root.selectedSongs())
        }
        QQC2.ToolButton {
            icon.name: "media-playback-start"
            text: i18nc("@action:button", "Play")
            display: selectionBar.width > Kirigami.Units.gridUnit * 38 ? QQC2.AbstractButton.TextBesideIcon : QQC2.AbstractButton.IconOnly
            QQC2.ToolTip.text: text
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            onClicked: Player.playSongList(root.selectedSongs())
        }
    }
}
