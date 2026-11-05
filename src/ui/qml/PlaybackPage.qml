// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.araeplay.app

Kirigami.ScrollablePage {
    title: i18nc("@title", "Playback")

    ColumnLayout {
        PlaybackSettings {
            Layout.fillWidth: true
        }
    }
}
