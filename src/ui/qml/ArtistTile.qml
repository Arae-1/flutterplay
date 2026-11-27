// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The tile of an artist: the image and the name. A click opens the page of the artist.
QQC2.ItemDelegate {
    id: root

    objectName: "artistTile"

    property string artistId
    property string artistName
    property string artistCoverArtId

    onClicked: Navigation.open(artistId, "", "", artistName)

    contentItem: ColumnLayout {
        spacing: Kirigami.Units.smallSpacing

        ArtistImage {
            Layout.fillWidth: true
            Layout.preferredHeight: width
            artistName: root.artistName
            artistCoverArtId: root.artistCoverArtId
        }
        QQC2.Label {
            Layout.fillWidth: true
            text: root.artistName
            elide: Text.ElideRight
            horizontalAlignment: Text.AlignHCenter
        }
    }

    QQC2.ToolTip.text: root.artistName
    QQC2.ToolTip.visible: hovered
    QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
}
