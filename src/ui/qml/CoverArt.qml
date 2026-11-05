// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Window
import org.kde.kirigami as Kirigami

/// A square cover image. An icon shows while the image is not there.
Item {
    id: root

    property string coverArtId
    property string fallbackIcon: "media-optical-audio"

    implicitWidth: Kirigami.Units.gridUnit * 3
    implicitHeight: implicitWidth

    Rectangle {
        anchors.fill: parent
        color: Kirigami.Theme.alternateBackgroundColor
        visible: image.status !== Image.Ready
    }

    Kirigami.Icon {
        anchors.centerIn: parent
        width: Math.min(parent.width, parent.height) / 2
        height: width
        source: root.fallbackIcon
        visible: image.status !== Image.Ready
    }

    Image {
        id: image
        anchors.fill: parent
        asynchronous: true
        cache: true
        fillMode: Image.PreserveAspectCrop
        sourceSize: Qt.size(root.width * Screen.devicePixelRatio, root.height * Screen.devicePixelRatio)
        source: root.coverArtId.length > 0 ? "image://cover/" + encodeURIComponent(root.coverArtId) : ""
    }
}
