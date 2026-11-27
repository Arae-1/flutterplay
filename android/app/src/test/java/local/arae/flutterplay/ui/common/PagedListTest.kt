// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.common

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
        var sectionCalls = 0

        suspend fun load(offset: Int, limit: Int): ListPage<Int> {
            calls += offset to limit
            if (failNext) {
                failNext = false
                error("The core failed.")
            }
            return ListPage((offset until minOf(offset + limit, total)).toList(), total)
        }

        suspend fun sections(): List<Section> {
            sectionCalls++
            return listOf(Section("A", 0), Section("B", 40))
        }
    }

    private fun TestScope.list(
        source: Source,
        pageSize: Int = 10,
        withSections: Boolean = false,
        maxCachedPages: Int = 12,
    ) = PagedList(
        this,
        pageSize,
        if (withSections) source::sections else null,
        StandardTestDispatcher(testScheduler),
        maxCachedPages = maxCachedPages,
    ) { offset, limit -> source.load(offset, limit) }

    @Test
    fun theFirstPageLoadsAtOnceAndTheListKnowsAllRows() = runTest(StandardTestDispatcher()) {
        val list = list(Source(25))
        assertNull(list.total)
        assertEquals(0, list.count)
        advanceUntilIdle()
        assertEquals(25, list.count)
        assertEquals(0, list[0])
        assertEquals(9, list[9])
        assertNull(list[10])
        assertNull(list[24])
        assertFalse(list.loading)
    }

    @Test
    fun aRequestFarFromTheStartLoadsOnlyThePagesAroundTheRow() = runTest(StandardTestDispatcher()) {
        val source = Source(3000)
        val list = list(source, pageSize = 100)
        advanceUntilIdle()
        list.request(2400)
        advanceUntilIdle()
        assertEquals(2400, list[2400])
        assertEquals(2499, list[2499])
        assertNull(list[2200])
        assertNull(list[1000])
        // The row is at the start of its page, so the page before it loads too.
        assertEquals(setOf(0 to 100, 2300 to 100, 2400 to 100), source.calls.toSet())
    }

    @Test
    fun aRowNearTheEdgeOfAPageLoadsTheNeighbourPageToo() = runTest(StandardTestDispatcher()) {
        val source = Source(1000)
        val list = list(source, pageSize = 100)
        advanceUntilIdle()
        list.request(285)
        advanceUntilIdle()
        assertEquals(setOf(0 to 100, 200 to 100, 300 to 100), source.calls.toSet())
        list.request(510)
        advanceUntilIdle()
        assertEquals(510, list[510])
        assertEquals(499, list[499])
    }

    @Test
    fun theScreenNeedsARowThatIsNotLoadedAndANeighbourNearTheEdge() = runTest(StandardTestDispatcher()) {
        val list = list(Source(1000), pageSize = 100)
        advanceUntilIdle()
        assertFalse(list.needs(50))
        assertTrue(list.needs(85))
        assertTrue(list.needs(500))
        list.request(500)
        advanceUntilIdle()
        assertFalse(list.needs(550))
    }

    @Test
    fun aReadThatTheScreenDoesNotNeedAnyMoreStops() = runTest(StandardTestDispatcher()) {
        val gate = CompletableDeferred<Unit>()
        var blockFirstMidLoad = true
        val list = PagedList(
            this,
            pageSize = 100,
            loadDispatcher = StandardTestDispatcher(testScheduler),
        ) { offset, limit ->
            if (offset == 1000 && blockFirstMidLoad) {
                blockFirstMidLoad = false
                gate.await()
            }
            ListPage((offset until minOf(offset + limit, 3000)).toList(), 3000)
        }
        advanceUntilIdle()
        list.request(1050)
        list.request(2550)
        gate.complete(Unit)
        advanceUntilIdle()
        assertNull(list[1050])
        assertEquals(2550, list[2550])
    }

    @Test
    fun theRowsAreTheLoadedPagesFromTheStartWithoutAGap() = runTest(StandardTestDispatcher()) {
        val list = list(Source(35))
        advanceUntilIdle()
        list.request(30)
        advanceUntilIdle()
        assertEquals((0 until 10).toList(), list.rows)
        list.request(15)
        advanceUntilIdle()
        assertEquals((0 until 35).toList(), list.rows)
    }

    @Test
    fun aMovedRowEndsAtItsNewPlaceAcrossAPageEdge() = runTest(StandardTestDispatcher()) {
        val list = list(Source(35))
        advanceUntilIdle()
        list.request(15)
        advanceUntilIdle()
        // Row 8 goes down over the edge of the first page.
        list.move(8, 12)
        assertEquals(listOf(0, 1, 2, 3, 4, 5, 6, 7, 9, 10), (0 until 10).map { list[it] })
        assertEquals(listOf(11, 12, 8, 13), (10 until 14).map { list[it] })
        // The same row goes back up.
        list.move(12, 3)
        assertEquals(listOf(0, 1, 2, 8, 3, 4, 5, 6, 7, 9), (0 until 10).map { list[it] })
        assertEquals(35, list.count)
    }

    @Test
    fun aMoveThatReachesAPageThatIsNotLoadedChangesNothing() = runTest(StandardTestDispatcher()) {
        val list = list(Source(35))
        advanceUntilIdle()
        list.move(2, 25)
        assertEquals((0 until 10).toList(), list.rows)
    }

    @Test
    fun aFailedPageStopsTheListUntilTheUserTriesAgain() = runTest(StandardTestDispatcher()) {
        val source = Source(25).apply { failNext = true }
        val list = list(source)
        advanceUntilIdle()
        assertTrue(list.failed)
        assertEquals(0, list.count)
        list.retry()
        advanceUntilIdle()
        assertFalse(list.failed)
        assertEquals(25, list.count)
        assertEquals(0, list[0])
    }

    @Test
    fun aFailedLaterPageIsReadAgainByRetry() = runTest(StandardTestDispatcher()) {
        val source = Source(100)
        val list = list(source)
        advanceUntilIdle()
        source.failNext = true
        list.request(60)
        advanceUntilIdle()
        assertTrue(list.failed)
        assertNull(list[60])
        list.retry()
        advanceUntilIdle()
        assertEquals(60, list[60])
    }

    @Test
    fun theSectionIndexComesWithTheFirstPage() = runTest(StandardTestDispatcher()) {
        val source = Source(100)
        val list = list(source, withSections = true)
        advanceUntilIdle()
        assertEquals(1, source.sectionCalls)
        assertEquals(102, list.layout.itemCount)
        assertEquals("B", list.layout.letterAt(list.layout.itemOfRow(60)))
    }

    @Test
    fun aResetDropsTheRowsAndTheLateAnswerOfTheOldRead() = runTest(StandardTestDispatcher()) {
        val gate = CompletableDeferred<Unit>()
        var calls = 0
        val list = PagedList(this, 10, loadDispatcher = StandardTestDispatcher(testScheduler)) { offset, limit ->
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
        assertEquals(100, list.count)
    }

    @Test
    fun aRefreshKeepsTheOldRowsUntilTheNewPagesArriveAndThenReplacesThem() = runTest(StandardTestDispatcher()) {
        val source = Source(1000)
        val list = list(source, pageSize = 100)
        advanceUntilIdle()
        list.request(450)
        advanceUntilIdle()
        source.total = 1010
        list.refresh()
        assertEquals(450, list[450])
        assertEquals(1000, list.count)
        advanceUntilIdle()
        assertEquals(1010, list.count)
        assertEquals(450, list[450])
        // The pages that are far from the screen are dropped. They load when the screen needs them.
        assertNull(list[0])
        assertEquals(setOf(300 to 100, 400 to 100, 500 to 100), source.calls.takeLast(3).toSet())
    }

    @Test
    fun aRefreshOfAnEmptyListFillsIt() = runTest(StandardTestDispatcher()) {
        val source = Source(0)
        val list = list(source)
        advanceUntilIdle()
        assertEquals(0, list.count)
        source.total = 5
        list.refresh()
        advanceUntilIdle()
        assertEquals(5, list.count)
        assertEquals(listOf(0, 1, 2, 3, 4), list.rows)
    }

    @Test
    fun aRefreshThatShrinksTheListDropsTheRowsAfterTheEnd() = runTest(StandardTestDispatcher()) {
        val source = Source(300)
        val list = list(source, pageSize = 100)
        advanceUntilIdle()
        list.request(250)
        advanceUntilIdle()
        source.total = 120
        list.refresh()
        advanceUntilIdle()
        assertEquals(120, list.count)
        assertTrue(list.layout.itemCount == 120)
    }

    @Test
    fun distantPagesAreEvictedWhenCacheLimitIsExceeded() = runTest(StandardTestDispatcher()) {
        val source = Source(1000)
        val list = list(source, pageSize = 100, maxCachedPages = 3)
        advanceUntilIdle()
        assertEquals(0, list[0])

        list.request(450)
        advanceUntilIdle()
        assertEquals(450, list[450])

        list.request(850)
        advanceUntilIdle()
        assertEquals(850, list[850])

        list.request(650)
        advanceUntilIdle()
        assertEquals(650, list[650])

        // Total count is preserved while distant page 0 was evicted.
        assertEquals(1000, list.count)
        assertNull(list[0])
        assertTrue(list.needs(0))
    }

    @Test
    fun evictedPagesAreTransparentlyRefetchedWhenRequestedAgain() = runTest(StandardTestDispatcher()) {
        val source = Source(1000)
        val list = list(source, pageSize = 100, maxCachedPages = 3)
        advanceUntilIdle()
        assertEquals(0, list[0])

        // Load pages far away to evict page 0.
        list.request(350)
        advanceUntilIdle()
        list.request(650)
        advanceUntilIdle()
        list.request(950)
        advanceUntilIdle()
        assertNull(list[0])

        val callsBeforeRefetch = source.calls.size
        list.request(50)
        advanceUntilIdle()
        assertEquals(50, list[50])
        assertTrue(source.calls.size > callsBeforeRefetch)
        assertTrue(source.calls.contains(0 to 100))
    }
}
