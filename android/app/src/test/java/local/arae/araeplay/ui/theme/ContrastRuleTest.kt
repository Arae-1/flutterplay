// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay.ui.theme

import androidx.compose.material3.ColorScheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.ui.graphics.Color
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class ContrastRuleTest {
    @Test
    fun theRatioOfBlackAndWhiteIs21() {
        assertEquals(21.0, ContrastRule.ratio(Color.Black, Color.White), 0.01)
        assertEquals(1.0, ContrastRule.ratio(Color.White, Color.White), 0.0)
    }

    @Test
    fun aPairBelowTheLimitIsAFailure() {
        val scheme = lightColorScheme(onPrimary = Color(0xFF777777), primary = Color(0xFF888888))
        assertTrue(ContrastRule.failures(scheme).any { it.startsWith("onPrimary on primary") })
    }

    @Test
    fun theLightSchemeMeetsTheRule() = assertNoFailures(lightColorScheme())

    @Test
    fun theDarkSchemeMeetsTheRule() = assertNoFailures(darkColorScheme())

    @Test
    fun thePureBlackSchemeMeetsTheRule() = assertNoFailures(darkColorScheme().pureBlack())

    @Test
    fun thePureBlackContainersStayLighterThanTheSurface() {
        val scheme = darkColorScheme().pureBlack()
        assertEquals(Color.Black, scheme.surface)
        val containers = listOf(
            scheme.surfaceContainerLow,
            scheme.surfaceContainer,
            scheme.surfaceContainerHigh,
            scheme.surfaceContainerHighest,
        )
        containers.zipWithNext().forEach { (darker, lighter) ->
            assertTrue(ContrastRule.ratio(lighter, Color.Black) >= ContrastRule.ratio(darker, Color.Black))
        }
        assertTrue(containers.last() != Color.Black)
    }

    private fun assertNoFailures(scheme: ColorScheme) {
        assertEquals(emptyList<String>(), ContrastRule.failures(scheme))
    }
}
