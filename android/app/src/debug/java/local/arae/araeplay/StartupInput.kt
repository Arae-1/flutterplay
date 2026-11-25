// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay

import android.content.Intent
import local.arae.araeplay.ui.player.PillState
import local.arae.araeplay.ui.theme.ThemeMode
import local.arae.araeplay.ui.theme.ThemeSettings

// Start options for the debug build. They set the shell state for screenshots and tests:
// --es theme_mode system|light|dark, --ez pure_black true, --ez pill true.
fun startupInput(intent: Intent): ShellInput {
    val mode = when (intent.getStringExtra("theme_mode")) {
        "light" -> ThemeMode.Light
        "dark" -> ThemeMode.Dark
        else -> ThemeMode.System
    }
    val theme = ThemeSettings(mode = mode, pureBlack = intent.getBooleanExtra("pure_black", false))
    val pill = if (intent.getBooleanExtra("pill", false)) {
        PillState(title = "Orchard Lights", artist = "Mira Vance", playing = true, favourite = true, progress = 0.35f)
    } else {
        null
    }
    return ShellInput(theme, pill)
}
