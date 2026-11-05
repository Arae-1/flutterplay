// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Window
import Aero

/// A square cover image in a light frame. An icon shows while the image is not there.
Item {
    id: root

    property string coverArtId
    property string fallbackIcon: "media-optical-audio"

    implicitWidth: Theme.coverSmall
    implicitHeight: implicitWidth

    Rectangle {
        anchors.fill: parent
        radius: Theme.radiusSmall
        color: Theme.coverFrame
        border.width: 1
        border.color: Theme.coverBorder
    }

    Item {
        id: picture
        anchors.fill: parent
        anchors.margins: 2

        Rectangle {
            anchors.fill: parent
            visible: image.status !== Image.Ready
            gradient: Gradient {
                GradientStop {
                    position: 0
                    color: Theme.coverEmptyTop
                }
                GradientStop {
                    position: 1
                    color: Theme.coverEmptyBottom
                }
            }
        }

        Glyph {
            anchors.centerIn: parent
            size: Math.max(Theme.iconSmall, Math.min(parent.width, parent.height) / 2)
            name: root.fallbackIcon
            color: Theme.textOnAccent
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

        Rectangle {
            width: parent.width
            height: parent.height / 2
            gradient: Gradient {
                GradientStop {
                    position: 0
                    color: Theme.coverGloss
                }
                GradientStop {
                    position: 1
                    color: Theme.glassGlossEnd
                }
            }
        }
    }
}
