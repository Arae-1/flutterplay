// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.common

import kotlinx.coroutines.test.runTest
import local.arae.flutterplay.core.ListFilter
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SelectionStateTest {
    @Test
    fun startsInactiveAndEmpty() {
        val state = SelectionState<String>()
        assertFalse(state.active)
        assertEquals(0, state.count)
        assertTrue(state.selected.isEmpty())
        assertFalse(state.isSelected("a"))
    }

    @Test
    fun holdEntersSelectionModeAndSelectsItem() {
        val state = SelectionState<String>()
        state.onLongClick("a").invoke()
        assertTrue(state.active)
        assertEquals(setOf("a"), state.selected)
        assertTrue(state.isSelected("a"))
    }

    @Test
    fun tapTogglesInSelectionModeAndRunsNormalActionOtherwise() {
        val state = SelectionState<String>()
        var normalClicks = 0

        state.onClick("a") { normalClicks++ }.invoke()
        assertEquals(1, normalClicks)
        assertFalse(state.active)

        state.onLongClick("a").invoke()
        state.onClick("b") { normalClicks++ }.invoke()
        assertEquals(1, normalClicks)
        assertEquals(setOf("a", "b"), state.selected)

        state.onClick("a") { normalClicks++ }.invoke()
        assertEquals(setOf("b"), state.selected)

        state.onClick("b") { normalClicks++ }.invoke()
        assertFalse(state.active)
        assertEquals(0, state.count)
    }

    @Test
    fun toggleAddsAndRemovesKeys() {
        val state = SelectionState<Int>()
        state.toggle(1)
        state.toggle(2)
        assertEquals(setOf(1, 2), state.selected)

        state.toggle(1)
        assertEquals(setOf(2), state.selected)

        state.toggle(2)
        assertFalse(state.active)
    }

    @Test
    fun selectIsIdempotent() {
        val state = SelectionState<String>()
        state.select("x")
        state.select("x")
        assertEquals(setOf("x"), state.selected)
        assertEquals(1, state.count)
    }

    @Test
    fun selectAllAndClearUpdateSelection() {
        val state = SelectionState<String>()
        state.selectAll(listOf("a", "b", "c", "b"))
        assertTrue(state.active)
        assertEquals(setOf("a", "b", "c"), state.selected)
        assertEquals(3, state.count)

        state.clear()
        assertFalse(state.active)
        assertTrue(state.selected.isEmpty())
    }

    @Test
    fun allItemsStarredRequiresNonEmptyAndAllTrue() {
        assertFalse(allItemsStarred(emptyList<Boolean>()) { it })
        assertFalse(allItemsStarred(listOf(true, false)) { it })
        assertTrue(allItemsStarred(listOf(true, true)) { it })
    }

    @Test
    fun allIdsPinnedRequiresNonEmptyAndAllPresent() {
        assertFalse(allIdsPinned(emptyList(), setOf("a")))
        assertFalse(allIdsPinned(listOf("a", "b"), setOf("a")))
        assertTrue(allIdsPinned(listOf("a", "b"), setOf("a", "b", "c")))
    }

    @Test
    fun indicesToRemoveDescendingDeduplicatesAndSortsDescending() {
        assertEquals(listOf(5, 3, 1, 0), indicesToRemoveDescending(listOf(1, 5, 0, 3, 1)))
        assertEquals(emptyList<Int>(), indicesToRemoveDescending(emptyList()))
    }

    @Test
    fun collectSongIdsPreservesFilterOrder() = runTest {
        val filters = listOf(ListFilter(albumId = "a1"), ListFilter(albumId = "a2"))
        val collected = collectSongIds(filters) { filter ->
            when (filter.albumId) {
                "a1" -> listOf("s1", "s2")
                "a2" -> listOf("s3")
                else -> emptyList()
            }
        }
        assertEquals(listOf("s1", "s2", "s3"), collected)
    }
}
