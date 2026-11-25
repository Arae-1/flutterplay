// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay

import local.arae.araeplay.ui.theme.ThemeSettings

/** The values that the app shell shows at start. */
data class ShellInput(
    val theme: ThemeSettings = ThemeSettings(),
)
