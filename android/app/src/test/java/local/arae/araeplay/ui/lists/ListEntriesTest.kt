// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay.ui.lists

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class ListEntriesTest {
    private data class Row(val id: String, val section: String)

    private fun rows(vararg sections: String) = sections.mapIndexed { index, section -> Row("r$index", section) }

    private fun entriesOf(rows: List<Row>, sections: Boolean = true) = listEntries(rows, sections) { it.section }

    private fun keysOf(entries: List<ListEntry<Row>>) = entries.map { it.key { row -> row.id } }

    @Test
    fun aHeaderIsEmittedOnlyWhenTheSectionChanges() {
        val entries = entriesOf(rows("A", "A", "B", "B", "B", "C"))
        assertEquals(
            listOf(
                ListEntry.Letter("A", 0), ListEntry.Item(Row("r0", "A"), 0), ListEntry.Item(Row("r1", "A"), 1),
                ListEntry.Letter("B", 2), ListEntry.Item(Row("r2", "B"), 2), ListEntry.Item(Row("r3", "B"), 3),
                ListEntry.Item(Row("r4", "B"), 4),
                ListEntry.Letter("C", 5), ListEntry.Item(Row("r5", "C"), 5),
            ),
            entries,
        )
    }

    @Test
    fun aLetterThatRepeatsNonContiguouslyGetsAHeaderOfItsOwnAndAUniqueKey() {
        // An artist with the sort name "Cash, Johnny" sorts among the C rows, but its section is J.
        val entries = entriesOf(rows("C", "C", "J", "C", "C"))
        val headers = entries.filterIsInstance<ListEntry.Letter>()
        assertEquals(listOf("C", "J", "C"), headers.map { it.letter })
        assertEquals(listOf(0, 2, 3), headers.map { it.index })
    }

    @Test
    fun theKeysOfAListAreUniqueWhenALetterRepeats() {
        val keys = keysOf(entriesOf(rows("C", "C", "J", "C", "C", "#", "#", "C")))
        assertEquals(keys.size, keys.toSet().size)
    }

    @Test
    fun theKeysOfAListWithoutSectionsAreTheIdsOfTheRows() {
        val entries = entriesOf(rows("C", "C", "J"), sections = false)
        assertTrue(entries.all { it is ListEntry.Item })
        assertEquals(listOf("r0", "r1", "r2"), keysOf(entries))
    }

    @Test
    fun aListOfThreeThousandRowsWithRepeatingLettersHasUniqueKeys() {
        val letters = listOf("A", "B", "C", "#", "J")
        val rows = (0 until 3000).map { Row("r$it", letters[(it / 7) % letters.size]) }
        val keys = keysOf(entriesOf(rows))
        assertEquals(keys.size, keys.toSet().size)
    }
}
