// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.araeplay.app

/// A text field for a template of the Discord presence. Under the field, the preview shows what a sample song gives.
ColumnLayout {
    id: root

    /// The stored template.
    property string value
    /// The name of the field for the test. The field is named "<name>Field" and the preview "<name>Preview".
    property string name

    signal edited(string text)

    spacing: 0

    QQC2.TextField {
        objectName: root.name + "Field"
        Layout.fillWidth: true
        Layout.minimumWidth: Kirigami.Units.gridUnit * 18
        text: root.value
        onTextEdited: root.edited(text)
    }

    QQC2.Label {
        objectName: root.name + "Preview"
        readonly property string rendered: Discord.preview(root.value)

        Layout.fillWidth: true
        elide: Text.ElideRight
        opacity: 0.7
        font: Kirigami.Theme.smallFont
        text: rendered.length > 0 ? rendered : i18nc("@info preview of a field that is not sent", "Not sent")
    }
}
