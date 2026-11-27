// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.detail

import local.arae.flutterplay.core.ArtistInfoResult
import local.arae.flutterplay.core.ArtistRow
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ArtistInfoPolicyTest {
    private fun emptyInfo(fetchedAtMs: Long = 0L) = ArtistInfoResult(
        biography = "",
        lastFmUrl = "",
        musicbrainzId = "",
        similarArtists = emptyList(),
        fetchedAtMs = fetchedAtMs,
    )

    @Test
    fun refreshRunsOnlyWhenOnlineAndMissingOrExpired() {
        val now = 1_000_000_000_000L
        assertFalse(shouldRefreshArtistInfo(emptyInfo(0L), isOnline = false, nowMs = now))
        assertTrue(shouldRefreshArtistInfo(emptyInfo(0L), isOnline = true, nowMs = now))
        assertFalse(shouldRefreshArtistInfo(emptyInfo(now - ARTIST_INFO_LIFETIME_MS + 1L), isOnline = true, nowMs = now))
        assertTrue(shouldRefreshArtistInfo(emptyInfo(now - ARTIST_INFO_LIFETIME_MS), isOnline = true, nowMs = now))
    }

    @Test
    fun hasContentReflectsAnyNonEmptyField() {
        assertFalse(emptyInfo(123L).hasContent())
        assertTrue(emptyInfo().copy(biography = "Bio").hasContent())
        assertTrue(emptyInfo().copy(lastFmUrl = "https://last.fm/music/Test").hasContent())
        assertTrue(emptyInfo().copy(musicbrainzId = "mbid-1").hasContent())
        assertTrue(
            emptyInfo().copy(
                similarArtists = listOf(ArtistRow("a1", "Similar", 2, "", false, "S")),
            ).hasContent(),
        )
    }
}
