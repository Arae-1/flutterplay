// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.data

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class SeekHoldTest {
    private val ms = 1_000_000L

    @Test
    fun withoutASeekTheSampleShows() {
        assertEquals(5_000L, SeekHold().shown(5_000L, 0L))
    }

    @Test
    fun staleSamplesAfterASeekShowTheTarget() {
        val hold = SeekHold()
        hold.begin(40_000L, 1_000 * ms)
        // The player still reports the old position: the song was at 5 s and the old sample moves forward.
        assertEquals(40_000L, hold.shown(5_000L, 1_010 * ms))
        assertEquals(40_000L, hold.shown(5_250L, 1_260 * ms))
        assertEquals(40_000L, hold.target)
    }

    @Test
    fun aSeekBackwardAlsoHoldsTheTarget() {
        val hold = SeekHold()
        hold.begin(2_000L, 1_000 * ms)
        assertEquals(2_000L, hold.shown(50_000L, 1_100 * ms))
    }

    @Test
    fun aSampleNearTheTargetEndsTheHold() {
        val hold = SeekHold()
        hold.begin(40_000L, 1_000 * ms)
        assertEquals(40_100L, hold.shown(40_100L, 1_300 * ms))
        assertNull(hold.target)
        assertEquals(40_350L, hold.shown(40_350L, 1_550 * ms))
    }

    @Test
    fun theShownPositionNeverGoesBelowTheTargetWhenTheHoldEnds() {
        val hold = SeekHold()
        hold.begin(40_000L, 1_000 * ms)
        // A sample a little before the target is inside the step. The shown position stays at the target.
        assertEquals(40_000L, hold.shown(39_800L, 1_300 * ms))
        assertNull(hold.target)
    }

    @Test
    fun theTimeoutEndsTheHold() {
        val hold = SeekHold()
        hold.begin(40_000L, 1_000 * ms)
        assertEquals(40_000L, hold.shown(5_000L, 2_400 * ms))
        // The player never reported the target (for example a seek that failed). After 1.5 s the real position shows again.
        assertEquals(5_000L, hold.shown(5_000L, 2_500 * ms))
        assertNull(hold.target)
    }

    @Test
    fun aNewSeekReplacesTheTarget() {
        val hold = SeekHold()
        hold.begin(40_000L, 1_000 * ms)
        hold.begin(10_000L, 1_200 * ms)
        assertEquals(10_000L, hold.shown(40_000L, 1_300 * ms))
    }
}
