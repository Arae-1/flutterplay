// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Templates as T
import Aero

T.ApplicationWindow {
    id: window

    color: Theme.skyBottom

    // Items that no style file covers read these colours.
    palette {
        window: Theme.skyBottom
        windowText: Theme.text
        base: Theme.fieldFill
        text: Theme.text
        button: "#eef1f4"
        buttonText: Theme.text
        highlight: Theme.textSelection
        highlightedText: Theme.text
        placeholderText: Theme.textMuted
        toolTipBase: Theme.tipTop
        toolTipText: Theme.text
    }

    background: Backdrop {}
}
