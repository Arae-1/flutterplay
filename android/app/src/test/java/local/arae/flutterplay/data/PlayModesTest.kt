// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.data

import local.arae.flutterplay.core.ShuffleStyleView
import org.junit.Assert.assertEquals
import org.junit.Test

class PlayModesTest {
    @Test
    fun eachStyleMapsToTheStyleOfTheCoreAndBack() {
        assertEquals(ShuffleStyleView.RANDOM, ShuffleStyle.Random.toCore())
        assertEquals(ShuffleStyleView.BY_ALBUM, ShuffleStyle.ByAlbum.toCore())
        assertEquals(ShuffleStyleView.WEIGHTED, ShuffleStyle.Weighted.toCore())
        for (style in ShuffleStyle.entries) assertEquals(style, style.toCore().toApp())
        assertEquals(ShuffleStyleView.entries.size, ShuffleStyle.entries.size)
    }

    @Test
    fun theDefaultsAreTheDefaultsOfTheCore() {
        val modes = PlayModeSettings()
        assertEquals(ShuffleStyle.Random, modes.shuffleStyle)
        assertEquals(1, modes.repeatCount)
        assertEquals(false, modes.autoContinue)
        assertEquals(true, modes.pitchCorrection)
    }
}
