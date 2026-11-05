// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls.impl

/// An icon from the icon theme, drawn in one colour.
IconImage {
    property int size: Theme.iconSmall

    width: size
    height: size
    sourceSize: Qt.size(size, size)
    color: Theme.text
}
