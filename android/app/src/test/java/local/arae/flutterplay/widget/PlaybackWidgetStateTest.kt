// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.widget

import local.arae.flutterplay.core.PlayerView
import local.arae.flutterplay.core.QueueRow
import local.arae.flutterplay.core.RepeatView
import local.arae.flutterplay.core.ShuffleStyleView
import local.arae.flutterplay.core.SongRow
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class PlaybackWidgetStateTest {

    private val labels = WidgetLabels(
        idleTitle = "Nothing playing",
        idleSubtitle = "Flutterplay",
        unknownTitle = "Unknown title",
        unknownArtist = "Unknown artist",
    )

    @Test
    fun idleWhenPlayerIsNull() {
        val state = resolveWidgetState(player = null, queue = emptyList(), labels = labels)
        assertEquals("Nothing playing", state.title)
        assertEquals("Flutterplay", state.subtitle)
        assertEquals("", state.coverArtId)
        assertFalse(state.isPlaying)
        assertFalse(state.hasSong)
    }

    @Test
    fun idleWhenCurrentEntryIdIsZero() {
        val player = playerView(playing = false, currentEntryId = 0uL)
        val queue = listOf(queueRow(entryId = 1uL, song = songRow()))
        val state = resolveWidgetState(player = player, queue = queue, labels = labels)
        assertEquals("Nothing playing", state.title)
        assertEquals("Flutterplay", state.subtitle)
        assertFalse(state.hasSong)
    }

    @Test
    fun showsMatchingSongMetadataAndPlayingState() {
        val player = playerView(playing = true, currentEntryId = 42uL)
        val queue = listOf(
            queueRow(entryId = 41uL, song = songRow(id = "s1", title = "Other", artist = "Someone")),
            queueRow(entryId = 42uL, song = songRow(id = "s2", title = "Track Two", artist = "Artist B", coverArtId = "cov-42")),
        )
        val state = resolveWidgetState(player = player, queue = queue, labels = labels)
        assertEquals("Track Two", state.title)
        assertEquals("Artist B", state.subtitle)
        assertEquals("cov-42", state.coverArtId)
        assertTrue(state.isPlaying)
        assertTrue(state.hasSong)
    }

    @Test
    fun fallsBackToUnknownLabelsWhenSongFieldsAreBlank() {
        val player = playerView(playing = false, currentEntryId = 7uL)
        val queue = listOf(
            queueRow(entryId = 7uL, song = songRow(title = "  ", artist = "")),
        )
        val state = resolveWidgetState(player = player, queue = queue, labels = labels)
        assertEquals("Unknown title", state.title)
        assertEquals("Unknown artist", state.subtitle)
        assertFalse(state.isPlaying)
        assertTrue(state.hasSong)
    }

    @Test
    fun scaleToMaxDimensionPreservesSmallAndScalesLarge() {
        assertEquals(128 to 128, scaleToMaxDimension(128, 128, 256))
        assertEquals(256 to 128, scaleToMaxDimension(512, 256, 256))
        assertEquals(128 to 256, scaleToMaxDimension(256, 512, 256))
        assertEquals(0 to 0, scaleToMaxDimension(0, 100, 256))
    }

    private fun playerView(playing: Boolean, currentEntryId: ULong): PlayerView = PlayerView(
        playing = playing,
        loading = false,
        currentEntryId = currentEntryId,
        queueIndex = null,
        positionMs = 0L,
        positionClockNs = 0L,
        durationMs = 180_000L,
        speed = 1.0,
        hasNext = false,
        shuffle = false,
        repeat = RepeatView.OFF,
        shuffleStyle = ShuffleStyleView.RANDOM,
        crossfadeSeconds = 0,
        repeatCount = 1,
        stopAfterCurrent = false,
        autoContinue = false,
        pitchCorrection = true,
        error = null,
    )

    private fun queueRow(entryId: ULong, song: SongRow): QueueRow = QueueRow(
        entryId = entryId,
        song = song,
        rating = 0,
        suffix = "flac",
        bitRate = 1000,
        year = 2024,
    )

    private fun songRow(
        id: String = "s1",
        title: String = "Song",
        artist: String = "Artist",
        coverArtId: String = "cov-1",
    ): SongRow = SongRow(
        id = id,
        title = title,
        albumId = "alb-1",
        albumName = "Album",
        artistId = "art-1",
        artistName = artist,
        trackNumber = 1,
        discNumber = 1,
        durationMs = 180_000L,
        coverArtId = coverArtId,
        starred = false,
        rating = 0,
        playCount = 0,
        section = "S",
    )
}
