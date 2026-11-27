// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.theme

import androidx.compose.material3.ColorScheme
import androidx.compose.ui.graphics.lerp

/**
 * The scheme between this scheme and [stop]. [fraction] is 0 for this scheme and 1 for [stop]. Each role moves on its own.
 * The function names every role of the scheme. `ColorSchemeLerpTest` checks that no role is missing.
 */
fun ColorScheme.lerp(stop: ColorScheme, fraction: Float): ColorScheme {
    val f = fraction.coerceIn(0f, 1f)
    return copy(
        primary = lerp(primary, stop.primary, f),
        onPrimary = lerp(onPrimary, stop.onPrimary, f),
        primaryContainer = lerp(primaryContainer, stop.primaryContainer, f),
        onPrimaryContainer = lerp(onPrimaryContainer, stop.onPrimaryContainer, f),
        inversePrimary = lerp(inversePrimary, stop.inversePrimary, f),
        secondary = lerp(secondary, stop.secondary, f),
        onSecondary = lerp(onSecondary, stop.onSecondary, f),
        secondaryContainer = lerp(secondaryContainer, stop.secondaryContainer, f),
        onSecondaryContainer = lerp(onSecondaryContainer, stop.onSecondaryContainer, f),
        tertiary = lerp(tertiary, stop.tertiary, f),
        onTertiary = lerp(onTertiary, stop.onTertiary, f),
        tertiaryContainer = lerp(tertiaryContainer, stop.tertiaryContainer, f),
        onTertiaryContainer = lerp(onTertiaryContainer, stop.onTertiaryContainer, f),
        background = lerp(background, stop.background, f),
        onBackground = lerp(onBackground, stop.onBackground, f),
        surface = lerp(surface, stop.surface, f),
        onSurface = lerp(onSurface, stop.onSurface, f),
        surfaceVariant = lerp(surfaceVariant, stop.surfaceVariant, f),
        onSurfaceVariant = lerp(onSurfaceVariant, stop.onSurfaceVariant, f),
        surfaceTint = lerp(surfaceTint, stop.surfaceTint, f),
        inverseSurface = lerp(inverseSurface, stop.inverseSurface, f),
        inverseOnSurface = lerp(inverseOnSurface, stop.inverseOnSurface, f),
        error = lerp(error, stop.error, f),
        onError = lerp(onError, stop.onError, f),
        errorContainer = lerp(errorContainer, stop.errorContainer, f),
        onErrorContainer = lerp(onErrorContainer, stop.onErrorContainer, f),
        outline = lerp(outline, stop.outline, f),
        outlineVariant = lerp(outlineVariant, stop.outlineVariant, f),
        scrim = lerp(scrim, stop.scrim, f),
        surfaceBright = lerp(surfaceBright, stop.surfaceBright, f),
        surfaceDim = lerp(surfaceDim, stop.surfaceDim, f),
        surfaceContainer = lerp(surfaceContainer, stop.surfaceContainer, f),
        surfaceContainerHigh = lerp(surfaceContainerHigh, stop.surfaceContainerHigh, f),
        surfaceContainerHighest = lerp(surfaceContainerHighest, stop.surfaceContainerHighest, f),
        surfaceContainerLow = lerp(surfaceContainerLow, stop.surfaceContainerLow, f),
        surfaceContainerLowest = lerp(surfaceContainerLowest, stop.surfaceContainerLowest, f),
        primaryFixed = lerp(primaryFixed, stop.primaryFixed, f),
        primaryFixedDim = lerp(primaryFixedDim, stop.primaryFixedDim, f),
        onPrimaryFixed = lerp(onPrimaryFixed, stop.onPrimaryFixed, f),
        onPrimaryFixedVariant = lerp(onPrimaryFixedVariant, stop.onPrimaryFixedVariant, f),
        secondaryFixed = lerp(secondaryFixed, stop.secondaryFixed, f),
        secondaryFixedDim = lerp(secondaryFixedDim, stop.secondaryFixedDim, f),
        onSecondaryFixed = lerp(onSecondaryFixed, stop.onSecondaryFixed, f),
        onSecondaryFixedVariant = lerp(onSecondaryFixedVariant, stop.onSecondaryFixedVariant, f),
        tertiaryFixed = lerp(tertiaryFixed, stop.tertiaryFixed, f),
        tertiaryFixedDim = lerp(tertiaryFixedDim, stop.tertiaryFixedDim, f),
        onTertiaryFixed = lerp(onTertiaryFixed, stop.onTertiaryFixed, f),
        onTertiaryFixedVariant = lerp(onTertiaryFixedVariant, stop.onTertiaryFixedVariant, f),
    )
}
