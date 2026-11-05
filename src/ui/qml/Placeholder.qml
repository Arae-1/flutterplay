// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import Aero

/// A short text in the middle of an empty list.
QQC2.Label {
    horizontalAlignment: Text.AlignHCenter
    verticalAlignment: Text.AlignVCenter
    wrapMode: Text.Wrap
    color: Theme.textMuted
    font.pointSize: Theme.fontSizeTitle
}
