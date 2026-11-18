// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Window
import org.kde.kirigami as Kirigami

/// A square cover image. A text or an icon shows while the image is not there.
Item {
    id: root

    property string coverArtId
    /// True when the image is loaded.
    readonly property bool imageReady: image.status === Image.Ready
    property string fallbackIcon: "media-optical-audio"
    /// A text for the place of the image, instead of the icon. An empty text shows the icon.
    property string fallbackText

    /// The side of the image in device pixels, rounded up to a power of two between 64 and 1024. The provider
    /// asks the server for these sizes. It is 0 while the item has no size.
    readonly property int imageSize: {
        const pixels = Math.max(width, height) * Screen.devicePixelRatio;
        return pixels > 0 ? Math.min(1024, Math.max(64, Math.pow(2, Math.ceil(Math.log2(pixels))))) : 0;
    }
    /// The size of the loaded image. It follows imageSize after the layout has been still for a short time. A size
    /// that follows the layout at once would load the image again at each step of the first layout, of a resize,
    /// and of an animation.
    property int loadedSize: 0

    /// True while the image waits for its one new try after an error (a network error, or a server that was busy).
    property bool retrying: false
    property bool retried: false

    onImageSizeChanged: settle.restart()
    onCoverArtIdChanged: {
        retried = false;
        retrying = false;
        retry.stop();
    }

    implicitWidth: Kirigami.Units.gridUnit * 3
    implicitHeight: implicitWidth

    Timer {
        id: settle

        interval: 50
        onTriggered: root.loadedSize = root.imageSize
    }

    Timer {
        id: retry

        interval: 3000
        onTriggered: {
            root.retried = true;
            root.retrying = false;
        }
    }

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
        visible: image.status !== Image.Ready && root.fallbackText.length === 0
    }

    QQC2.Label {
        objectName: "fallbackText"
        anchors.centerIn: parent
        text: root.fallbackText
        font.pixelSize: Math.min(root.width, root.height) * 0.4
        opacity: 0.7
        visible: image.status !== Image.Ready && root.fallbackText.length > 0
    }

    Image {
        id: image
        anchors.fill: parent
        asynchronous: true
        cache: true
        fillMode: Image.PreserveAspectCrop
        sourceSize: Qt.size(root.loadedSize, root.loadedSize)
        // One new try after an error: the source is empty for a time, then it is the same address again.
        onStatusChanged: {
            if (status === Image.Error && !root.retried && !root.retrying) {
                root.retrying = true;
                retry.restart();
            }
        }
        source: root.coverArtId.length > 0 && root.loadedSize > 0 && !root.retrying ? "image://cover/" + encodeURIComponent(root.coverArtId) : ""
    }
}
