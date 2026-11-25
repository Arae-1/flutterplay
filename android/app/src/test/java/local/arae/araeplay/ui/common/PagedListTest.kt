// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay.ui.common

import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class PagedListTest {
    /** A list of [total] numbers. The calls log their ranges. */
    private class Source(var total: Int) {
        val calls = mutableListOf<Pair<Int, Int>>()
        var failNext = false

        suspend fun load(offset: Int, limit: Int): ListPage<Int> {
            calls += offset to limit
            if (failNext) {
                failNext = false
                error("The core failed.")
            }
            return ListPage((offset until minOf(offset + limit, total)).toList(), total)
        }
    }

    private fun TestScope.list(source: Source, pageSize: Int = 10) =
        PagedList(this, pageSize) { offset, limit -> source.load(offset, limit) }

    @Test
    fun theFirstPageLoadsAtOnce() = runTest(StandardTestDispatcher()) {
        val source = Source(25)
        val list = list(source)
        assertNull(list.total)
        advanceUntilIdle()
        assertEquals((0 until 10).toList(), list.rows)
        assertEquals(25, list.total)
        assertFalse(list.loading)
    }

    @Test
    fun theNextPagesLoadUntilTheListIsComplete() = runTest(StandardTestDispatcher()) {
        val source = Source(25)
        val list = list(source)
        advanceUntilIdle()
        list.loadMore()
        advanceUntilIdle()
        list.loadMore()
        advanceUntilIdle()
        assertEquals((0 until 25).toList(), list.rows)
        assertTrue(list.complete)
        list.loadMore()
        advanceUntilIdle()
        assertEquals(listOf(0 to 10, 10 to 10, 20 to 10), source.calls)
    }

    @Test
    fun aRowNearTheEndIsNearTheEndAndARowAtTheStartIsNot() = runTest(StandardTestDispatcher()) {
        val list = list(Source(1000), pageSize = 100)
        advanceUntilIdle()
        assertFalse(list.isNearEnd(10))
        assertTrue(list.isNearEnd(85))
    }

    @Test
    fun aFailedPageStopsTheListUntilTheUserTriesAgain() = runTest(StandardTestDispatcher()) {
        val source = Source(25).apply { failNext = true }
        val list = list(source)
        advanceUntilIdle()
        assertTrue(list.failed)
        assertTrue(list.rows.isEmpty())
        list.loadMore()
        advanceUntilIdle()
        assertEquals(1, source.calls.size)
        list.retry()
        advanceUntilIdle()
        assertFalse(list.failed)
        assertEquals(10, list.rows.size)
    }

    @Test
    fun aResetDropsTheRowsAndTheLateAnswerOfTheOldRead() = runTest(StandardTestDispatcher()) {
        val gate = CompletableDeferred<Unit>()
        var calls = 0
        val list = PagedList(this, 10) { offset, limit ->
            if (calls++ == 0) gate.await()
            ListPage((offset until offset + limit).map { "call$calls-$it" }, 100)
        }
        advanceUntilIdle()
        list.reset()
        advanceUntilIdle()
        gate.complete(Unit)
        advanceUntilIdle()
        assertEquals(10, list.rows.size)
        assertTrue(list.rows.all { it.startsWith("call2") })
    }

    @Test
    fun aRefreshReplacesTheRowsThatTheScreenHas() = runTest(StandardTestDispatcher()) {
        val source = Source(25)
        val list = list(source)
        advanceUntilIdle()
        list.loadMore()
        advanceUntilIdle()
        source.total = 27
        list.refresh()
        advanceUntilIdle()
        assertEquals(20, source.calls.last().second)
        assertEquals(20, list.rows.size)
        assertEquals(27, list.total)
        assertFalse(list.complete)
    }

    @Test
    fun aRefreshOfAnEmptyListReadsOnePage() = runTest(StandardTestDispatcher()) {
        val source = Source(0)
        val list = list(source)
        advanceUntilIdle()
        assertTrue(list.rows.isEmpty())
        source.total = 5
        list.refresh()
        advanceUntilIdle()
        assertEquals(5, list.rows.size)
    }
}
