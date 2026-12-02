// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The list of the songs in the play queue. The side panel shows it.
ListView {
    id: root

    objectName: "queueList"

    /// The width without the scroll bar. The scroll bar covers the right edge of the view.
    readonly property real contentAreaWidth: width - (QQC2.ScrollBar.vertical.visible ? QQC2.ScrollBar.vertical.width : 0)

    /// A narrow list: the artist is below the title, and the member who added the song is not a column.
    property bool compact: false

    /// The rows show the clock time at which each song starts, and not the length of the song.
    readonly property bool clockTimes: AppSettings.queueClockTimes
    /// The side of the cover of a row.
    readonly property real coverSize: Kirigami.Units.gridUnit * 2.5
    /// The covers need room. A list that is narrower than this has no covers, so the titles keep their room.
    readonly property bool showCovers: contentAreaWidth >= Kirigami.Units.gridUnit * 14

    /// The width of the column of the times. It comes from the widest text of the formats, so it never depends on the text of a row.
    /// The row and the footer change their text while a song plays, and a width that follows a text would move the whole layout.
    TextMetrics {
        id: timeMetrics

        font: Kirigami.Theme.defaultFont
        text: Player.schedule.widestText
    }
    readonly property real timeColumnWidth: Math.ceil(timeMetrics.advanceWidth) + Kirigami.Units.smallSpacing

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
    function removeSelectedRows(): void {
        const indices = selection.selectedIndices();
        if (indices.length === 0) {
            return;
        }
        if (grouped) {
            for (let i = indices.length - 1; i >= 0; --i) {
                Player.group.remove(itemIdAt(indices[i]));
            }
        } else {
            Player.queue.removeIndices(indices);
        }
        selection.clear();
    }
    function selectedSongs(): var {
        const indices = selection.selectedIndices();
        const result = [];
        for (let i = 0; i < indices.length; ++i) {
            const s = Player.queue.item(indices[i]);
            if (s) {
                result.push(s);
            }
        }
        return result;
    }
    function selectedNonRadioSongs(): var {
        const list = selectedSongs();
        const result = [];
        for (let i = 0; i < list.length; ++i) {
            if (list[i].radio !== true) {
                result.push(list[i]);
            }
        }
        return result;
    }
    function selectedSongIds(): var {
        const list = selectedNonRadioSongs();
        const result = [];
        for (let i = 0; i < list.length; ++i) {
            if (list[i].id) {
                result.push(list[i].id);
            }
        }
        return result;
    }
    function allSelectedStarred(): bool {
        const list = selectedNonRadioSongs();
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
    bottomMargin: selectionBar.visible ? selectionBar.height : 0
    model: grouped ? Player.group.queue : Player.queue

    SelectionModel {
        id: selection

        itemCount: root.count
        model: root.model
        idForIndex: i => {
            if (root.grouped) {
                return String(root.itemIdAt(i));
            }
            const s = Player.queue.item(i);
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
    Keys.onDeletePressed: event => {
        if (root.canEdit && selection.hasSelection) {
            root.removeSelectedRows();
            event.accepted = true;
        }
    }

    Component.onCompleted: {
        positionViewAtIndex(Math.max(0, Player.queue.currentIndex), ListView.Center);
        currentIndex = Player.queue.currentIndex;
    }

    SongMenu {
        id: menu

        offlineItemVisible: !root.grouped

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
        // The song of the same row in the queue of the player. In a group it holds the data from the library: the artist id and the star.
        // The signals of the queue of the player make the properties read it again.
        property bool songKnown: false
        property bool groupStarred: false
        // The ids for the links. A group song that the own library does not have has no ids, so its names are plain text.
        property string linkArtistId
        property string linkAlbumId
        property string linkSongId
        property string linkAlbumName
        function readSong(): void {
            const song = Player.queue.item(index);
            const group = root.grouped ? song : null;
            songKnown = group ? group.artistId.length > 0 || group.albumId.length > 0 : false;
            groupStarred = group ? group.starred : false;
            linkArtistId = song ? song.artistId : "";
            linkAlbumId = song ? song.albumId : "";
            linkSongId = song ? song.id : "";
            linkAlbumName = song ? song.albumName : "";
        }
        onIndexChanged: readSong()
        Component.onCompleted: readSong()
        Connections {
            target: Player.queue
            enabled: root.grouped

            function onDataChanged(): void {
                delegate.readSong();
            }
            function onContentChanged(): void {
                delegate.readSong();
            }
        }
        Connections {
            target: root
            function onGroupedChanged(): void {
                delegate.readSong();
            }
        }
        // The rows of the list and the rows of the queue of the player are the same rows, in a group too.
        // The group queue has the texts and the length only. The songs of the player have the cover.
        readonly property string coverArtKey: {
            Player.schedule.contentRevision;
            const song = Player.queue.item(index);
            return song ? song.coverArtKey : "";
        }
        readonly property string timeText: {
            if (root.clockTimes) {
                Player.schedule.revision;
                return Player.schedule.startText(index);
            }
            Player.schedule.contentRevision;
            return Player.schedule.lengthText(index);
        }
        readonly property string otherTimeText: {
            if (!timeHover.hovered) {
                return "";
            }
            if (root.clockTimes) {
                Player.schedule.contentRevision;
                return Player.schedule.lengthText(index);
            }
            Player.schedule.revision;
            return Player.schedule.startText(index);
        }

        width: root.contentAreaWidth
        highlighted: (ListView.isCurrentItem && root.activeFocus) || (selection.revision >= 0 && selection.isSelected(index))
        onClicked: {
            root.currentIndex = index;
            selection.handleClick(index, Qt.application.keyboardModifiers);
        }
        onActivated: Player.controller.playIndex(index)
        onMenuRequested: {
            root.currentIndex = index;
            if (!selection.isSelected(index)) {
                selection.clear();
            }
            menu.openFor(Player.queue.item(index), index);
        }
        Keys.onDeletePressed: event => {
            if (root.canEdit && selection.hasSelection) {
                root.removeSelectedRows();
                event.accepted = true;
            } else if (root.canEdit) {
                root.removeRow(index);
                event.accepted = true;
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
            // In offline mode a song that is not ready cannot play. A group is never offline.
            opacity: !root.grouped && Backend.offlineMode.offline && Offline.revision >= 0 && Offline.songState(delegate.model.id) !== Offline.Ready ? 0.5 : 1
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
            CoverArt {
                Layout.preferredWidth: root.coverSize
                Layout.preferredHeight: root.coverSize
                visible: root.showCovers
                // The cover is not loaded while it is not shown.
                coverArtId: root.showCovers ? delegate.coverArtKey : ""
            }
            ColumnLayout {
                Layout.fillWidth: true
                Layout.preferredWidth: 3
                spacing: 0

                NameLink {
                    objectName: "queueTitleLink"
                    Layout.fillWidth: true
                    text: delegate.title
                    albumId: delegate.linkAlbumId
                    songId: delegate.linkSongId
                    pageTitle: delegate.linkAlbumName
                    font.bold: delegate.isCurrent
                }
                // The member who added the song follows the artist in a narrow list.
                NameLine {
                    objectName: "queueArtistLink"
                    Layout.fillWidth: true
                    visible: root.compact
                    artistName: delegate.artistText
                    artistId: delegate.linkArtistId
                    secondText: delegate.addedBy
                    separator: i18nc("@info:separator between the artist and the member who added the song", " · ")
                    opacity: 0.7
                }
            }
            NameLine {
                objectName: "queueArtistLink"
                Layout.fillWidth: true
                Layout.preferredWidth: 2
                visible: !root.compact
                artistName: delegate.artistText
                artistId: delegate.linkArtistId
                opacity: 0.7
            }
            QQC2.Label {
                Layout.fillWidth: true
                Layout.preferredWidth: 1
                visible: !root.compact && delegate.addedBy.length > 0
                text: delegate.addedBy
                opacity: 0.7
                elide: Text.ElideRight
            }
            // The group queue model has the texts and the length only. The rows of the queue of the player are the same rows, and each
            // device fills their data (the star) from its own library. The heart is not there while a row has no such data.
            FavoriteButton {
                objectName: "queueFavoriteButton"
                visible: (!root.grouped || delegate.songKnown) && delegate.model.radio !== true
                enabled: delegate.model.radio !== true
                item: Player.queue.item(delegate.index)
                starred: root.grouped ? delegate.groupStarred : delegate.model.starred
                revealed: delegate.hovered || delegate.highlighted
            }
            QQC2.Label {
                objectName: "queueTime"
                Layout.preferredWidth: root.timeColumnWidth
                Layout.minimumWidth: root.timeColumnWidth
                Layout.maximumWidth: root.timeColumnWidth
                horizontalAlignment: Text.AlignRight
                text: delegate.timeText
                font.features: {
                    "tnum": 1
                }
                opacity: 0.7

                HoverHandler {
                    id: timeHover
                }
                QQC2.ToolTip.visible: timeHover.hovered && delegate.otherTimeText.length > 0
                QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                QQC2.ToolTip.text: root.clockTimes ? i18nc("@info:tooltip length of a song", "Length: %1", delegate.otherTimeText) : i18nc("@info:tooltip clock time at which the song starts", "Starts at: %1", delegate.otherTimeText)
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
            visible: root.canEdit
            icon.name: "list-remove"
            text: i18nc("@action:button", "Remove")
            display: QQC2.AbstractButton.IconOnly
            QQC2.ToolTip.text: i18nc("@info:tooltip", "Remove selected songs from queue")
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            onClicked: root.removeSelectedRows()
        }
        QQC2.ToolButton {
            icon.name: selection.revision >= 0 && root.allSelectedStarred() ? "favorite" : "non-starred"
            text: selection.revision >= 0 && root.allSelectedStarred() ? i18nc("@action:button", "Unfavorite") : i18nc("@action:button", "Favorite")
            display: QQC2.AbstractButton.IconOnly
            enabled: !Backend.offlineMode.offline && (selection.revision >= 0 && root.selectedNonRadioSongs().length > 0)
            QQC2.ToolTip.text: text
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            onClicked: Annotations.setStarredMany(root.selectedNonRadioSongs(), !root.allSelectedStarred())
        }
        QQC2.ToolButton {
            icon.name: "list-add"
            text: i18nc("@action:button", "Add to playlist")
            display: QQC2.AbstractButton.IconOnly
            enabled: !Backend.offlineMode.offline && (selection.revision >= 0 && root.selectedSongIds().length > 0)
            QQC2.ToolTip.text: text
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            onClicked: batchPlaylistMenu.popup(this, 0, -batchPlaylistMenu.implicitHeight)
        }
        QQC2.ToolButton {
            icon.name: "media-playback-start"
            text: i18nc("@action:button", "Play")
            display: QQC2.AbstractButton.IconOnly
            enabled: root.canEdit
            QQC2.ToolTip.text: text
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            onClicked: {
                const indices = selection.selectedIndices();
                if (indices.length > 0) {
                    Player.controller.playIndex(indices[0]);
                }
            }
        }
    }
}
