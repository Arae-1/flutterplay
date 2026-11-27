// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.theme

import android.graphics.Bitmap
import androidx.compose.ui.graphics.Color
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The contrast rule for every scheme that the app builds. The wallpaper schemes need the resources of the
 * system, and the seed and album art schemes need the Rust library, so this test runs on a device.
 */
@RunWith(AndroidJUnit4::class)
class ColorSchemesContrastTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext

    private fun cover(color: Int): CoverPixels {
        val bitmap = Bitmap.createBitmap(64, 64, Bitmap.Config.ARGB_8888)
        bitmap.eraseColor(color)
        return CoverPixels.fromBitmap(bitmap)
    }

    private val sources: Map<String, ColorSource> = buildMap {
        put("wallpaper", ColorSource.Wallpaper)
        SeedPresets.all.forEachIndexed { index, seed -> put("seed $index", ColorSource.Seed(seed)) }
        put("seed black", ColorSource.Seed(0xFF000000.toInt()))
        put("seed white", ColorSource.Seed(0xFFFFFFFF.toInt()))
        put("album art orange", ColorSource.AlbumArt(cover(0xFFB8572E.toInt())))
        put("album art blue", ColorSource.AlbumArt(cover(0xFF1B6EF3.toInt())))
        put("album art grey", ColorSource.AlbumArt(cover(0xFF808080.toInt())))
        put("album art none", ColorSource.AlbumArt(null))
    }

    @Test
    fun everySchemeMeetsTheRule() {
        for ((name, source) in sources) {
            for (dark in listOf(false, true)) {
                for (pureBlack in listOf(false, true)) {
                    val scheme = buildColorScheme(context, source, dark, pureBlack)
                    assertEquals(
                        "$name, dark $dark, pure black $pureBlack",
                        emptyList<String>(),
                        ContrastRule.failures(scheme, dark),
                    )
                }
            }
        }
    }

    @Test
    fun thePureBlackSchemeHasABlackSurface() {
        for ((name, source) in sources) {
            assertEquals(name, Color.Black, buildColorScheme(context, source, dark = true, pureBlack = true).surface)
            assertNotEquals(name, Color.Black, buildColorScheme(context, source, dark = true, pureBlack = false).surface)
        }
    }

    @Test
    fun theSeedColourChangesThePrimaryColour() {
        val first = buildColorScheme(context, ColorSource.Seed(SeedPresets.all[0]), dark = false, pureBlack = false)
        val second = buildColorScheme(context, ColorSource.Seed(SeedPresets.all[2]), dark = false, pureBlack = false)
        assertNotEquals(first.primary, second.primary)
    }

    @Test
    fun theCoverChangesTheScheme() {
        val orange = buildColorScheme(context, sources.getValue("album art orange"), dark = false, pureBlack = false)
        val blue = buildColorScheme(context, sources.getValue("album art blue"), dark = false, pureBlack = false)
        assertNotEquals(orange.primary, blue.primary)
    }

    @Test
    fun aMissingCoverGivesTheSchemeOfTheDefaultSeed() {
        val none = buildColorScheme(context, ColorSource.AlbumArt(null), dark = false, pureBlack = false)
        val seed = buildColorScheme(context, ColorSource.Seed(SeedPresets.default), dark = false, pureBlack = false)
        assertEquals(seed.primary, none.primary)
    }
}
