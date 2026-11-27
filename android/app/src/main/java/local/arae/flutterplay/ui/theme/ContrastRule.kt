// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.theme

import androidx.compose.material3.ColorScheme
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import local.arae.flutterplay.ui.common.badgeColor

/** The contrast rule of ANDROID_DESIGN.md, section 6 (WCAG). */
object ContrastRule {
    /** The lowest ratio for text and icons. */
    const val MINIMUM_TEXT_RATIO = 4.5

    /** A pair of colours: the text colour on its background colour. */
    data class TextPair(val name: String, val foreground: Color, val background: Color)

    fun ratio(first: Color, second: Color): Double {
        val a = first.luminance().toDouble()
        val b = second.luminance().toDouble()
        return (maxOf(a, b) + 0.05) / (minOf(a, b) + 0.05)
    }

    /** All pairs of text on a background that the app uses. */
    fun textPairs(scheme: ColorScheme, dark: Boolean): List<TextPair> {
        val surfaces = listOf(
            "surface" to scheme.surface,
            "surfaceContainerLowest" to scheme.surfaceContainerLowest,
            "surfaceContainerLow" to scheme.surfaceContainerLow,
            "surfaceContainer" to scheme.surfaceContainer,
            "surfaceContainerHigh" to scheme.surfaceContainerHigh,
            "surfaceContainerHighest" to scheme.surfaceContainerHighest,
        )
        val onSurface = surfaces.flatMap { (name, background) ->
            listOf(
                TextPair("onSurface on $name", scheme.onSurface, background),
                TextPair("onSurfaceVariant on $name", scheme.onSurfaceVariant, background),
                TextPair("primary on $name", scheme.primary, background),
                // The state icon "failed" and the offline bar (OFFLINE_DESIGN.md, section 5).
                TextPair("error on $name", scheme.error, background),
            )
        }
        // The icon in the badge of an album cover: the badge is `surfaceContainerHighest` at 90 percent over the cover. The worst
        // background is the surface, so the pair uses the badge over the surface.
        val badge = badgeColor(scheme.surfaceContainerHighest, scheme.surface)
        return onSurface + listOf(
            TextPair("primary on the album badge", scheme.primary, badge),
            TextPair("onSurfaceVariant on the album badge", scheme.onSurfaceVariant, badge),
            TextPair("error on the album badge", scheme.error, badge),
            TextPair("onBackground on background", scheme.onBackground, scheme.background),
            TextPair("onPrimary on primary", scheme.onPrimary, scheme.primary),
            TextPair("onPrimaryContainer on primaryContainer", scheme.onPrimaryContainer, scheme.primaryContainer),
            TextPair("onSecondary on secondary", scheme.onSecondary, scheme.secondary),
            TextPair("onSecondaryContainer on secondaryContainer", scheme.onSecondaryContainer, scheme.secondaryContainer),
            TextPair("onTertiary on tertiary", scheme.onTertiary, scheme.tertiary),
            TextPair("onTertiaryContainer on tertiaryContainer", scheme.onTertiaryContainer, scheme.tertiaryContainer),
            TextPair("onError on error", scheme.onError, scheme.error),
            TextPair("onErrorContainer on errorContainer", scheme.onErrorContainer, scheme.errorContainer),
            TextPair("inverseOnSurface on inverseSurface", scheme.inverseOnSurface, scheme.inverseSurface),
            TextPair("onSurface on the pill track", scheme.onSurface, scheme.pillTrack),
            TextPair("onSurface on the pill fill", scheme.onSurface, scheme.pillFill(dark)),
        )
    }

    /** The pairs of [scheme] with a ratio below [MINIMUM_TEXT_RATIO], with their ratios. */
    fun failures(scheme: ColorScheme, dark: Boolean): List<String> = textPairs(scheme, dark)
        .map { it to ratio(it.foreground, it.background) }
        .filter { (_, ratio) -> ratio < MINIMUM_TEXT_RATIO }
        .map { (pair, ratio) -> "${pair.name}: ${"%.2f".format(ratio)}" }
}
