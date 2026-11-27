// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.player

import local.arae.flutterplay.core.QueueRow
import local.arae.flutterplay.core.SongRow
import org.junit.Assert.assertEquals
import org.junit.Test

class QueueOrderTest {
    private fun row(id: ULong) = QueueRow(
        entryId = id,
        song = SongRow(
            id = "s$id", title = "Song $id", albumId = "", albumName = "", artistId = "", artistName = "", trackNumber = 0,
            discNumber = 0, durationMs = 0L, coverArtId = "", starred = false, rating = 0, playCount = 0, section = "S",
        ),
        rating = 0, suffix = "", bitRate = 0, year = 0,
    )

    private val queue = (1uL..5uL).map(::row)

    private fun ids(rows: List<QueueRow>) = rows.map { it.entryId.toLong() }

    @Test
    fun theUpNextListFollowsTheOrderOfTheCore() {
        val rows = upNextRows(queue, listOf(4uL, 2uL, 5uL, 3uL), currentId = 1uL, shuffle = true)
        assertEquals(listOf(4L, 2L, 5L, 3L), ids(rows))
    }

    @Test
    fun withoutAnOrderTheRowsAfterTheCurrentRowAreTheFallback() {
        assertEquals(listOf(3L, 4L, 5L), ids(upNextRows(queue, emptyList(), currentId = 2uL, shuffle = false)))
    }

    @Test
    fun theLastSongOfAShuffledQueueHasNoSongAfterIt() {
        // The core sends an empty order. The rows after the current row in list order have played already.
        assertEquals(emptyList<Long>(), ids(upNextRows(queue, emptyList(), currentId = 2uL, shuffle = true)))
    }

    @Test
    fun thePanelShowsTheListOrderWithoutTheShuffle() {
        assertEquals(listOf(1L, 2L, 3L, 4L, 5L), ids(panelRows(queue, listOf(4uL, 2uL), currentId = 1uL, shuffle = false)))
    }

    @Test
    fun thePanelShowsTheCurrentSongAndThePlayOrderWithTheShuffle() {
        val rows = panelRows(queue, listOf(4uL, 2uL, 5uL, 3uL), currentId = 1uL, shuffle = true)
        assertEquals(listOf(1L, 4L, 2L, 5L, 3L), ids(rows))
    }

    @Test
    fun thePanelKeepsTheListWhenNoSongIsCurrent() {
        assertEquals(listOf(1L, 2L, 3L, 4L, 5L), ids(panelRows(queue, emptyList(), currentId = 0uL, shuffle = true)))
    }

    @Test
    fun computeQueueStartTimesAccumulatesRemainingAndDurations() {
        val starts = computeQueueStartTimes(
            nowMs = 1_000_000L,
            remainingMs = 30_000L,
            durationsMs = listOf(120_000L, 60_000L, 180_000L),
        )
        assertEquals(listOf(1_030_000L, 1_150_000L, 1_210_000L), starts)
    }
}
