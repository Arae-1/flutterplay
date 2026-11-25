// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay.ui.theme

import android.app.Activity
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.MaterialExpressiveTheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.remember
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.core.view.WindowCompat

/** The mode that the user chooses. */
enum class ThemeMode { System, Light, Dark }

data class ThemeSettings(
    val mode: ThemeMode = ThemeMode.System,
    /** A black background in dark mode. It has no effect in light mode. */
    val pureBlack: Boolean = false,
)

private val LocalDarkTheme = compositionLocalOf { false }

/** True when the theme around this call is a dark theme. */
val isAppInDarkTheme: Boolean
    @Composable @ReadOnlyComposable get() = LocalDarkTheme.current

/**
 * The theme of the app. The colours come from the wallpaper (the dynamic colours of the system).
 * The seed colour and the album art colours need the Rust palette functions and come later.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun AraeplayTheme(settings: ThemeSettings, content: @Composable () -> Unit) {
    val dark = when (settings.mode) {
        ThemeMode.System -> isSystemInDarkTheme()
        ThemeMode.Light -> false
        ThemeMode.Dark -> true
    }
    val context = LocalContext.current
    val colorScheme = remember(dark, settings.pureBlack, context) {
        when {
            !dark -> dynamicLightColorScheme(context)
            settings.pureBlack -> dynamicDarkColorScheme(context).pureBlack()
            else -> dynamicDarkColorScheme(context)
        }
    }
    val view = LocalView.current
    SideEffect {
        val window = (view.context as? Activity)?.window ?: return@SideEffect
        val controls = WindowCompat.getInsetsController(window, view)
        controls.isAppearanceLightStatusBars = !dark
        controls.isAppearanceLightNavigationBars = !dark
    }
    CompositionLocalProvider(LocalDarkTheme provides dark) {
        MaterialExpressiveTheme(colorScheme = colorScheme, content = content)
    }
}

/**
 * The pure black variant of a dark scheme. The surface is black. Each container takes the colour of
 * the next darker container of the standard scheme, so that the containers stay lighter than the surface.
 */
fun ColorScheme.pureBlack(): ColorScheme = copy(
    background = Color.Black,
    surface = Color.Black,
    surfaceDim = Color.Black,
    surfaceContainerLowest = Color.Black,
    surfaceContainerLow = surfaceContainerLowest,
    surfaceContainer = surfaceContainerLow,
    surfaceContainerHigh = surfaceContainer,
    surfaceContainerHighest = surfaceContainerHigh,
)
