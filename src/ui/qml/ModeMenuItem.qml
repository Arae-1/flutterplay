// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2

/// An item of a menu that shows a mode with a check mark. The check mark shows the state of the model.
/// The owner changes the model when the signal "activated" comes.
QQC2.MenuItem {
    id: root

    /// The mode is on.
    property bool active: false

    signal activated

    checkable: true
    checked: active
    onTriggered: {
        activated();
        // The click has changed "checked". The model decides the state.
        checked = Qt.binding(() => root.active);
    }
}
