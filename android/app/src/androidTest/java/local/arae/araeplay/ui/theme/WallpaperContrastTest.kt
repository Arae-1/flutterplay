// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay.ui.theme

import androidx.compose.material3.ColorScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith

/** The wallpaper schemes need the resources of the system, so this test runs on a device. */
@RunWith(AndroidJUnit4::class)
class WallpaperContrastTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext

    @Test
    fun theLightSchemeMeetsTheRule() = assertNoFailures(dynamicLightColorScheme(context))

    @Test
    fun theDarkSchemeMeetsTheRule() = assertNoFailures(dynamicDarkColorScheme(context))

    @Test
    fun thePureBlackSchemeMeetsTheRule() = assertNoFailures(dynamicDarkColorScheme(context).pureBlack())

    private fun assertNoFailures(scheme: ColorScheme) {
        assertEquals(emptyList<String>(), ContrastRule.failures(scheme))
    }
}
