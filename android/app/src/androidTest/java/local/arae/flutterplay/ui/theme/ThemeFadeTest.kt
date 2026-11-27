// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.theme

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.unit.dp
import androidx.test.ext.junit.runners.AndroidJUnit4
import kotlin.math.abs
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** A new colour source (a new album) moves the colours of the theme through the middle. The test steps the clock of the composition. */
@RunWith(AndroidJUnit4::class)
class ThemeFadeTest {
    @get:Rule
    val compose = createComposeRule()

    private var source by mutableStateOf<ColorSource>(ColorSource.Seed(SeedPresets.all[0]))
    private var drawn = Color.Unspecified

    private fun distance(a: Color, b: Color) = abs(a.red - b.red) + abs(a.green - b.green) + abs(a.blue - b.blue)

    @Test
    fun theColoursMoveInSteps() {
        compose.mainClock.autoAdvance = false
        compose.setContent {
            FlutterplayTheme(ThemeSettings(mode = ThemeMode.Light, source = source)) {
                val scheme = MaterialTheme.colorScheme
                Box(Modifier.size(10.dp).drawBehind { drawn = scheme.primary })
            }
        }
        compose.mainClock.advanceTimeByFrame()
        val start = drawn
        source = ColorSource.Seed(SeedPresets.all[4])
        val samples = mutableListOf<Color>()
        val stepMs = 50L
        for (step in 1..40) {
            compose.mainClock.advanceTimeBy(stepMs)
            samples += drawn
        }
        val end = samples.last()
        assertTrue("The colour did not change", distance(start, end) > 0.1f)
        val whole = distance(start, end)
        val inTheMiddle = samples.count { distance(start, it) > 0.15f * whole && distance(it, end) > 0.15f * whole }
        assertTrue("No frame between the colours: $samples", inTheMiddle >= 3)
        // The first frame after the change is still near the first colour, so the change is not a switch.
        assertTrue("The first frame jumped: ${samples.first()}", distance(start, samples.first()) < 0.5f * whole)
        // The colours move in one direction only.
        samples.zipWithNext().forEach { (a, b) -> assertTrue(distance(a, end) >= distance(b, end) - 0.01f) }
        assertEquals(end, samples.last())
    }
}
