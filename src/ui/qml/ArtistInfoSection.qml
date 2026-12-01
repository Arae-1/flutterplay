// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The biography, the links, and the similar artists of an artist, from the server (see ArtistInfoSource). The section is hidden while the
/// setting "Show artist info" is off, and when there is nothing to show. The biography is plain text, cut to a few lines with a toggle.
ColumnLayout {
    id: root

    property string artistId
    /// The most lines of the biography while it is cut.
    property int collapsedLines: 4
    property bool expanded: false
    readonly property ArtistInfoSource source: info

    objectName: "artistInfoSection"
    visible: info.hasInfo
    spacing: Kirigami.Units.smallSpacing
    onArtistIdChanged: expanded = false

    ArtistInfoSource {
        id: info

        session: Backend
        artistId: root.artistId
        enabled: AppSettings.artistInfo
    }

    Connections {
        target: AppSettings

        function onMetadataCacheCleared(): void {
            info.reload();
        }
    }

    QQC2.Label {
        id: biography

        objectName: "artistBiography"
        Layout.fillWidth: true
        visible: text.length > 0
        text: info.biography
        // The text is not HTML. A "<" in it is a character.
        textFormat: Text.PlainText
        wrapMode: Text.WordWrap
        maximumLineCount: root.expanded ? Number.MAX_VALUE : root.collapsedLines
        elide: Text.ElideRight
    }
    QQC2.ToolButton {
        objectName: "artistBiographyToggle"
        visible: biography.truncated || root.expanded
        flat: true
        text: root.expanded ? i18nc("@action:button", "Show less") : i18nc("@action:button", "Show more")
        onClicked: root.expanded = !root.expanded
    }

    RowLayout {
        objectName: "artistLinks"
        visible: info.lastFmUrl.length > 0 || info.musicBrainzUrl.length > 0 || info.wikipediaUrl.length > 0
        spacing: Kirigami.Units.smallSpacing

        QQC2.ToolButton {
            objectName: "artistLastFmLink"
            visible: info.lastFmUrl.length > 0
            icon.name: "internet-services"
            text: i18nc("@action:button", "Last.fm")
            onClicked: Qt.openUrlExternally(info.lastFmUrl)

            QQC2.ToolTip.text: info.lastFmUrl
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
        }
        QQC2.ToolButton {
            objectName: "artistMusicBrainzLink"
            visible: info.musicBrainzUrl.length > 0
            icon.name: "internet-services"
            text: i18nc("@action:button", "MusicBrainz")
            onClicked: Qt.openUrlExternally(info.musicBrainzUrl)

            QQC2.ToolTip.text: info.musicBrainzUrl
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
        }
        QQC2.ToolButton {
            objectName: "artistWikipediaLink"
            visible: info.wikipediaUrl.length > 0
            icon.name: "internet-services"
            text: i18nc("@action:button", "Wikipedia")
            onClicked: Qt.openUrlExternally(info.wikipediaUrl)

            QQC2.ToolTip.text: info.wikipediaUrl
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
        }
    }

    Kirigami.Heading {
        objectName: "similarArtistsTitle"
        visible: info.similarArtists.length > 0
        Layout.topMargin: Kirigami.Units.smallSpacing
        level: 3
        text: i18nc("@title:group", "Similar artists")
    }
    ListView {
        id: similar

        objectName: "similarArtistsList"
        visible: info.similarArtists.length > 0
        Layout.fillWidth: true
        Layout.preferredHeight: Kirigami.Units.gridUnit * 7 + Kirigami.Units.gridUnit * 2
        orientation: ListView.Horizontal
        clip: true
        keyNavigationEnabled: true
        activeFocusOnTab: true
        boundsBehavior: Flickable.StopAtBounds
        model: info.similarArtists

        delegate: ArtistTile {
            required property var modelData
            required property int index

            artistId: modelData.id
            artistName: modelData.name
            artistCoverArtId: modelData.coverArtId
            width: Kirigami.Units.gridUnit * 7
            height: similar.height
            highlighted: ListView.isCurrentItem && similar.activeFocus
            onClicked: similar.currentIndex = index
        }
    }
}
