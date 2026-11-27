// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.common

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ListLayoutTest {
    private val layout = ListLayout(rowCount = 6, sections = listOf(Section("A", 0), Section("B", 2), Section("C", 5)))

    @Test
    fun aHeaderIsAnItemBeforeTheFirstRowOfItsSection() {
        // Items: A r0 r1 B r2 r3 r4 C r5
        assertEquals(9, layout.itemCount)
        assertEquals(listOf(0, -1, -1, 1, -1, -1, -1, 2, -1), (0 until 9).map { layout.headerAt(it) })
        assertEquals(listOf(0, 1, 2, 3, 4, 5), listOf(1, 2, 4, 5, 6, 8).map { layout.rowAt(it) })
    }

    @Test
    fun aRowAndItsItemMapToEachOther() {
        for (row in 0 until 6) assertEquals(row, layout.rowAt(layout.itemOfRow(row)))
        assertEquals(listOf(1, 2, 4, 5, 6, 8), (0 until 6).map { layout.itemOfRow(it) })
    }

    @Test
    fun theLetterOfAnItemIsTheLetterOfItsSection() {
        assertEquals(listOf("A", "A", "A", "B", "B", "B", "B", "C", "C"), (0 until 9).map { layout.letterAt(it) })
    }

    @Test
    fun aListWithoutSectionsHasOnlyRowsAndNoLetter() {
        val plain = ListLayout(rowCount = 4)
        assertEquals(4, plain.itemCount)
        assertEquals(-1, plain.headerAt(0))
        assertEquals(3, plain.rowAt(3))
        assertEquals(2, plain.itemOfRow(2))
        assertNull(plain.letterAt(2))
    }

    @Test
    fun anEmptyListHasNoItems() {
        assertEquals(0, ListLayout(0).itemCount)
        assertEquals(0, ListLayout(0, listOf(Section("A", 0))).itemCount)
    }

    @Test
    fun aSectionThatStartsAfterTheEndIsLeftOut() {
        val stale = ListLayout(rowCount = 3, sections = listOf(Section("A", 0), Section("Z", 3), Section("Y", 40)))
        assertEquals(listOf("A"), stale.sections.map { it.letter })
        assertEquals(4, stale.itemCount)
    }

    @Test
    fun aLetterThatComesTwiceMakesTwoHeaders() {
        val twice = ListLayout(rowCount = 3, sections = listOf(Section("#", 0), Section("A", 1), Section("#", 2)))
        assertEquals(6, twice.itemCount)
        assertEquals(listOf("#", "#", "A", "A", "#", "#"), (0 until 6).map { twice.letterAt(it) })
    }

    @Test
    fun theKeysOfAListAreUnique() {
        val big = ListLayout(rowCount = 3000, sections = (0 until 26).map { Section(('A' + it).toString(), it * 115) })
        val keys = (0 until big.itemCount).map { big.key(it) }
        assertEquals(big.itemCount, keys.toSet().size)
        assertTrue(keys.any { it is String })
        assertEquals(1, big.key(2))
    }
}
