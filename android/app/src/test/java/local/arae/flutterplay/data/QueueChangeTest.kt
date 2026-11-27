// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.data

import local.arae.flutterplay.core.QueueChange
import local.arae.flutterplay.core.QueueRow
import local.arae.flutterplay.core.SongRow
import org.junit.Assert.assertEquals
import org.junit.Test

class QueueChangeTest {
    private fun row(id: ULong, title: String = "Song $id") = QueueRow(
        entryId = id,
        song = SongRow(
            id = "s$id", title = title, albumId = "", albumName = "", artistId = "", artistName = "", trackNumber = 0,
            discNumber = 0, durationMs = 0L, coverArtId = "", starred = false, rating = 0, playCount = 0, section = "S",
        ),
        rating = 0, suffix = "", bitRate = 0, year = 0,
    )

    private fun ids(rows: List<QueueRow>) = rows.map { it.entryId.toLong() }

    @Test
    fun theChangesBuildTheQueueInOrder() {
        var queue = QueueChange.Reset(listOf(row(1u), row(2u), row(3u))).applyTo(emptyList())
        queue = QueueChange.Insert(1u, listOf(row(8u), row(9u))).applyTo(queue)
        assertEquals(listOf(1L, 8L, 9L, 2L, 3L), ids(queue))
        queue = QueueChange.Remove(0u, 1u).applyTo(queue)
        assertEquals(listOf(8L, 9L, 2L, 3L), ids(queue))
        queue = QueueChange.Move(0u, 2u, 2u).applyTo(queue)
        assertEquals(listOf(2L, 3L, 8L, 9L), ids(queue))
        queue = QueueChange.Replace(1u, listOf(row(3u, "New"))).applyTo(queue)
        assertEquals("New", queue[1].song.title)
    }

    @Test
    fun aChangeOutsideTheQueueDoesNothing() {
        val queue = listOf(row(1u))
        assertEquals(queue, QueueChange.Remove(3u, 1u).applyTo(queue))
        assertEquals(queue, QueueChange.Move(2u, 0u, 1u).applyTo(queue))
        assertEquals(queue, QueueChange.Replace(4u, listOf(row(2u))).applyTo(queue))
    }
}
