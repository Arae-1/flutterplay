// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.player

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class SeekGeometryTest {
    // 3 times the density: a line of 330 dp, a stroke of 6 dp, a gap of 16 dp (6 dp each side of a handle of 4 dp).
    private val geometry = SeekGeometry(width = 990f, capRadius = 9f, gap = 48f, handleWidth = 12f)
    private val shares = listOf(0f, 0.001f, 0.01f, 0.05f, 0.25f, 0.5f, 0.75f, 0.95f, 0.999f, 1f)

    @Test
    fun theHandleStaysInsideTheLine() {
        assertEquals(6f, geometry.handleCentre(0f), 0.001f)
        assertEquals(984f, geometry.handleCentre(1f), 0.001f)
    }

    @Test
    fun theGapHasEqualSpaceOnBothSidesOfTheHandle() {
        for (share in shares) {
            val centre = geometry.handleCentre(share)
            assertEquals(24f, centre - geometry.gapStart(share), 0.001f)
            assertEquals(24f, geometry.gapEnd(share) - centre, 0.001f)
        }
    }

    @Test
    fun thePlayedPartNeverGoesPastTheHandle() {
        for (share in shares) {
            val head = geometry.indicatorProgress(share) * 990f
            val handleLeft = geometry.handleCentre(share) - 6f
            // The round end sticks out by the cap radius. A played part with no length is not drawn.
            if (head > 9f) assertTrue("share $share", head + 9f <= handleLeft)
        }
    }

    @Test
    fun theRoundEndOfThePlayedPartIsAtTheStartOfTheGapWhereThePartHasALength() {
        // Before the start of the gap is one cap radius from the left edge, the played part has no length.
        for (share in shares.filter { geometry.gapStart(it) >= 9f }) {
            assertEquals(geometry.gapStart(share), geometry.indicatorProgress(share) * 990f + 9f, 0.01f)
        }
    }

    @Test
    fun theProgressMovesForwardWithTheShare() {
        val values = shares.map { geometry.indicatorProgress(it) }
        assertEquals(values.sorted(), values)
        assertEquals(0f, values.first(), 0f)
    }
}
