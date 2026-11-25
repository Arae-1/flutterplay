// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay

import android.content.Intent
import android.graphics.Bitmap
import local.arae.araeplay.ui.player.PillState
import local.arae.araeplay.ui.theme.ColorSource
import local.arae.araeplay.ui.theme.CoverPixels
import local.arae.araeplay.ui.theme.SeedPresets
import local.arae.araeplay.ui.theme.ThemeMode
import local.arae.araeplay.ui.theme.ThemeSettings

// Start options for the debug build. They set the shell state for screenshots and tests:
// --es theme_mode system|light|dark, --ez pure_black true, --ez pill true,
// --es color_source wallpaper|seed|album_art, --ei seed_index 0..5 (the preset of the seed colour).
// The album art source uses a generated orange cover.
fun startupInput(intent: Intent): ShellInput {
    val mode = when (intent.getStringExtra("theme_mode")) {
        "light" -> ThemeMode.Light
        "dark" -> ThemeMode.Dark
        else -> ThemeMode.System
    }
    val source = when (intent.getStringExtra("color_source")) {
        "seed" -> ColorSource.Seed(SeedPresets.all[intent.getIntExtra("seed_index", 0)])
        "album_art" -> ColorSource.AlbumArt(orangeCover())
        else -> ColorSource.Wallpaper
    }
    val theme = ThemeSettings(mode = mode, pureBlack = intent.getBooleanExtra("pure_black", false), source = source)
    val pill = if (intent.getBooleanExtra("pill", false)) {
        PillState(title = "Orchard Lights", artist = "Mira Vance", playing = true, favourite = true, progress = 0.35f)
    } else {
        null
    }
    return ShellInput(theme, pill)
}

private fun orangeCover(): CoverPixels {
    val bitmap = Bitmap.createBitmap(64, 64, Bitmap.Config.ARGB_8888)
    bitmap.eraseColor(0xFFB8572E.toInt())
    return CoverPixels.fromBitmap(bitmap)
}
