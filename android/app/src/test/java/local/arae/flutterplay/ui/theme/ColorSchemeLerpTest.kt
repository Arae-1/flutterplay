// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.theme

import androidx.compose.material3.ColorScheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.ui.graphics.Color
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class ColorSchemeLerpTest {
    private val light = lightColorScheme()
    private val dark = darkColorScheme()

    /** Every role of the scheme as a number, read through the getters of the class, so a role that the function misses shows up. */
    private fun roles(scheme: ColorScheme): Map<String, Long> =
        ColorScheme::class.java.methods
            .filter { it.name.startsWith("get") && it.parameterCount == 0 && it.returnType == java.lang.Long.TYPE }
            .associate { it.name to (it.invoke(scheme) as Long) }

    @Test
    fun theSchemeHasManyRoles() {
        assertTrue(roles(light).size >= 40)
    }

    @Test
    fun theEndsAreTheTwoSchemes() {
        assertEquals(roles(light), roles(light.lerp(dark, 0f)))
        assertEquals(roles(dark), roles(light.lerp(dark, 1f)))
    }

    @Test
    fun everyRoleMovesInTheMiddle() {
        val middle = roles(light.lerp(dark, 0.5f))
        val start = roles(light)
        val end = roles(dark)
        for ((name, value) in middle) {
            if (start.getValue(name) != end.getValue(name)) {
                assertNotEquals("$name did not move", start.getValue(name), value)
                assertNotEquals("$name did not move", end.getValue(name), value)
            }
        }
    }

    @Test
    fun theFractionStaysInsideTheRange() {
        assertEquals(roles(dark), roles(light.lerp(dark, 1.5f)))
        assertEquals(roles(light), roles(light.lerp(dark, -0.5f)))
        assertTrue(light.lerp(dark, 0.5f).primary != Color.Unspecified)
    }
}
