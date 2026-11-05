// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick

/// The module of the side panel with the play queue.
PanelModule {
    moduleId: "queue"
    title: i18nc("@title:tab side panel", "Queue")
    iconName: "view-media-playlist"
    component: QueueList {
        compact: true
    }
}
