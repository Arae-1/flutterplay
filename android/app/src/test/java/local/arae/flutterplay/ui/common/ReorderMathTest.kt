// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.common

import org.junit.Assert.assertEquals
import org.junit.Assert.assertSame
import org.junit.Test

class ReorderMathTest {
    @Test
    fun aDragMovesTheRowsThatItCoversAndRoundsToTheNearestRow() {
        assertEquals(0, rowsMoved(0f, 72f))
        assertEquals(0, rowsMoved(35f, 72f))
        assertEquals(1, rowsMoved(37f, 72f))
        assertEquals(2, rowsMoved(150f, 72f))
        assertEquals(-1, rowsMoved(-40f, 72f))
        assertEquals(-3, rowsMoved(-216f, 72f))
    }

    @Test
    fun aRowWithNoHeightMovesNoRows() {
        assertEquals(0, rowsMoved(100f, 0f))
    }

    @Test
    fun theTargetRowStaysInsideTheList() {
        assertEquals(4, targetRow(from = 2, rows = 2, count = 10))
        assertEquals(0, targetRow(from = 2, rows = -5, count = 10))
        assertEquals(9, targetRow(from = 8, rows = 5, count = 10))
        assertEquals(0, targetRow(from = 0, rows = 3, count = 0))
    }

    @Test
    fun anItemEndsAtTheTargetAndTheOthersKeepTheirOrder() {
        val list = listOf("a", "b", "c", "d", "e")
        assertEquals(listOf("a", "c", "d", "b", "e"), list.moved(1, 3))
        assertEquals(listOf("c", "a", "b", "d", "e"), list.moved(2, 0))
        assertEquals(listOf("a", "b", "c", "e", "d"), list.moved(3, 4))
    }

    @Test
    fun aMoveThatChangesNothingKeepsTheList() {
        val list = listOf("a", "b", "c")
        assertSame(list, list.moved(1, 1))
        assertSame(list, list.moved(-1, 1))
        assertSame(list, list.moved(0, 3))
    }
}
