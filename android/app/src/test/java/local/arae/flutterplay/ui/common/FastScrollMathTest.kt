// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.common

import org.junit.Assert.assertEquals
import org.junit.Test

class FastScrollMathTest {
    @Test
    fun theThumbIsTheShareOfTheVisibleItemsOfTheTrack() {
        assertEquals(100f, FastScrollMath.thumbLength(track = 1000f, visible = 10, total = 100, minimum = 48f), 0.001f)
    }

    @Test
    fun theThumbOfALongListIsNeverShorterThanTheMinimum() {
        assertEquals(48f, FastScrollMath.thumbLength(track = 1000f, visible = 10, total = 3000, minimum = 48f), 0.001f)
    }

    @Test
    fun theThumbOfAListThatFitsHasTheLengthOfTheTrack() {
        assertEquals(1000f, FastScrollMath.thumbLength(track = 1000f, visible = 10, total = 8, minimum = 48f), 0.001f)
        assertEquals(30f, FastScrollMath.thumbLength(track = 30f, visible = 1, total = 3000, minimum = 48f), 0.001f)
    }

    @Test
    fun theFractionIsZeroAtTheStartAndOneWhenTheLastItemsShow() {
        assertEquals(0f, FastScrollMath.scrollFraction(0, 0f, 10, 100), 0.0001f)
        assertEquals(0.5f, FastScrollMath.scrollFraction(45, 0f, 10, 100), 0.0001f)
        assertEquals(1f, FastScrollMath.scrollFraction(90, 0f, 10, 100), 0.0001f)
        assertEquals(1f, FastScrollMath.scrollFraction(95, 0.5f, 10, 100), 0.0001f)
    }

    @Test
    fun theFractionMovesWithTheScrolledPartOfTheFirstItem() {
        assertEquals(0.505f, FastScrollMath.scrollFraction(45, 0.45f, 10, 100), 0.001f)
    }

    @Test
    fun aListThatFitsHasTheFractionZero() {
        assertEquals(0f, FastScrollMath.scrollFraction(0, 0f, 10, 8), 0f)
    }

    @Test
    fun theThumbTopAndTheFractionAreTheOppositeOfEachOther() {
        val top = FastScrollMath.thumbTop(track = 1000f, thumb = 100f, fraction = 0.8f)
        assertEquals(720f, top, 0.001f)
        assertEquals(0.8f, FastScrollMath.fractionAt(top, 1000f, 100f), 0.0001f)
        assertEquals(0f, FastScrollMath.fractionAt(-5f, 1000f, 100f), 0f)
        assertEquals(1f, FastScrollMath.fractionAt(5000f, 1000f, 100f), 0f)
        assertEquals(0f, FastScrollMath.fractionAt(10f, 100f, 100f), 0f)
    }

    @Test
    fun aDragToEightyPercentOfThreeThousandItemsGoesToTheItemAtEightyPercent() {
        val item = FastScrollMath.targetItem(0.8f, visible = 10, total = 3000)
        assertEquals(2392, item)
    }

    @Test
    fun theEndOfTheTrackIsTheLastItemAndTheStartIsTheFirst() {
        assertEquals(2999, FastScrollMath.targetItem(1f, 10, 3000))
        assertEquals(0, FastScrollMath.targetItem(0f, 10, 3000))
        assertEquals(0, FastScrollMath.targetItem(0.5f, 10, 0))
        assertEquals(0, FastScrollMath.targetItem(-1f, 10, 100))
    }
}
