// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay

import local.arae.araeplay.ui.player.PillState
import local.arae.araeplay.ui.theme.ThemeSettings

/** The values that the app shell shows at start. */
data class ShellInput(
    val theme: ThemeSettings = ThemeSettings(),
    /** The song in the pill. Null when no song is loaded. */
    val pill: PillState? = null,
)
