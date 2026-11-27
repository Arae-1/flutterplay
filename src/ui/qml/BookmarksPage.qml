// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The page "Bookmarks": saved song positions on the server.
Kirigami.Page {
    id: root

    title: i18nc("@title", "Bookmarks")
    padding: 0
    actions: [
        Kirigami.Action {
            objectName: "bookmarkCurrentAction"
            icon.name: "bookmark-new"
            text: i18nc("@action:button", "Bookmark current song…")
            enabled: Player.controller.hasSong && !Player.controller.currentSong.radio && !Backend.offlineMode.offline
            tooltip: Backend.offlineMode.offline ? i18nc("@info:tooltip", "Not available in offline mode") : ""
            onTriggered: bookmarkDialog.openDialog()
        },
        RefreshAction {
            onTriggered: Bookmarks.refresh()
        }
    ]

    BookmarkDialog {
        id: bookmarkDialog
    }

    ListView {
        id: list

        objectName: "bookmarksList"
        /// The width without the scroll bar. The scroll bar covers the right edge of the view.
        readonly property real contentAreaWidth: width - (QQC2.ScrollBar.vertical.visible ? QQC2.ScrollBar.vertical.width : 0)

        anchors.fill: parent
        clip: true
        keyNavigationEnabled: true
        activeFocusOnTab: true
        reuseItems: true
        model: Bookmarks

        delegate: QQC2.ItemDelegate {
            id: delegate

            required property int index
            required property string id
            required property string title
            required property string artistId
            required property string artistName
            required property string albumId
            required property string albumName
            required property string coverArtKey
            required property real durationMs
            required property real positionMs
            required property string comment

            readonly property bool isCurrentSong: Player.controller.hasSong && Player.controller.currentSong.id === id
            readonly property bool canPlayRow: !(Player.group.inGroup && !Player.group.canControl)
            readonly property string positionText: durationMs > 0
                ? i18nc("@info saved position and duration", "%1 / %2", Backend.formatDuration(positionMs), Backend.formatDuration(durationMs))
                : Backend.formatDuration(positionMs)

            width: list.contentAreaWidth
            highlighted: ListView.isCurrentItem && list.activeFocus
            opacity: Backend.offlineMode.offline && Offline.revision >= 0 && Offline.songState(id) !== Offline.Ready ? 0.5 : 1
            onClicked: {
                list.currentIndex = index;
                if (canPlayRow) {
                    Bookmarks.playBookmark(index);
                }
            }
            Keys.onReturnPressed: {
                if (canPlayRow) {
                    Bookmarks.playBookmark(index);
                }
            }
            Keys.onEnterPressed: {
                if (canPlayRow) {
                    Bookmarks.playBookmark(index);
                }
            }

            contentItem: RowLayout {
                spacing: Kirigami.Units.largeSpacing

                CoverArt {
                    visible: list.contentAreaWidth >= Kirigami.Units.gridUnit * 14
                    Layout.preferredWidth: Kirigami.Units.gridUnit * 3
                    Layout.preferredHeight: Kirigami.Units.gridUnit * 3
                    coverArtId: delegate.coverArtKey
                }

                ColumnLayout {
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    spacing: 2

                    NameLink {
                        objectName: "bookmarkTitleLink"
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        text: delegate.title
                        albumId: delegate.albumId
                        songId: delegate.id
                        pageTitle: delegate.albumName
                        font.bold: delegate.isCurrentSong
                    }

                    NameLine {
                        objectName: "bookmarkSourceLine"
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        artistId: delegate.artistId
                        artistName: delegate.artistName
                        secondText: delegate.albumName
                        albumId: delegate.albumId
                        opacity: 0.7
                    }

                    QQC2.Label {
                        objectName: "bookmarkCommentLabel"
                        visible: delegate.comment.length > 0
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        text: delegate.comment
                        elide: Text.ElideRight
                        font: Kirigami.Theme.smallFont
                        opacity: 0.8
                    }

                    QQC2.Label {
                        visible: list.contentAreaWidth < Kirigami.Units.gridUnit * 20
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        text: delegate.positionText
                        elide: Text.ElideRight
                        font: Kirigami.Theme.smallFont
                        opacity: 0.7
                    }
                }

                QQC2.Label {
                    objectName: "bookmarkPositionLabel"
                    visible: list.contentAreaWidth >= Kirigami.Units.gridUnit * 20
                    text: delegate.positionText
                    opacity: 0.7
                }

                QQC2.ToolButton {
                    objectName: "bookmarkPlayButton"
                    icon.name: "media-playback-start"
                    display: QQC2.AbstractButton.IconOnly
                    enabled: delegate.canPlayRow
                    text: i18nc("@action:button", "Resume bookmark")
                    QQC2.ToolTip.text: delegate.canPlayRow ? text : i18nc("@info:tooltip", "The host controls the queue of this group.")
                    QQC2.ToolTip.visible: hovered
                    QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                    onClicked: {
                        list.currentIndex = delegate.index;
                        Bookmarks.playBookmark(delegate.index);
                    }
                }

                QQC2.ToolButton {
                    objectName: "bookmarkDeleteButton"
                    icon.name: "edit-delete"
                    display: QQC2.AbstractButton.IconOnly
                    enabled: !Backend.offlineMode.offline
                    text: i18nc("@action:button", "Delete bookmark")
                    QQC2.ToolTip.text: Backend.offlineMode.offline ? i18nc("@info:tooltip", "Not available in offline mode") : text
                    QQC2.ToolTip.visible: hovered
                    QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                    onClicked: Bookmarks.deleteBookmark(delegate.id)
                }
            }
        }

        Kirigami.PlaceholderMessage {
            objectName: "bookmarksPlaceholder"
            anchors.centerIn: parent
            width: parent.width - Kirigami.Units.gridUnit * 4
            visible: Bookmarks.loaded && Bookmarks.count === 0
            icon.name: "bookmarks"
            text: i18nc("@info:placeholder", "No bookmarks")
        }

        QQC2.ScrollBar.vertical: QQC2.ScrollBar {}
    }
}
