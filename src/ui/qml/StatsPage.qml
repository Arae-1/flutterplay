// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The page "Statistics": listening totals, daily chart, and top artists, albums, and songs.
Kirigami.ScrollablePage {
    id: root

    title: i18nc("@title", "Statistics")

    actions: Kirigami.Action {
        objectName: "refreshStatsAction"
        icon.name: "view-refresh"
        text: i18nc("@action:button", "Refresh")
        enabled: !ListeningStats.loading
        onTriggered: ListeningStats.refresh()
    }

    header: QQC2.ToolBar {
        contentItem: RowLayout {
            spacing: Kirigami.Units.smallSpacing

            QQC2.Label {
                text: i18nc("@label:listbox", "Period:")
            }

            QQC2.ComboBox {
                id: periodBox

                objectName: "statsPeriodBox"
                Layout.minimumWidth: Kirigami.Units.gridUnit * 5
                Layout.maximumWidth: Kirigami.Units.gridUnit * 12
                Layout.fillWidth: true
                textRole: "text"
                valueRole: "value"
                model: [
                    {
                        value: ListeningStats.AllTime,
                        text: i18nc("@item:inlistbox", "All time")
                    },
                    {
                        value: ListeningStats.Last7Days,
                        text: i18nc("@item:inlistbox", "Last 7 days")
                    },
                    {
                        value: ListeningStats.Last30Days,
                        text: i18nc("@item:inlistbox", "Last 30 days")
                    },
                    {
                        value: ListeningStats.Last365Days,
                        text: i18nc("@item:inlistbox", "Last 365 days")
                    }
                ]
                currentIndex: Math.max(0, model.findIndex(entry => entry.value === ListeningStats.period))
                onActivated: ListeningStats.period = currentValue
            }

            Item {
                Layout.fillWidth: true
            }
        }
    }

    function maxDailyCount(items: var): int {
        let highest = 1;
        for (let i = 0; i < items.length; ++i) {
            if (items[i].playCount > highest) {
                highest = items[i].playCount;
            }
        }
        return highest;
    }

    function cardValue(key: string): string {
        switch (key) {
        case "plays":
            return String(ListeningStats.totalPlays);
        case "time":
            return ListeningStats.formatListeningTime(ListeningStats.totalDurationMs);
        case "artists":
            return String(ListeningStats.uniqueArtists);
        case "albums":
            return String(ListeningStats.uniqueAlbums);
        case "songs":
            return String(ListeningStats.uniqueSongs);
        default:
            return "";
        }
    }

    ColumnLayout {
        spacing: Kirigami.Units.largeSpacing

        Kirigami.PlaceholderMessage {
            objectName: "statsPlaceholder"
            Layout.fillWidth: true
            Layout.topMargin: Kirigami.Units.gridUnit * 3
            visible: !ListeningStats.loading && ListeningStats.loaded && ListeningStats.totalPlays === 0
            icon.name: "view-statistics"
            text: i18nc("@info:placeholder", "No plays recorded yet")
        }

        Flow {
            id: summaryFlow

            objectName: "statsSummaryFlow"
            Layout.fillWidth: true
            visible: ListeningStats.totalPlays > 0
            spacing: Kirigami.Units.smallSpacing

            readonly property int columns: Math.max(1, Math.min(5, Math.floor((width + spacing) / (Kirigami.Units.gridUnit * 8 + spacing))))
            readonly property real cardWidth: Math.max(0, Math.floor((width - spacing * (columns - 1)) / columns))

            Repeater {
                model: [
                    {
                        key: "plays",
                        objectName: "totalPlaysValue",
                        label: i18nc("@label", "Total plays")
                    },
                    {
                        key: "time",
                        objectName: "listeningTimeValue",
                        label: i18nc("@label", "Listening time")
                    },
                    {
                        key: "artists",
                        objectName: "uniqueArtistsValue",
                        label: i18nc("@label", "Artists")
                    },
                    {
                        key: "albums",
                        objectName: "uniqueAlbumsValue",
                        label: i18nc("@label", "Albums")
                    },
                    {
                        key: "songs",
                        objectName: "uniqueSongsValue",
                        label: i18nc("@label", "Songs")
                    }
                ]

                delegate: Rectangle {
                    required property var modelData

                    width: summaryFlow.cardWidth
                    implicitHeight: cardColumn.implicitHeight + Kirigami.Units.largeSpacing * 2
                    radius: Kirigami.Units.cornerRadius
                    color: Kirigami.Theme.alternateBackgroundColor
                    border.color: Qt.alpha(Kirigami.Theme.textColor, 0.12)
                    border.width: 1

                    ColumnLayout {
                        id: cardColumn

                        anchors.fill: parent
                        anchors.margins: Kirigami.Units.largeSpacing
                        spacing: Kirigami.Units.smallSpacing / 2

                        QQC2.Label {
                            Layout.fillWidth: true
                            text: modelData.label
                            font: Kirigami.Theme.smallFont
                            opacity: 0.7
                            elide: Text.ElideRight
                        }

                        Kirigami.Heading {
                            objectName: modelData.objectName
                            Layout.fillWidth: true
                            level: 2
                            text: root.cardValue(modelData.key)
                            elide: Text.ElideRight
                        }
                    }
                }
            }
        }

        Kirigami.Heading {
            level: 3
            visible: ListeningStats.dailyPlays.length > 0
            text: i18nc("@title:group", "Daily activity")
        }

        Rectangle {
            Layout.fillWidth: true
            visible: ListeningStats.dailyPlays.length > 0
            implicitHeight: chartColumn.implicitHeight + Kirigami.Units.largeSpacing * 2
            radius: Kirigami.Units.cornerRadius
            color: Kirigami.Theme.alternateBackgroundColor
            border.color: Qt.alpha(Kirigami.Theme.textColor, 0.12)
            border.width: 1
            clip: true

            ColumnLayout {
                id: chartColumn

                readonly property int maxPlays: root.maxDailyCount(ListeningStats.dailyPlays)

                anchors.fill: parent
                anchors.margins: Kirigami.Units.largeSpacing
                spacing: Kirigami.Units.smallSpacing

                RowLayout {
                    id: chartRow

                    objectName: "dailyChart"
                    Layout.fillWidth: true
                    Layout.preferredHeight: Kirigami.Units.gridUnit * 8
                    spacing: ListeningStats.dailyPlays.length > 60 ? 0 : 2

                    Repeater {
                        model: ListeningStats.dailyPlays

                        delegate: Item {
                            required property var modelData

                            objectName: "dailyBarItem"
                            Layout.fillWidth: true
                            Layout.fillHeight: true
                            Layout.minimumWidth: 0

                            Rectangle {
                                objectName: "dailyBarRect"
                                anchors.left: parent.left
                                anchors.right: parent.right
                                anchors.bottom: parent.bottom
                                height: modelData.playCount > 0 ? Math.max(4, Math.round((modelData.playCount / chartColumn.maxPlays) * parent.height)) : 2
                                color: Kirigami.Theme.highlightColor
                                opacity: modelData.playCount > 0 ? (barHover.hovered ? 1.0 : 0.85) : 0.2
                                radius: width >= 4 ? 2 : 0
                            }

                            HoverHandler {
                                id: barHover
                            }

                            QQC2.ToolTip.visible: barHover.hovered
                            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                            QQC2.ToolTip.text: i18ncp("@info:tooltip date and play count", "%1: %2 play", "%1: %2 plays", modelData.date, modelData.playCount)
                        }
                    }
                }

                RowLayout {
                    Layout.fillWidth: true
                    visible: ListeningStats.dailyPlays.length > 0

                    QQC2.Label {
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        text: ListeningStats.dailyPlays.length > 0 ? ListeningStats.dailyPlays[0].date : ""
                        font: Kirigami.Theme.smallFont
                        opacity: 0.7
                        elide: Text.ElideRight
                    }

                    QQC2.Label {
                        visible: ListeningStats.dailyPlays.length > 1
                        text: ListeningStats.dailyPlays.length > 1 ? ListeningStats.dailyPlays[ListeningStats.dailyPlays.length - 1].date : ""
                        font: Kirigami.Theme.smallFont
                        opacity: 0.7
                        elide: Text.ElideLeft
                    }
                }
            }
        }

        Kirigami.Heading {
            level: 3
            visible: ListeningStats.topArtists.length > 0
            text: i18nc("@title:group", "Top artists")
        }

        ColumnLayout {
            objectName: "topArtistsList"
            Layout.fillWidth: true
            visible: ListeningStats.topArtists.length > 0
            spacing: 0

            Repeater {
                model: ListeningStats.topArtists

                delegate: QQC2.ItemDelegate {
                    required property int index
                    required property var modelData

                    objectName: "topArtistRow"
                    Layout.fillWidth: true
                    onClicked: {
                        if (modelData.artistId.length > 0) {
                            Navigation.open(modelData.artistId, "", "", modelData.artistName);
                        }
                    }

                    contentItem: RowLayout {
                        spacing: Kirigami.Units.largeSpacing

                        QQC2.Label {
                            Layout.preferredWidth: Kirigami.Units.gridUnit * 2
                            text: i18nc("@info rank number", "#%1", index + 1)
                            opacity: 0.6
                        }

                        NameLink {
                            objectName: "topArtistLink"
                            Layout.fillWidth: true
                            Layout.minimumWidth: 0
                            text: modelData.artistName
                            artistId: modelData.artistId
                        }

                        QQC2.Label {
                            text: i18ncp("@info", "%1 play", "%1 plays", modelData.playCount)
                            opacity: 0.7
                        }
                    }
                }
            }
        }

        Kirigami.Heading {
            level: 3
            visible: ListeningStats.topAlbums.length > 0
            text: i18nc("@title:group", "Top albums")
        }

        ColumnLayout {
            objectName: "topAlbumsList"
            Layout.fillWidth: true
            visible: ListeningStats.topAlbums.length > 0
            spacing: 0

            Repeater {
                model: ListeningStats.topAlbums

                delegate: QQC2.ItemDelegate {
                    required property int index
                    required property var modelData

                    objectName: "topAlbumRow"
                    Layout.fillWidth: true
                    onClicked: {
                        if (modelData.albumId.length > 0) {
                            Navigation.open("", modelData.albumId, "", modelData.albumName);
                        }
                    }

                    contentItem: RowLayout {
                        spacing: Kirigami.Units.largeSpacing

                        QQC2.Label {
                            Layout.preferredWidth: Kirigami.Units.gridUnit * 2
                            text: i18nc("@info rank number", "#%1", index + 1)
                            opacity: 0.6
                        }

                        CoverArt {
                            visible: root.width >= Kirigami.Units.gridUnit * 16
                            Layout.preferredWidth: Kirigami.Units.gridUnit * 2.5
                            Layout.preferredHeight: Kirigami.Units.gridUnit * 2.5
                            coverArtId: modelData.coverArtKey
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            Layout.minimumWidth: 0
                            spacing: 2

                            NameLink {
                                objectName: "topAlbumLink"
                                Layout.fillWidth: true
                                Layout.minimumWidth: 0
                                text: modelData.albumName
                                albumId: modelData.albumId
                            }

                            NameLink {
                                objectName: "topAlbumArtistLink"
                                Layout.fillWidth: true
                                Layout.minimumWidth: 0
                                text: modelData.artistName
                                artistId: modelData.artistId
                                font: Kirigami.Theme.smallFont
                                opacity: 0.7
                            }
                        }

                        QQC2.Label {
                            text: i18ncp("@info", "%1 play", "%1 plays", modelData.playCount)
                            opacity: 0.7
                        }
                    }
                }
            }
        }

        Kirigami.Heading {
            level: 3
            visible: ListeningStats.topSongs.length > 0
            text: i18nc("@title:group", "Top songs")
        }

        ColumnLayout {
            objectName: "topSongsList"
            Layout.fillWidth: true
            visible: ListeningStats.topSongs.length > 0
            spacing: 0

            Repeater {
                model: ListeningStats.topSongs

                delegate: QQC2.ItemDelegate {
                    required property int index
                    required property var modelData

                    objectName: "topSongRow"
                    Layout.fillWidth: true
                    onDoubleClicked: Player.playSong(modelData.song)
                    Keys.onReturnPressed: Player.playSong(modelData.song)
                    Keys.onEnterPressed: Player.playSong(modelData.song)

                    contentItem: RowLayout {
                        spacing: Kirigami.Units.largeSpacing

                        QQC2.Label {
                            Layout.preferredWidth: Kirigami.Units.gridUnit * 2
                            text: i18nc("@info rank number", "#%1", index + 1)
                            opacity: 0.6
                        }

                        CoverArt {
                            visible: root.width >= Kirigami.Units.gridUnit * 16
                            Layout.preferredWidth: Kirigami.Units.gridUnit * 2.5
                            Layout.preferredHeight: Kirigami.Units.gridUnit * 2.5
                            coverArtId: modelData.coverArtKey
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            Layout.minimumWidth: 0
                            spacing: 2

                            NameLink {
                                objectName: "topSongLink"
                                Layout.fillWidth: true
                                Layout.minimumWidth: 0
                                text: modelData.title
                                albumId: modelData.albumId
                                songId: modelData.songId
                                pageTitle: modelData.albumName
                            }

                            NameLine {
                                objectName: "topSongSourceLine"
                                Layout.fillWidth: true
                                Layout.minimumWidth: 0
                                artistId: modelData.artistId
                                artistName: modelData.artistName
                                secondText: modelData.albumName
                                albumId: modelData.albumId
                                opacity: 0.7
                            }
                        }

                        QQC2.Label {
                            text: i18ncp("@info", "%1 play", "%1 plays", modelData.playCount)
                            opacity: 0.7
                        }

                        QQC2.ToolButton {
                            objectName: "topSongPlayButton"
                            icon.name: "media-playback-start"
                            display: QQC2.AbstractButton.IconOnly
                            text: i18nc("@action:button", "Play")
                            onClicked: Player.playSong(modelData.song)

                            QQC2.ToolTip.text: text
                            QQC2.ToolTip.visible: hovered
                            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                        }
                    }
                }
            }
        }
    }
}
