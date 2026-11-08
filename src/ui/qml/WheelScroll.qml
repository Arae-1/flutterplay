// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import org.kde.kirigami as Kirigami

/// Scrolls a view with the mouse wheel in steps of a size that fits the content of the view.
/// The default step of a view is a fixed number of pixels. That step is too small for tall cells.
/// One line of the wheel moves the content by "lineHeight". The setting "wheelScrollLines" of the system
/// gives the number of lines for one notch of the wheel.
/// Use it as a child of the view: `WheelScroll { target: root; lineHeight: root.cellHeight / 3 }`.
Kirigami.WheelHandler {
    /// The distance in pixels for one line of the wheel.
    property real lineHeight: Kirigami.Units.gridUnit

    verticalStepSize: Qt.styleHints.wheelScrollLines * lineHeight
}
