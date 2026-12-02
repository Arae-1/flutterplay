// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The albums of the library as a grid of covers. The properties filter the albums.
GridView {
    id: root

    objectName: "albumGrid"

    property string artistId
    property string genre
    property bool starredOnly: false
    /// The sort order. An empty field gives the default order.
    property sortSpec sort

    /// The width without the scroll bar. The scroll bar covers the right edge of the view.
    readonly property real contentAreaWidth: width - (QQC2.ScrollBar.vertical.visible ? QQC2.ScrollBar.vertical.width : 0)
    readonly property int columns: Math.max(1, Math.floor(contentAreaWidth / (Kirigami.Units.gridUnit * 10)))

    signal albumActivated(string albumId, string albumName)

    cellWidth: Math.floor(contentAreaWidth / columns)
    cellHeight: cellWidth + Kirigami.Units.gridUnit * 3
    clip: true
    keyNavigationEnabled: true
    activeFocusOnTab: true
    reuseItems: true
    bottomMargin: selectionBar.visible ? selectionBar.height : 0

    function selectedAlbums(): var {
        const indices = selection.selectedIndices();
        const result = [];
        for (let i = 0; i < indices.length; ++i) {
            const a = albums.item(indices[i]);
            if (a) {
                result.push(a);
            }
        }
        return result;
    }

    function selectedAlbumIds(): var {
        const list = selectedAlbums();
        const result = [];
        for (let i = 0; i < list.length; ++i) {
            if (list[i].id) {
                result.push(list[i].id);
            }
        }
        return result;
    }

    function selectedAlbumNames(): var {
        const list = selectedAlbums();
        const result = [];
        for (let i = 0; i < list.length; ++i) {
            result.push(list[i].name ?? "");
        }
        return result;
    }

    function allSelectedStarred(): bool {
        const list = selectedAlbums();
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
        const ids = selectedAlbumIds();
        if (ids.length === 0) {
            return false;
        }
        for (let i = 0; i < ids.length; ++i) {
            if (!Offline.isPinned(Offline.Album, ids[i])) {
                return false;
            }
        }
        return true;
    }

    SelectionModel {
        id: selection

        itemCount: root.count
        totalItemCount: root.model ? root.model.totalCount : root.count
        model: root.model
        idForIndex: i => {
            const a = root.model.item(i);
            return a ? a.id : "";
        }
        loadAll: () => root.model.loadAll()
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

    model: LibraryModel {
        id: albums
        library: Backend.library
        entity: "album"
        playableOnly: Backend.offlineMode.offline
        sort: root.sort
        artistId: root.artistId
        genre: root.genre
        starredOnly: root.starredOnly
    }

    // One notch of the wheel moves the grid by half a row of covers at the default setting of 3 lines.
    WheelScroll {
        target: root
        lineHeight: root.cellHeight / 6
    }

    ScrollMemory {
        view: root
        key: `albums|${root.artistId}|${root.genre}|${root.starredOnly}`
    }

    AlbumMenu {
        id: menu
    }

    delegate: AlbumTile {
        id: delegate

        required property int index
        required property string id
        required property string name
        required property string artistId
        required property string artistName
        required property string coverArtId
        required property int year

        albumId: id
        albumName: name
        albumArtistId: artistId
        albumArtistName: artistName
        albumCoverArtId: coverArtId
        albumYear: year
        pageArtistId: root.artistId
        width: root.cellWidth
        height: root.cellHeight
        highlighted: (GridView.isCurrentItem && root.activeFocus) || (selection.revision >= 0 && selection.isSelected(index))
        onClicked: {
            root.currentIndex = index;
            if (!selection.handleClick(index, Qt.application.keyboardModifiers)) {
                root.albumActivated(id, name);
            }
        }
        onMenuRequested: {
            root.currentIndex = index;
            if (!selection.isSelected(index)) {
                selection.clear();
            }
            menu.openFor(albums.item(index));
        }
    }

    Kirigami.PlaceholderMessage {
        anchors.centerIn: parent
        width: parent.width - Kirigami.Units.gridUnit * 4
        visible: albums.totalCount === 0
        text: Backend.offlineMode.offline ? i18nc("@info:placeholder", "No albums are available offline") : i18nc("@info:placeholder", "No albums")
    }

    QQC2.ScrollBar.vertical: QQC2.ScrollBar {}

    NewPlaylistDialog {
        id: batchNewPlaylistDialog
    }

    AddToPlaylistMenu {
        id: batchPlaylistMenu

        listKind: "album"
        listIds: selection.revision >= 0 ? root.selectedAlbumIds() : []
        onNewPlaylistRequested: batchNewPlaylistDialog.openEmpty()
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
            onClicked: Offline.setPinnedMany(Offline.Album, root.selectedAlbumIds(), root.selectedAlbumNames(), !root.allSelectedPinned())
        }
        QQC2.ToolButton {
            icon.name: selection.revision >= 0 && root.allSelectedStarred() ? "favorite" : "non-starred"
            text: selection.revision >= 0 && root.allSelectedStarred() ? i18nc("@action:button", "Unfavorite") : i18nc("@action:button", "Favorite")
            display: selectionBar.width > Kirigami.Units.gridUnit * 38 ? QQC2.AbstractButton.TextBesideIcon : QQC2.AbstractButton.IconOnly
            enabled: !Backend.offlineMode.offline
            QQC2.ToolTip.text: text
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            onClicked: Annotations.setStarredMany(root.selectedAlbums(), !root.allSelectedStarred())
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
            onClicked: Player.addIdsToQueue("album", root.selectedAlbumIds())
        }
        QQC2.ToolButton {
            icon.name: "media-skip-forward"
            text: i18nc("@action:button", "Play next")
            display: selectionBar.width > Kirigami.Units.gridUnit * 38 ? QQC2.AbstractButton.TextBesideIcon : QQC2.AbstractButton.IconOnly
            QQC2.ToolTip.text: text
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            onClicked: Player.playIdsNext("album", root.selectedAlbumIds())
        }
        QQC2.ToolButton {
            icon.name: "media-playback-start"
            text: i18nc("@action:button", "Play")
            display: selectionBar.width > Kirigami.Units.gridUnit * 38 ? QQC2.AbstractButton.TextBesideIcon : QQC2.AbstractButton.IconOnly
            QQC2.ToolTip.text: text
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            onClicked: Player.playIds("album", root.selectedAlbumIds())
        }
    }
}
