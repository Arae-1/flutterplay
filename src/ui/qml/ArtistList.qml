// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

ListView {
    id: root

    /// The width without the scroll bar. The scroll bar covers the right edge of the view.
    readonly property real contentAreaWidth: width - (QQC2.ScrollBar.vertical.visible ? QQC2.ScrollBar.vertical.width : 0)

    property bool starredOnly: false
    /// The sort order. An empty field gives the default order.
    property sortSpec sort

    signal artistActivated(string artistId, string artistName)

    clip: true
    keyNavigationEnabled: true
    activeFocusOnTab: true
    reuseItems: true
    bottomMargin: selectionBar.visible ? selectionBar.height : 0

    function selectedArtists(): var {
        const indices = selection.selectedIndices();
        const result = [];
        for (let i = 0; i < indices.length; ++i) {
            const a = artists.item(indices[i]);
            if (a) {
                result.push(a);
            }
        }
        return result;
    }

    function selectedArtistIds(): var {
        const list = selectedArtists();
        const result = [];
        for (let i = 0; i < list.length; ++i) {
            if (list[i].id) {
                result.push(list[i].id);
            }
        }
        return result;
    }

    function allSelectedStarred(): bool {
        const list = selectedArtists();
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
        id: artists
        library: Backend.library
        entity: "artist"
        playableOnly: Backend.offlineMode.offline
        starredOnly: root.starredOnly
        sort: root.sort
    }

    ScrollMemory {
        view: root
        key: `artists|${root.starredOnly}`
    }

    NewPlaylistDialog {
        id: newPlaylistDialog
    }

    PlayMenu {
        id: menu

        objectName: "artistMenu"

        property string artistId
        /// The artist as a value, for the favorite item.
        property var artist

        // The songs of an artist play in the order of their albums.
        onPlayRequested: Player.play({artistId: artistId, sort: "album"})
        onShufflePlayRequested: Player.shufflePlay({artistId: artistId})
        onPlayNextRequested: Player.playNext({artistId: artistId, sort: "album"})
        onAddToQueueRequested: Player.addToQueue({artistId: artistId, sort: "album"})

        PlaySimilarMenuItem {
            itemId: menu.artistId
        }

        QQC2.MenuSeparator {}
        AddToPlaylistMenu {
            list: ({artistId: menu.artistId, sort: "album"})
            onNewPlaylistRequested: newPlaylistDialog.openForList({artistId: menu.artistId, sort: "album"})
        }
        FavoriteMenuItem {
            item: menu.artist
        }
    }

    delegate: QQC2.ItemDelegate {
        id: delegate

        required property int index
        required property string id
        required property string name
        required property int albumCount
        required property string coverArtId

        width: root.contentAreaWidth
        highlighted: (ListView.isCurrentItem && root.activeFocus) || (selection.revision >= 0 && selection.isSelected(index))
        onClicked: {
            root.currentIndex = index;
            if (!selection.handleClick(index, Qt.application.keyboardModifiers)) {
                root.artistActivated(id, name);
            }
        }
        Keys.onMenuPressed: {
            if (!selection.isSelected(index)) {
                selection.clear();
            }
            menu.artistId = id;
            menu.artist = artists.item(index);
            menu.popup();
        }

        TapHandler {
            acceptedButtons: Qt.RightButton
            onTapped: {
                root.currentIndex = delegate.index;
                if (!selection.isSelected(delegate.index)) {
                    selection.clear();
                }
                menu.artistId = delegate.id;
                menu.artist = artists.item(delegate.index);
                menu.popup();
            }
        }

        contentItem: RowLayout {
            spacing: Kirigami.Units.largeSpacing

            ArtistImage {
                implicitWidth: Kirigami.Units.gridUnit * 2.5
                artistName: delegate.name
                artistCoverArtId: delegate.coverArtId
            }
            QQC2.Label {
                Layout.fillWidth: true
                text: delegate.name
                elide: Text.ElideRight
            }
            QQC2.Label {
                text: i18ncp("@info number of albums", "%1 album", "%1 albums", delegate.albumCount)
                opacity: 0.7
            }
        }
    }

    Kirigami.PlaceholderMessage {
        anchors.centerIn: parent
        width: parent.width - Kirigami.Units.gridUnit * 4
        visible: artists.totalCount === 0
        text: Backend.offlineMode.offline ? i18nc("@info:placeholder", "No artists are available offline") : i18nc("@info:placeholder", "No artists")
    }

    QQC2.ScrollBar.vertical: QQC2.ScrollBar {}

    AddToPlaylistMenu {
        id: batchPlaylistMenu

        listKind: "artist"
        listIds: selection.revision >= 0 ? root.selectedArtistIds() : []
        onNewPlaylistRequested: newPlaylistDialog.openEmpty()
    }

    SelectionBar {
        id: selectionBar

        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        selection: selection

        QQC2.ToolButton {
            icon.name: selection.revision >= 0 && root.allSelectedStarred() ? "favorite" : "non-starred"
            text: selection.revision >= 0 && root.allSelectedStarred() ? i18nc("@action:button", "Unfavorite") : i18nc("@action:button", "Favorite")
            display: selectionBar.width > Kirigami.Units.gridUnit * 38 ? QQC2.AbstractButton.TextBesideIcon : QQC2.AbstractButton.IconOnly
            enabled: !Backend.offlineMode.offline
            QQC2.ToolTip.text: text
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            onClicked: Annotations.setStarredMany(root.selectedArtists(), !root.allSelectedStarred())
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
            onClicked: Player.addIdsToQueue("artist", root.selectedArtistIds())
        }
        QQC2.ToolButton {
            icon.name: "media-skip-forward"
            text: i18nc("@action:button", "Play next")
            display: selectionBar.width > Kirigami.Units.gridUnit * 38 ? QQC2.AbstractButton.TextBesideIcon : QQC2.AbstractButton.IconOnly
            QQC2.ToolTip.text: text
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            onClicked: Player.playIdsNext("artist", root.selectedArtistIds())
        }
        QQC2.ToolButton {
            icon.name: "media-playback-start"
            text: i18nc("@action:button", "Play")
            display: selectionBar.width > Kirigami.Units.gridUnit * 38 ? QQC2.AbstractButton.TextBesideIcon : QQC2.AbstractButton.IconOnly
            QQC2.ToolTip.text: text
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            onClicked: Player.playIds("artist", root.selectedArtistIds())
        }
    }
}
