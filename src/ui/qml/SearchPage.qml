// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The result of a search on the server: artists, albums, and songs, each in a section.
Kirigami.ScrollablePage {
    id: root

    readonly property bool empty: Search.artists.length === 0 && Search.albums.length === 0 && Search.songs.length === 0

    title: Search.query.length > 0 ? i18nc("@title %1 is the text of the search", "Search: %1", Search.query) : i18nc("@title", "Search")
    padding: 0

    function selectedSongs(): var {
        const indices = songSelection.selectedIndices();
        const result = [];
        for (let i = 0; i < indices.length; ++i) {
            const s = Search.songs[indices[i]];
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

    SelectionModel {
        id: songSelection

        itemCount: Search.songs.length
        idForIndex: i => {
            const s = Search.songs[i];
            return s ? s.id : "";
        }
    }

    Connections {
        target: Search

        function onQueryChanged(): void {
            songSelection.clear();
        }
    }

    Keys.onPressed: event => {
        if ((event.modifiers & Qt.ControlModifier) && event.key === Qt.Key_A && Search.songs.length > 0) {
            songSelection.selectAll();
            event.accepted = true;
        }
    }
    Keys.onEscapePressed: event => {
        if (songSelection.hasSelection) {
            songSelection.clear();
            event.accepted = true;
        } else {
            event.accepted = false;
        }
    }

    NewPlaylistDialog {
        id: batchNewPlaylistDialog
    }

    AddToPlaylistMenu {
        id: batchPlaylistMenu

        songIds: songSelection.revision >= 0 ? root.selectedSongIds() : []
        onNewPlaylistRequested: batchNewPlaylistDialog.openForIds(root.selectedSongIds(), "")
    }

    footer: SelectionBar {
        id: selectionBar

        selection: songSelection

        QQC2.ToolButton {
            icon.name: Offline.revision >= 0 && songSelection.revision >= 0 && root.allSelectedPinned() ? "edit-delete" : "download"
            text: Offline.revision >= 0 && songSelection.revision >= 0 && root.allSelectedPinned() ? i18nc("@action:button", "Unpin") : i18nc("@action:button", "Pin offline")
            display: selectionBar.width > Kirigami.Units.gridUnit * 38 ? QQC2.AbstractButton.TextBesideIcon : QQC2.AbstractButton.IconOnly
            QQC2.ToolTip.text: text
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            onClicked: Offline.setPinnedMany(Offline.Song, root.selectedSongIds(), root.selectedSongNames(), !root.allSelectedPinned())
        }
        QQC2.ToolButton {
            icon.name: songSelection.revision >= 0 && root.allSelectedStarred() ? "favorite" : "non-starred"
            text: songSelection.revision >= 0 && root.allSelectedStarred() ? i18nc("@action:button", "Unfavorite") : i18nc("@action:button", "Favorite")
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

    ScrollMemory {
        view: root.flickable
        key: `search|${Search.query}`
        busy: Search.state === Search.Searching
    }

    SortState {
        id: songSort

        context: "searchSongs"
    }

    // The results are for this page only. The page gives the order of the songs to the search.
    Binding {
        target: Search
        property: "songSort"
        value: songSort.sort
    }

    SongMenu {
        id: menu

        onPlayRequested: Player.playSong(song)
    }

    ColumnLayout {
        spacing: 0

        Kirigami.PlaceholderMessage {
            Layout.fillWidth: true
            Layout.margins: Kirigami.Units.gridUnit * 2
            visible: Search.state === Search.Idle || (Search.state === Search.Done && root.empty)
            text: Search.state === Search.Idle ? i18nc("@info:placeholder", "Type in the search field to find music") : i18nc("@info:placeholder", "No results")
            icon.name: "edit-find"
        }

        Kirigami.InlineMessage {
            Layout.fillWidth: true
            type: Kirigami.MessageType.Error
            visible: Search.state === Search.Failed
            text: Search.errorMessage
        }

        QQC2.BusyIndicator {
            Layout.alignment: Qt.AlignHCenter
            visible: Search.state === Search.Searching && root.empty
            running: visible
        }

        Kirigami.ListSectionHeader {
            Layout.fillWidth: true
            visible: Search.artists.length > 0
            label: i18nc("@title:group", "Artists")
        }
        Repeater {
            model: Search.artists

            delegate: QQC2.ItemDelegate {
                id: artistDelegate

                required property var modelData

                Layout.fillWidth: true
                onClicked: Navigation.open(modelData.id, "", "", modelData.name)

                contentItem: RowLayout {
                    spacing: Kirigami.Units.largeSpacing

                    ArtistImage {
                        implicitWidth: Kirigami.Units.gridUnit * 2.5
                        artistName: artistDelegate.modelData.name
                        artistCoverArtId: artistDelegate.modelData.coverArtId
                    }
                    QQC2.Label {
                        Layout.fillWidth: true
                        text: artistDelegate.modelData.name
                        elide: Text.ElideRight
                    }
                    QQC2.Label {
                        text: i18ncp("@info number of albums", "%1 album", "%1 albums", artistDelegate.modelData.albumCount)
                        opacity: 0.7
                    }
                }
            }
        }

        Kirigami.ListSectionHeader {
            Layout.fillWidth: true
            visible: Search.albums.length > 0
            label: i18nc("@title:group", "Albums")
        }
        Repeater {
            model: Search.albums

            delegate: QQC2.ItemDelegate {
                id: albumDelegate

                required property var modelData

                Layout.fillWidth: true
                onClicked: Navigation.open("", modelData.id, "", modelData.name)

                contentItem: RowLayout {
                    spacing: Kirigami.Units.largeSpacing

                    CoverArt {
                        implicitWidth: Kirigami.Units.gridUnit * 2.5
                        coverArtId: albumDelegate.modelData.coverArtId

                        OfflineBadge {
                            iconObjectName: "albumOfflineIcon"
                            itemState: Offline.revision >= 0 ? Offline.albumState(albumDelegate.modelData.id) : Offline.NotPinned
                        }
                    }
                    QQC2.Label {
                        Layout.fillWidth: true
                        Layout.preferredWidth: 3
                        text: albumDelegate.modelData.name
                        elide: Text.ElideRight
                    }
                    NameLink {
                        objectName: "searchAlbumArtistLink"
                        Layout.fillWidth: true
                        Layout.preferredWidth: 2
                        text: albumDelegate.modelData.artistName
                        artistId: albumDelegate.modelData.artistId
                        opacity: 0.7
                    }
                    QQC2.Label {
                        text: albumDelegate.modelData.year > 0 ? albumDelegate.modelData.year : ""
                        opacity: 0.7
                    }
                }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            visible: Search.songs.length > 0
            spacing: 0

            Kirigami.ListSectionHeader {
                Layout.fillWidth: true
                label: i18nc("@title:group", "Songs")
            }
            SortControl {
                Layout.rightMargin: Kirigami.Units.largeSpacing
                sortState: songSort
            }
        }
        Repeater {
            model: Search.songs

            delegate: SongDelegate {
                id: songDelegate

                required property int index
                required property var modelData

                Layout.fillWidth: true
                highlighted: songSelection.revision >= 0 && songSelection.isSelected(index)
                onClicked: songSelection.handleClick(index, Qt.application.keyboardModifiers)
                onActivated: Player.playSong(modelData)
                onMenuRequested: {
                    if (!songSelection.isSelected(index)) {
                        songSelection.clear();
                    }
                    menu.openFor(modelData, index);
                }

                contentItem: RowLayout {
                    spacing: Kirigami.Units.largeSpacing

                    CoverArt {
                        implicitWidth: Kirigami.Units.gridUnit * 2.5
                        coverArtId: songDelegate.modelData.coverArtKey
                    }
                    NameLink {
                        objectName: "searchSongTitleLink"
                        Layout.fillWidth: true
                        Layout.preferredWidth: 3
                        text: songDelegate.modelData.title
                        albumId: songDelegate.modelData.albumId
                        songId: songDelegate.modelData.id
                        pageTitle: songDelegate.modelData.albumName
                    }
                    NameLine {
                        objectName: "searchSongSourceLine"
                        Layout.fillWidth: true
                        Layout.preferredWidth: 2
                        artistId: songDelegate.modelData.artistId
                        artistName: songDelegate.modelData.artistName
                        secondText: songDelegate.modelData.albumName
                        albumId: songDelegate.modelData.albumId
                        opacity: 0.7
                    }
                    // The same column as in the lists of songs.
                    Item {
                        visible: Offline.hasPins
                        Layout.preferredWidth: Kirigami.Units.iconSizes.small
                        Layout.preferredHeight: Kirigami.Units.iconSizes.small

                        OfflineStateIcon {
                            objectName: "songOfflineIcon"
                            anchors.fill: parent
                            songId: songDelegate.modelData.id
                            itemState: Offline.revision >= 0 ? Offline.songState(songDelegate.modelData.id) : Offline.NotPinned
                        }
                    }
                    FavoriteButton {
                        item: songDelegate.modelData
                        starred: songDelegate.modelData.starred
                        revealed: songDelegate.hovered || songDelegate.highlighted
                    }
                    QQC2.Label {
                        text: Backend.formatDuration(songDelegate.modelData.durationMs)
                        opacity: 0.7
                    }
                }
            }
        }
    }
}
