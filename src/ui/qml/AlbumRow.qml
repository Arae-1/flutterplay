// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// A row of album tiles with a header. The albums come from the server (see HomeAlbumList). A row with no album is hidden.
ColumnLayout {
    id: root

    /// The type of the list: "recent", "frequent", "newest", or "random".
    property string kind
    property string title
    /// The header opens the full list when this is true.
    property bool headerOpens: false
    /// The row has a button that asks the server for other albums.
    property bool refreshable: false
    /// The model of the row. The page reads its state.
    readonly property HomeAlbumList albums: list

    /// The buttons that move the row need room. A narrow row scrolls with the pointer, the touch, or the keys.
    readonly property bool showsArrows: width >= Kirigami.Units.gridUnit * 16

    signal headerClicked

    objectName: "homeRow-" + kind
    visible: list.count > 0
    // The row is as wide as the page and not wider: the title shrinks, and the tiles scroll.
    Layout.minimumWidth: 0
    spacing: Kirigami.Units.smallSpacing

    HomeAlbumList {
        id: list

        session: Backend
        kind: root.kind
    }

    AlbumMenu {
        id: menu
    }

    RowLayout {
        Layout.fillWidth: true
        Layout.minimumWidth: 0
        spacing: Kirigami.Units.smallSpacing

        // The title is a button when the full list has a page that fits. Else it is a heading.
        Kirigami.Heading {
            objectName: "homeRowTitle"
            Layout.minimumWidth: 0
            visible: !root.headerOpens
            level: 3
            text: root.title
            elide: Text.ElideRight
        }
        QQC2.ToolButton {
            objectName: "homeRowHeader"
            Layout.minimumWidth: 0
            visible: root.headerOpens
            flat: true
            onClicked: root.headerClicked()
            contentItem: Kirigami.Heading {
                level: 3
                text: root.title
                elide: Text.ElideRight
            }
        }
        Item {
            Layout.fillWidth: true
        }
        QQC2.ToolButton {
            objectName: "homeRowRefresh"
            visible: root.refreshable
            enabled: !Backend.offlineMode.offline && !list.loading
            icon.name: "view-refresh"
            display: QQC2.AbstractButton.IconOnly
            onClicked: list.refresh()

            QQC2.ToolTip.text: i18nc("@info:tooltip", "Show other albums")
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
        }
        QQC2.ToolButton {
            objectName: "homeRowPrevious"
            visible: root.showsArrows
            enabled: !view.atXBeginning
            icon.name: "go-previous"
            display: QQC2.AbstractButton.IconOnly
            onClicked: view.scrollBy(-view.width)

            QQC2.ToolTip.text: i18nc("@info:tooltip", "Previous albums")
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
        }
        QQC2.ToolButton {
            objectName: "homeRowNext"
            visible: root.showsArrows
            enabled: !view.atXEnd
            icon.name: "go-next"
            display: QQC2.AbstractButton.IconOnly
            onClicked: view.scrollBy(view.width)

            QQC2.ToolTip.text: i18nc("@info:tooltip", "Next albums")
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
        }
    }

    ListView {
        id: view

        objectName: "homeRowList"
        Layout.fillWidth: true
        Layout.preferredHeight: Kirigami.Units.gridUnit * 9 + Kirigami.Units.gridUnit * 3
        orientation: ListView.Horizontal
        clip: true
        keyNavigationEnabled: true
        activeFocusOnTab: true
        boundsBehavior: Flickable.StopAtBounds
        model: list

        /// Move the view by a distance, and not past its ends.
        function scrollBy(distance: real): void {
            const target = Math.max(0, Math.min(contentWidth - width, contentX + distance));
            scrollAnimation.to = target;
            scrollAnimation.restart();
        }

        NumberAnimation {
            id: scrollAnimation

            target: view
            property: "contentX"
            duration: Kirigami.Units.longDuration
            easing.type: Easing.InOutQuad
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
            width: Kirigami.Units.gridUnit * 9
            height: view.height
            highlighted: ListView.isCurrentItem && view.activeFocus
            onClicked: {
                view.currentIndex = index;
                Navigation.open("", id, "", name);
            }
            onMenuRequested: {
                view.currentIndex = index;
                menu.openFor(list.item(index));
            }
        }
    }
}
