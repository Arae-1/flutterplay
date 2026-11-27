// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.player

import local.arae.flutterplay.core.PlayerView
import local.arae.flutterplay.core.RepeatView
import local.arae.flutterplay.core.ShuffleStyleView
import org.junit.Assert.assertEquals
import org.junit.Test

class PlayModeChipsTest {
    private fun player(
        shuffle: Boolean = false,
        repeat: RepeatView = RepeatView.OFF,
        style: ShuffleStyleView = ShuffleStyleView.RANDOM,
        stop: Boolean = false,
        similar: Boolean = false,
    ) = PlayerView(
        playing = false, loading = false, currentEntryId = 0uL, queueIndex = null, positionMs = 0L, positionClockNs = 0L,
        durationMs = 0L, speed = 1.0, hasNext = false, shuffle = shuffle, repeat = repeat, shuffleStyle = style,
        crossfadeSeconds = 0, repeatCount = 1, stopAfterCurrent = stop, autoContinue = similar, pitchCorrection = true, error = null,
    )

    @Test
    fun noModeGivesNoChip() {
        assertEquals(false, player().hasModeChip())
        // The style and the count have no chip while the shuffle or the repeat mode One is off.
        assertEquals(false, player(style = ShuffleStyleView.BY_ALBUM).hasModeChip())
        assertEquals(false, player(repeat = RepeatView.ALL).hasModeChip())
    }

    @Test
    fun eachModeThatIsOnGivesAChip() {
        assertEquals(true, player(stop = true).hasModeChip())
        assertEquals(true, player(similar = true).hasModeChip())
        assertEquals(true, player(repeat = RepeatView.ONE).hasModeChip())
        assertEquals(true, player(shuffle = true, style = ShuffleStyleView.WEIGHTED).hasModeChip())
        // The default style shows no chip: the key of the shuffle shows the mode.
        assertEquals(false, player(shuffle = true).hasModeChip())
    }
}
