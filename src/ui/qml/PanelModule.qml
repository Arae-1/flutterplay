// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick

/// A module of the side panel. A module is a file that has this type as its root.
/// The file sets the four properties. The list "modules" in SidePanel.qml names the file.
QtObject {
    /// The name that the settings store to remember the module. It never changes, also not when the title changes.
    property string moduleId
    /// The text of the button that selects the module (translated).
    property string title
    /// The name of the icon of that button.
    property string iconName
    /// The content of the module. The panel creates it when the module is active and deletes it after.
    /// The content gets the size of the panel below the buttons.
    property Component component
}
