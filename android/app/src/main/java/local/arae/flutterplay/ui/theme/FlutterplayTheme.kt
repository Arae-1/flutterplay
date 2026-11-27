// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.theme

import android.app.Activity
import android.content.Context
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.MaterialExpressiveTheme
import androidx.compose.animation.core.animate
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.produceState
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.remember
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.core.view.WindowCompat
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** The mode that the user chooses. */
enum class ThemeMode { System, Light, Dark }

data class ThemeSettings(
    val mode: ThemeMode = ThemeMode.System,
    /** A black background in dark mode. It has no effect in light mode. */
    val pureBlack: Boolean = false,
    val source: ColorSource = ColorSource.Wallpaper,
)

private val LocalDarkTheme = compositionLocalOf { false }

/** True when the theme around this call is a dark theme. */
val isAppInDarkTheme: Boolean
    @Composable @ReadOnlyComposable get() = LocalDarkTheme.current

/** The theme of the app. [ThemeSettings.source] selects the colours (see [buildColorScheme]). */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun FlutterplayTheme(settings: ThemeSettings, content: @Composable () -> Unit) {
    val dark = when (settings.mode) {
        ThemeMode.System -> isSystemInDarkTheme()
        ThemeMode.Light -> false
        ThemeMode.Dark -> true
    }
    val context = LocalContext.current
    val colorScheme = animateColorScheme(rememberColorScheme(context, settings.source, dark, settings.pureBlack))
    val view = LocalView.current
    SideEffect {
        val window = (view.context as? Activity)?.window ?: return@SideEffect
        val controls = WindowCompat.getInsetsController(window, view)
        controls.isAppearanceLightStatusBars = !dark
        controls.isAppearanceLightNavigationBars = !dark
    }
    CompositionLocalProvider(LocalDarkTheme provides dark) {
        MaterialExpressiveTheme(colorScheme = colorScheme, motionScheme = AppMotionScheme, content = content)
    }
}

/**
 * The scheme that the screen shows for [target]. A new target does not switch: the colours move from the scheme on the screen to
 * [target] with [ThemeColorSpec]. A target that arrives during a move starts from the colours of that moment. The first scheme shows at once.
 */
@Composable
private fun animateColorScheme(target: ColorScheme): ColorScheme {
    val shown = remember { mutableStateOf(target) }
    LaunchedEffect(target) {
        val start = shown.value
        if (start == target) return@LaunchedEffect
        animate(0f, 1f, animationSpec = ThemeColorSpec) { fraction, _ -> shown.value = start.lerp(target, fraction) }
        shown.value = target
    }
    return shown.value
}

/**
 * The colour scheme of a source. The scheme of a cover needs the Rust function for the cover (64 KiB of pixels).
 * It runs in a coroutine, not in the composition. Until the scheme of a new cover is ready, the screen keeps the scheme that it has.
 * The other sources are fast and build in the composition, so the first frame has the right colours.
 */
@Composable
private fun rememberColorScheme(context: Context, source: ColorSource, dark: Boolean, pureBlack: Boolean): ColorScheme {
    if (source !is ColorSource.AlbumArt) {
        return remember(source, dark, pureBlack, context) { buildColorScheme(context, source, dark, pureBlack) }
    }
    val scheme = produceState(
        initialValue = remember(dark, pureBlack, context) { buildColorScheme(context, ColorSource.AlbumArt(null), dark, pureBlack) },
        source.cover, dark, pureBlack, context,
    ) {
        value = withContext(Dispatchers.Default) { buildColorScheme(context, source, dark, pureBlack) }
    }
    return scheme.value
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
