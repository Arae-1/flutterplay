// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

/// A text field for a template of the Discord presence.
QQC2.TextField {
    id: root

    /// The stored template.
    property string value
    /// The name of the field for the test. The field is named "<name>Field".
    property string name

    signal edited(string text)

    objectName: name + "Field"
    Layout.fillWidth: true
    Layout.minimumWidth: Kirigami.Units.gridUnit * 18
    text: value
    onTextEdited: edited(text)
}
