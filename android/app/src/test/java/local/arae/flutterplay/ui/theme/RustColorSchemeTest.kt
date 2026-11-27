// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.theme

import androidx.compose.ui.graphics.Color
import org.junit.Assert.assertEquals
import org.junit.Test
import local.arae.flutterplay.core.MaterialScheme

/** The mapping of the roles of the Rust crate to a Compose colour scheme. Each role has its own value, so a mix-up shows. */
class RustColorSchemeTest {
    private val roles = MaterialScheme(
        primary = 1u, onPrimary = 2u, primaryContainer = 3u, onPrimaryContainer = 4u, inversePrimary = 5u,
        secondary = 6u, onSecondary = 7u, secondaryContainer = 8u, onSecondaryContainer = 9u,
        tertiary = 10u, onTertiary = 11u, tertiaryContainer = 12u, onTertiaryContainer = 13u,
        error = 14u, onError = 15u, errorContainer = 16u, onErrorContainer = 17u,
        background = 18u, onBackground = 19u, surface = 20u, onSurface = 21u,
        surfaceVariant = 22u, onSurfaceVariant = 23u, surfaceTint = 24u,
        inverseSurface = 25u, inverseOnSurface = 26u, outline = 27u, outlineVariant = 28u, scrim = 29u,
        surfaceDim = 30u, surfaceBright = 31u,
        surfaceContainerLowest = 32u, surfaceContainerLow = 33u, surfaceContainer = 34u,
        surfaceContainerHigh = 35u, surfaceContainerHighest = 36u,
    )

    private fun color(value: Int) = Color(value)

    @Test
    fun everyRoleGoesToItsSlotInLightAndDark() {
        for (dark in listOf(false, true)) {
            val scheme = roles.toColorScheme(dark)
            val found = listOf(
                scheme.primary, scheme.onPrimary, scheme.primaryContainer, scheme.onPrimaryContainer, scheme.inversePrimary,
                scheme.secondary, scheme.onSecondary, scheme.secondaryContainer, scheme.onSecondaryContainer,
                scheme.tertiary, scheme.onTertiary, scheme.tertiaryContainer, scheme.onTertiaryContainer,
                scheme.error, scheme.onError, scheme.errorContainer, scheme.onErrorContainer,
                scheme.background, scheme.onBackground, scheme.surface, scheme.onSurface,
                scheme.surfaceVariant, scheme.onSurfaceVariant, scheme.surfaceTint,
                scheme.inverseSurface, scheme.inverseOnSurface, scheme.outline, scheme.outlineVariant, scheme.scrim,
                scheme.surfaceDim, scheme.surfaceBright,
                scheme.surfaceContainerLowest, scheme.surfaceContainerLow, scheme.surfaceContainer,
                scheme.surfaceContainerHigh, scheme.surfaceContainerHighest,
            )
            assertEquals((1..36).map { color(it) }, found)
        }
    }

    @Test
    fun theAlphaValueIsKept() {
        val scheme = roles.copy(primary = 0xFF336699u).toColorScheme(dark = false)
        assertEquals(Color(0xFF336699.toInt()), scheme.primary)
    }
}
