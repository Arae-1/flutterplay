// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Dialogs
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

ListView {
    id: root

    property bool sharedOnly: false
    /// The sort order. An empty field gives the default order.
    property sortSpec sort

    /// The width without the scroll bar. The scroll bar covers the right edge of the view.
    readonly property real contentAreaWidth: width - (QQC2.ScrollBar.vertical.visible ? QQC2.ScrollBar.vertical.width : 0)

    signal playlistActivated(string playlistId, string playlistName)

    clip: true
    keyNavigationEnabled: true
    activeFocusOnTab: true
    reuseItems: true
    bottomMargin: selectionBar.visible ? selectionBar.height : 0

    function selectedPlaylists(): var {
        const indices = selection.selectedIndices();
        const result = [];
        for (let i = 0; i < indices.length; ++i) {
            const p = playlists.item(indices[i]);
            if (p) {
                result.push(p);
            }
        }
        return result;
    }

    function selectedPlaylistIds(): var {
        const list = selectedPlaylists();
        const result = [];
        for (let i = 0; i < list.length; ++i) {
            if (list[i].id) {
                result.push(list[i].id);
            }
        }
        return result;
    }

    function selectedPlaylistNames(): var {
        const list = selectedPlaylists();
        const result = [];
        for (let i = 0; i < list.length; ++i) {
            result.push(list[i].name ?? "");
        }
        return result;
    }

    function allSelectedPinned(): bool {
        const ids = selectedPlaylistIds();
        if (ids.length === 0) {
            return false;
        }
        for (let i = 0; i < ids.length; ++i) {
            if (!Offline.isPinned(Offline.Playlist, ids[i])) {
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
            const p = root.model.item(i);
            return p ? p.id : "";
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
        id: playlists
        library: Backend.library
        entity: "playlist"
        playableOnly: Backend.offlineMode.offline
        playlistOwner: Backend.userName
        sharedPlaylistsOnly: root.sharedOnly
        sort: root.sort
    }

    ScrollMemory {
        view: root
        key: `playlists|${root.sharedOnly}`
    }

    NewPlaylistDialog {
        id: newDialog
    }

    SmartPlaylistDialog {
        id: smartDialog
    }

    FileDialog {
        id: saveDialog

        title: i18nc("@title:window", "Save playlist to a file")
        fileMode: FileDialog.SaveFile
        defaultSuffix: "flutterplay-queue"
        nameFilters: [i18nc("@item:inlistbox file type filter", "Queue files (*.flutterplay-queue)"), i18nc("@item:inlistbox file type filter", "All files (*)")]
        onAccepted: Playlists.saveToFile(menu.playlistId, selectedFile)
    }

    Kirigami.PromptDialog {
        id: deleteDialog

        objectName: "deletePlaylistDialog"
        title: i18nc("@title:dialog", "Delete playlist")
        subtitle: i18nc("@info", "Delete the playlist “%1”?", menu.playlistName)
        standardButtons: Kirigami.Dialog.Cancel
        customFooterActions: [
            Kirigami.Action {
                objectName: "deletePlaylistConfirmAction"
                text: i18nc("@action:button", "Delete")
                icon.name: "edit-delete"
                onTriggered: {
                    deleteDialog.close();
                    Playlists.remove(menu.playlistId);
                }
            }
        ]
    }

    PlayMenu {
        id: menu

        objectName: "playlistMenu"

        property string playlistId
        property string playlistName
        property int songCount: 0
        property bool isPublic: false
        property bool isSmart: false
        property string comment
        property string rulesJson

        onPlayRequested: Player.play({playlistId: playlistId})
        onShufflePlayRequested: Player.shufflePlay({playlistId: playlistId})
        onPlayNextRequested: Player.playNext({playlistId: playlistId})
        onAddToQueueRequested: Player.addToQueue({playlistId: playlistId})

        QQC2.MenuSeparator {}
        AddToPlaylistMenu {
            list: ({playlistId: menu.playlistId})
            onNewPlaylistRequested: newDialog.openForList({playlistId: menu.playlistId})
        }
        OfflineMenuItem {
            kind: Offline.Playlist
            itemId: menu.playlistId
            itemName: menu.playlistName
        }
        QQC2.MenuItem {
            objectName: "saveToDownloadsMenuItem"
            icon.name: "download"
            text: i18nc("@action:inmenu", "Save to Downloads")
            enabled: menu.playlistId.length > 0 && !Backend.offlineMode.offline
            onTriggered: Offline.exportToDownloads(Offline.Playlist, menu.playlistId)

            QQC2.ToolTip.text: i18nc("@info:tooltip", "Not available in offline mode")
            QQC2.ToolTip.visible: hovered && !enabled && Backend.offlineMode.offline
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
        }
        QQC2.MenuItem {
            objectName: "copyPlaylistCodeItem"
            icon.name: "edit-copy"
            text: i18nc("@action:inmenu", "Copy playlist code")
            enabled: menu.songCount > 0
            onTriggered: Playlists.copyCode(menu.playlistId)
        }
        QQC2.MenuItem {
            objectName: "savePlaylistFileItem"
            icon.name: "document-save"
            text: i18nc("@action:inmenu", "Save playlist to file…")
            enabled: menu.songCount > 0
            onTriggered: saveDialog.open()
        }
        QQC2.MenuSeparator {
            visible: !root.sharedOnly
        }
        QQC2.MenuItem {
            objectName: "editSmartPlaylistItem"
            visible: !root.sharedOnly && menu.isSmart
            icon.name: "configure"
            text: i18nc("@action:inmenu", "Edit rules…")
            enabled: !Backend.offlineMode.offline
            QQC2.ToolTip.text: i18nc("@info:tooltip", "Not available in offline mode")
            QQC2.ToolTip.visible: hovered && Backend.offlineMode.offline
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            onTriggered: smartDialog.openEdit(menu.playlistId, menu.playlistName, menu.comment, menu.isPublic, menu.rulesJson)
        }
        QQC2.MenuItem {
            objectName: "renamePlaylistItem"
            visible: !root.sharedOnly
            icon.name: "edit-rename"
            text: i18nc("@action:inmenu", "Rename…")
            enabled: !Backend.offlineMode.offline
            QQC2.ToolTip.text: i18nc("@info:tooltip", "Not available in offline mode")
            QQC2.ToolTip.visible: hovered && Backend.offlineMode.offline
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            onTriggered: newDialog.openRename(menu.playlistId, menu.playlistName)
        }
        QQC2.MenuItem {
            objectName: "sharePlaylistToggleItem"
            visible: !root.sharedOnly
            checkable: true
            checked: menu.isPublic
            text: i18nc("@action:inmenu", "Share with other users")
            enabled: !Backend.offlineMode.offline
            QQC2.ToolTip.text: i18nc("@info:tooltip", "Not available in offline mode")
            QQC2.ToolTip.visible: hovered && Backend.offlineMode.offline
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            onTriggered: Playlists.setPublic(menu.playlistId, checked)
        }
        QQC2.MenuItem {
            objectName: "deletePlaylistItem"
            visible: !root.sharedOnly
            icon.name: "edit-delete"
            text: i18nc("@action:inmenu", "Delete…")
            enabled: !Backend.offlineMode.offline
            QQC2.ToolTip.text: i18nc("@info:tooltip", "Not available in offline mode")
            QQC2.ToolTip.visible: hovered && Backend.offlineMode.offline
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            onTriggered: deleteDialog.open()
        }
    }

    delegate: QQC2.ItemDelegate {
        id: delegate

        required property int index
        required property string id
        required property string name
        required property string owner
        required property bool isPublic
        required property string coverArtId
        required property int songCount
        required property real durationMs
        required property bool isSmart
        required property string comment
        required property string rulesJson
        required property bool isTracksEditable

        width: root.contentAreaWidth
        highlighted: (ListView.isCurrentItem && root.activeFocus) || (selection.revision >= 0 && selection.isSelected(index))
        onClicked: {
            root.currentIndex = index;
            if (!selection.handleClick(index, Qt.application.keyboardModifiers)) {
                root.playlistActivated(id, name);
            }
        }
        Keys.onMenuPressed: {
            if (!selection.isSelected(index)) {
                selection.clear();
            }
            menu.playlistId = id;
            menu.playlistName = name;
            menu.songCount = songCount;
            menu.isPublic = isPublic;
            menu.isSmart = isSmart;
            menu.comment = comment;
            menu.rulesJson = rulesJson;
            menu.popup();
        }

        TapHandler {
            acceptedButtons: Qt.RightButton
            onTapped: {
                root.currentIndex = delegate.index;
                if (!selection.isSelected(delegate.index)) {
                    selection.clear();
                }
                menu.playlistId = delegate.id;
                menu.playlistName = delegate.name;
                menu.songCount = delegate.songCount;
                menu.isPublic = delegate.isPublic;
                menu.isSmart = delegate.isSmart;
                menu.comment = delegate.comment;
                menu.rulesJson = delegate.rulesJson;
                menu.popup();
            }
        }

        contentItem: RowLayout {
            spacing: Kirigami.Units.largeSpacing

            CoverArt {
                implicitWidth: Kirigami.Units.gridUnit * 2.5
                coverArtId: delegate.coverArtId
                fallbackIcon: delegate.isSmart ? "view-filter" : "view-media-playlist"
                visible: root.contentAreaWidth >= Kirigami.Units.gridUnit * 14
            }
            QQC2.Label {
                Layout.fillWidth: true
                text: delegate.name
                elide: Text.ElideRight
            }
            QQC2.Label {
                objectName: "smartPlaylistBadge"
                visible: delegate.isSmart && root.contentAreaWidth >= Kirigami.Units.gridUnit * 18
                text: i18nc("@info smart playlist label", "Smart")
                opacity: 0.7
            }
            QQC2.Label {
                visible: root.contentAreaWidth >= Kirigami.Units.gridUnit * 18 && ((root.sharedOnly && delegate.owner.length > 0) || (!root.sharedOnly && delegate.isPublic))
                text: root.sharedOnly ? i18nc("@info playlist owner", "by %1", delegate.owner) : i18nc("@info", "Shared")
                opacity: 0.7
                elide: Text.ElideRight
            }
            OfflineStateIcon {
                objectName: "playlistOfflineIcon"
                itemState: Offline.revision >= 0 ? Offline.playlistState(delegate.id) : Offline.NotPinned
            }
            QQC2.Label {
                text: i18ncp("@info number of songs", "%1 song", "%1 songs", delegate.songCount)
                opacity: 0.7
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
        visible: playlists.totalCount === 0
        text: Backend.offlineMode.offline ? i18nc("@info:placeholder", "No playlists are available offline") : i18nc("@info:placeholder", "No playlists")
    }

    QQC2.ScrollBar.vertical: QQC2.ScrollBar {}

    Kirigami.PromptDialog {
        id: batchDeleteDialog

        objectName: "deletePlaylistsDialog"
        title: i18nc("@title:dialog", "Delete playlists")
        subtitle: i18ncp("@info", "Delete %1 selected playlist?", "Delete %1 selected playlists?", selection.count)
        standardButtons: Kirigami.Dialog.Cancel
        customFooterActions: [
            Kirigami.Action {
                text: i18nc("@action:button", "Delete")
                icon.name: "edit-delete"
                onTriggered: {
                    batchDeleteDialog.close();
                    Playlists.removeMany(root.selectedPlaylistIds());
                    selection.clear();
                }
            }
        ]
    }

    SelectionBar {
        id: selectionBar

        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        selection: selection

        QQC2.ToolButton {
            visible: !root.sharedOnly
            icon.name: "edit-delete"
            text: i18nc("@action:button", "Delete")
            display: selectionBar.width > Kirigami.Units.gridUnit * 38 ? QQC2.AbstractButton.TextBesideIcon : QQC2.AbstractButton.IconOnly
            enabled: !Backend.offlineMode.offline
            QQC2.ToolTip.text: text
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            onClicked: batchDeleteDialog.open()
        }
        QQC2.ToolButton {
            icon.name: Offline.revision >= 0 && selection.revision >= 0 && root.allSelectedPinned() ? "edit-delete" : "download"
            text: Offline.revision >= 0 && selection.revision >= 0 && root.allSelectedPinned() ? i18nc("@action:button", "Unpin") : i18nc("@action:button", "Pin offline")
            display: selectionBar.width > Kirigami.Units.gridUnit * 38 ? QQC2.AbstractButton.TextBesideIcon : QQC2.AbstractButton.IconOnly
            QQC2.ToolTip.text: text
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            onClicked: Offline.setPinnedMany(Offline.Playlist, root.selectedPlaylistIds(), root.selectedPlaylistNames(), !root.allSelectedPinned())
        }
        QQC2.ToolButton {
            icon.name: "media-playlist-append"
            text: i18nc("@action:button", "Add to queue")
            display: selectionBar.width > Kirigami.Units.gridUnit * 38 ? QQC2.AbstractButton.TextBesideIcon : QQC2.AbstractButton.IconOnly
            QQC2.ToolTip.text: text
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            onClicked: Player.addIdsToQueue("playlist", root.selectedPlaylistIds())
        }
        QQC2.ToolButton {
            icon.name: "media-skip-forward"
            text: i18nc("@action:button", "Play next")
            display: selectionBar.width > Kirigami.Units.gridUnit * 38 ? QQC2.AbstractButton.TextBesideIcon : QQC2.AbstractButton.IconOnly
            QQC2.ToolTip.text: text
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            onClicked: Player.playIdsNext("playlist", root.selectedPlaylistIds())
        }
        QQC2.ToolButton {
            icon.name: "media-playback-start"
            text: i18nc("@action:button", "Play")
            display: selectionBar.width > Kirigami.Units.gridUnit * 38 ? QQC2.AbstractButton.TextBesideIcon : QQC2.AbstractButton.IconOnly
            QQC2.ToolTip.text: text
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            onClicked: Player.playIds("playlist", root.selectedPlaylistIds())
        }
    }
}
