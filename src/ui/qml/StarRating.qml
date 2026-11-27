// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The rating of a song as five stars. A click on a star sets the rating. A click on the star of the rating takes it away.
Row {
    id: root

    /// The song as a Song value.
    property var song
    /// The rating from 0 to 5.
    property int rating: 0

    spacing: 0

    Repeater {
        model: 5

        QQC2.ToolButton {
            required property int index

            objectName: "ratingStar" + (index + 1)
            display: QQC2.AbstractButton.IconOnly
            icon.name: index < root.rating ? "starred-symbolic" : "non-starred-symbolic"
            text: i18ncp("@action:button", "Rate with %1 star", "Rate with %1 stars", index + 1)
            Accessible.name: text
            QQC2.ToolTip.text: index + 1 === root.rating ? i18nc("@info:tooltip", "Remove the rating") : text
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            onClicked: Annotations.setRating(root.song, index + 1 === root.rating ? 0 : index + 1)
        }
    }
}
