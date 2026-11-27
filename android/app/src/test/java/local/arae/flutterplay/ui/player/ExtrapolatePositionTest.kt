// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.player

import org.junit.Assert.assertEquals
import org.junit.Test

class ExtrapolatePositionTest {
    private val ms = 1_000_000L

    @Test
    fun aFreshSampleMovesForwardWhilePlaying() {
        assertEquals(5_200L, extrapolatePosition(5_000L, 10_000 * ms, 10_200 * ms, playing = true, speed = 1.0, durationMs = 60_000L))
    }

    @Test
    fun theSpeedScalesTheElapsedTime() {
        assertEquals(5_400L, extrapolatePosition(5_000L, 10_000 * ms, 10_200 * ms, playing = true, speed = 2.0, durationMs = 60_000L))
    }

    @Test
    fun aPausedSongKeepsItsPosition() {
        assertEquals(5_000L, extrapolatePosition(5_000L, 10_000 * ms, 10_200 * ms, playing = false, speed = 1.0, durationMs = 60_000L))
    }

    @Test
    fun anOldSampleDoesNotJumpOverThePause() {
        // The song stood still for 30 seconds. The core says "playing" before the player sends a new sample.
        assertEquals(5_000L, extrapolatePosition(5_000L, 10_000 * ms, 40_000 * ms, playing = true, speed = 1.0, durationMs = 60_000L))
    }

    @Test
    fun noSampleClockKeepsThePosition() {
        assertEquals(5_000L, extrapolatePosition(5_000L, 0L, 40_000 * ms, playing = true, speed = 1.0, durationMs = 60_000L))
    }

    @Test
    fun theEndOfTheSongIsTheLimit() {
        assertEquals(60_000L, extrapolatePosition(59_900L, 10_000 * ms, 10_500 * ms, playing = true, speed = 1.0, durationMs = 60_000L))
    }
}
