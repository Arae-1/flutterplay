// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick

/// The module of the side panel with an overview of the group. The page "Listening together" has everything else.
PanelModule {
    moduleId: "group"
    title: i18nc("@title:tab side panel", "Group")
    iconName: "system-users"
    component: GroupOverview {}
}
