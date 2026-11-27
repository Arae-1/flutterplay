// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.theme

import android.content.Context
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.ui.graphics.Color
import local.arae.flutterplay.core.MaterialPalette
import local.arae.flutterplay.core.MaterialScheme
import local.arae.flutterplay.core.materialPaletteFromImage
import local.arae.flutterplay.core.materialPaletteFromSeed

/**
 * The colour scheme for a colour source. Every scheme that the app shows comes from this function.
 * The seed colour and the album art colours come from the Rust crate `flutterplay_theme`. This file only maps the roles.
 */
fun buildColorScheme(context: Context, source: ColorSource, dark: Boolean, pureBlack: Boolean): ColorScheme {
    val scheme = when (source) {
        ColorSource.Wallpaper ->
            if (dark) dynamicDarkColorScheme(context) else dynamicLightColorScheme(context)
        is ColorSource.Seed -> materialPaletteFromSeed(source.argb.toUInt()).scheme(dark)
        is ColorSource.AlbumArt -> albumArtPalette(source.cover).scheme(dark)
    }
    return if (dark && pureBlack) scheme.pureBlack() else scheme
}

/** The palette of a cover. A missing cover gives the palette of the default seed colour. */
private fun albumArtPalette(cover: CoverPixels?): MaterialPalette {
    val fromCover = cover?.let {
        materialPaletteFromImage(it.rgba, it.width.toUInt(), it.height.toUInt())
    }
    return fromCover ?: materialPaletteFromSeed(SeedPresets.default.toUInt())
}

private fun MaterialPalette.scheme(dark: Boolean): ColorScheme =
    (if (dark) this.dark else light).toColorScheme(dark)

/** The roles of the Rust crate in a Compose colour scheme. The fixed roles keep the values of the baseline. */
fun MaterialScheme.toColorScheme(dark: Boolean): ColorScheme {
    fun UInt.color() = Color(toInt())
    return (if (dark) darkColorScheme() else lightColorScheme()).copy(
        primary = primary.color(),
        onPrimary = onPrimary.color(),
        primaryContainer = primaryContainer.color(),
        onPrimaryContainer = onPrimaryContainer.color(),
        inversePrimary = inversePrimary.color(),
        secondary = secondary.color(),
        onSecondary = onSecondary.color(),
        secondaryContainer = secondaryContainer.color(),
        onSecondaryContainer = onSecondaryContainer.color(),
        tertiary = tertiary.color(),
        onTertiary = onTertiary.color(),
        tertiaryContainer = tertiaryContainer.color(),
        onTertiaryContainer = onTertiaryContainer.color(),
        background = background.color(),
        onBackground = onBackground.color(),
        surface = surface.color(),
        onSurface = onSurface.color(),
        surfaceVariant = surfaceVariant.color(),
        onSurfaceVariant = onSurfaceVariant.color(),
        surfaceTint = surfaceTint.color(),
        inverseSurface = inverseSurface.color(),
        inverseOnSurface = inverseOnSurface.color(),
        error = error.color(),
        onError = onError.color(),
        errorContainer = errorContainer.color(),
        onErrorContainer = onErrorContainer.color(),
        outline = outline.color(),
        outlineVariant = outlineVariant.color(),
        scrim = scrim.color(),
        surfaceBright = surfaceBright.color(),
        surfaceDim = surfaceDim.color(),
        surfaceContainerLowest = surfaceContainerLowest.color(),
        surfaceContainerLow = surfaceContainerLow.color(),
        surfaceContainer = surfaceContainer.color(),
        surfaceContainerHigh = surfaceContainerHigh.color(),
        surfaceContainerHighest = surfaceContainerHighest.color(),
    )
}
