// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.playback

import local.arae.flutterplay.core.PlayerView
import local.arae.flutterplay.core.QueueRow
import local.arae.flutterplay.core.RepeatView
import local.arae.flutterplay.core.ShuffleStyleView
import local.arae.flutterplay.core.SongRow
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class PlaybackTileStateTest {

    private val labels = PlaybackTileLabels(
        defaultLabel = "Flutterplay",
        idleSubtitle = "Not playing",
        unknownTitle = "Unknown title",
        unknownArtist = "Unknown artist",
    )

    @Test
    fun inactiveWithIdleSubtitleWhenPlayerIsNull() {
        val display = resolvePlaybackTileDisplay(player = null, queue = emptyList(), labels = labels)
        assertFalse(display.active)
        assertEquals("Flutterplay", display.label)
        assertEquals("Not playing", display.subtitle)
    }

    @Test
    fun inactiveWithIdleSubtitleWhenNoCurrentEntry() {
        val display = resolvePlaybackTileDisplay(
            player = playerView(playing = false, currentEntryId = 0uL),
            queue = listOf(queueRow(entryId = 1uL, song = songRow())),
            labels = labels,
        )
        assertFalse(display.active)
        assertEquals("Not playing", display.subtitle)
    }

    @Test
    fun activeWithSongTitleAndArtistWhenPlaying() {
        val display = resolvePlaybackTileDisplay(
            player = playerView(playing = true, currentEntryId = 5uL),
            queue = listOf(
                queueRow(entryId = 5uL, song = songRow(title = "Midnight", artist = "Echoes")),
            ),
            labels = labels,
        )
        assertTrue(display.active)
        assertEquals("Flutterplay", display.label)
        assertEquals("Midnight · Echoes", display.subtitle)
    }

    @Test
    fun inactiveWithSongTitleAndArtistWhenPaused() {
        val display = resolvePlaybackTileDisplay(
            player = playerView(playing = false, currentEntryId = 5uL),
            queue = listOf(
                queueRow(entryId = 5uL, song = songRow(title = "Midnight", artist = "Echoes")),
            ),
            labels = labels,
        )
        assertFalse(display.active)
        assertEquals("Midnight · Echoes", display.subtitle)
    }

    @Test
    fun usesFallbackLabelsWhenTitleOrArtistIsBlank() {
        val display = resolvePlaybackTileDisplay(
            player = playerView(playing = true, currentEntryId = 9uL),
            queue = listOf(
                queueRow(entryId = 9uL, song = songRow(title = "  ", artist = "")),
            ),
            labels = labels,
        )
        assertTrue(display.active)
        assertEquals("Unknown title · Unknown artist", display.subtitle)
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
        coverArtId = "cov-1",
        starred = false,
        rating = 0,
        playCount = 0,
        section = "S",
    )
}
