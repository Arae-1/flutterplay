// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.playback

import androidx.media3.common.MediaMetadata
import kotlinx.coroutines.test.runTest
import local.arae.flutterplay.core.AlbumListKind
import local.arae.flutterplay.core.AlbumRow
import local.arae.flutterplay.core.ArtistRow
import local.arae.flutterplay.core.ListFilter
import local.arae.flutterplay.core.PlaylistRow
import local.arae.flutterplay.core.SearchView
import local.arae.flutterplay.core.SongRow
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class MediaLibraryTreeTest {
    @Test
    fun parseAndEncodeRoundTripsAllIdKinds() {
        val cases = listOf(
            "root" to MediaId.Root,
            "tab:home" to MediaId.Tab(TabKind.Home),
            "tab:albums" to MediaId.Tab(TabKind.Albums),
            "tab:artists" to MediaId.Tab(TabKind.Artists),
            "tab:playlists" to MediaId.Tab(TabKind.Playlists),
            "tab:favourites" to MediaId.Tab(TabKind.Favourites),
            "album:al-1" to MediaId.Album("al-1"),
            "artist:ar-2" to MediaId.Artist("ar-2"),
            "playlist:pl-3" to MediaId.Playlist("pl-3"),
            "song:tr-4" to MediaId.Song("tr-4"),
            "song:favourites:tr-5" to MediaId.Song("tr-5", SongContext.Favourites),
            "song:album:al-1:tr-6" to MediaId.Song("tr-6", SongContext.Album("al-1")),
            "song:artist:ar-2:tr-7" to MediaId.Song("tr-7", SongContext.Artist("ar-2")),
            "song:playlist:pl-3:tr-8" to MediaId.Song("tr-8", SongContext.Playlist("pl-3")),
        )
        for ((raw, expected) in cases) {
            val parsed = MediaId.parse(raw)
            assertEquals(expected, parsed)
            assertEquals(raw, parsed?.encode())
        }
        assertNull(MediaId.parse(""))
        assertNull(MediaId.parse("unknown:1"))
        assertNull(MediaId.parse("album:"))
        assertNull(MediaId.parse("song:"))
        assertNull(MediaId.parse("song:album:al-1:"))
    }

    @Test
    fun rootContainsAllTopLevelTabsAndMetadata() = runTest {
        val tree = MediaLibraryTree(FakeLibrarySource(), TabLabels(), coverUriOf = { null })
        val root = tree.getLibraryRoot()
        assertEquals("root", root.mediaId)
        assertEquals(true, root.mediaMetadata.isBrowsable)
        assertEquals(false, root.mediaMetadata.isPlayable)

        val tabs = tree.getChildren("root", 0, 20)!!
        assertEquals(
            listOf("tab:home", "tab:albums", "tab:artists", "tab:playlists", "tab:favourites"),
            tabs.map { it.mediaId },
        )
        assertTrue(tabs.all { it.mediaMetadata.isBrowsable == true && it.mediaMetadata.isPlayable == false })
    }

    @Test
    fun browseChildrenAppliesOfflineVisibilityAndBuildsMetadata() = runTest {
        val source = FakeLibrarySource(playableOnly = true)
        val tree = MediaLibraryTree(source, TabLabels(), coverUriOf = { null })

        val albums = tree.getChildren("tab:albums", 0, 10)!!
        assertEquals(listOf("album:al-1"), albums.map { it.mediaId })
        assertEquals("Album One", albums[0].mediaMetadata.title)
        assertEquals("Artist One", albums[0].mediaMetadata.artist)
        assertEquals(MediaMetadata.MEDIA_TYPE_ALBUM, albums[0].mediaMetadata.mediaType)
        assertEquals(true, albums[0].mediaMetadata.isBrowsable)
        assertTrue(source.lastFilter?.playableOnly == true)

        val songs = tree.getChildren("album:al-1", 0, 10)!!
        assertEquals(listOf("song:album:al-1:s-1", "song:album:al-1:s-2"), songs.map { it.mediaId })
        assertEquals("Song One", songs[0].mediaMetadata.title)
        assertEquals("Artist One", songs[0].mediaMetadata.artist)
        assertEquals("Album One", songs[0].mediaMetadata.albumTitle)
        assertEquals(1, songs[0].mediaMetadata.trackNumber)
        assertEquals(MediaMetadata.MEDIA_TYPE_MUSIC, songs[0].mediaMetadata.mediaType)
        assertEquals(false, songs[0].mediaMetadata.isBrowsable)
        assertEquals(true, songs[0].mediaMetadata.isPlayable)
    }

    @Test
    fun homeMergesRecentAndNewestWithoutDuplicates() = runTest {
        val source = FakeLibrarySource()
        val tree = MediaLibraryTree(source, TabLabels(), coverUriOf = { null })

        val home = tree.getChildren("tab:home", 0, 10)!!
        assertEquals(listOf("album:al-1", "album:al-2"), home.map { it.mediaId })
    }

    @Test
    fun getItemResolvesContainersAndSongs() = runTest {
        val source = FakeLibrarySource()
        val tree = MediaLibraryTree(source, TabLabels(), coverUriOf = { null })

        assertEquals("Album One", tree.getItem("album:al-1")?.mediaMetadata?.title)
        assertEquals("Artist One", tree.getItem("artist:ar-1")?.mediaMetadata?.title)
        assertEquals("Road Trip", tree.getItem("playlist:pl-1")?.mediaMetadata?.title)
        assertEquals("Song Two", tree.getItem("song:album:al-1:s-2")?.mediaMetadata?.title)
        assertNull(tree.getItem("album:missing"))
        assertNull(tree.getItem("bogus"))
    }

    @Test
    fun searchAndPaginationReturnMatchingResults() = runTest {
        val source = FakeLibrarySource()
        val tree = MediaLibraryTree(source, TabLabels(), coverUriOf = { null })

        assertEquals(3, tree.search("one"))
        val page0 = tree.getSearchResult("one", 0, 2)
        val page1 = tree.getSearchResult("one", 1, 2)
        assertEquals(listOf("artist:ar-1", "album:al-1"), page0.map { it.mediaId })
        assertEquals(listOf("song:s-1"), page1.map { it.mediaId })
        assertEquals(0, tree.search("   "))
    }

    @Test
    fun playMediaItemRoutesContextSongsToPlayListAndStandaloneToPlaySongs() = runTest {
        val source = FakeLibrarySource()
        val tree = MediaLibraryTree(source, TabLabels(), coverUriOf = { null })

        assertTrue(tree.playMediaItem("song:album:al-1:s-2"))
        assertEquals("al-1" to 1, source.playedList)

        assertTrue(tree.playMediaItem("song:s-1"))
        assertEquals(listOf("s-1") to 0, source.playedSongs)

        assertTrue(tree.playMediaItem("playlist:pl-1"))
        assertEquals("pl-1" to 0, source.playedList)

        assertFalse(tree.playMediaItem("root"))
        assertFalse(tree.playMediaItem("tab:albums"))
    }
}

private class FakeLibrarySource(private val playableOnly: Boolean = false) : LibrarySource {
    var lastFilter: ListFilter? = null
    var playedList: Pair<String, Int>? = null
    var playedSongs: Pair<List<String>, Int>? = null

    private val album1 = AlbumRow("al-1", "Album One", "ar-1", "Artist One", 2024, 2, 360_000, "cov-al-1", false, "A")
    private val album2 = AlbumRow("al-2", "Album Two", "ar-1", "Artist One", 2025, 1, 180_000, "cov-al-2", true, "A")
    private val artist1 = ArtistRow("ar-1", "Artist One", 2, "cov-ar-1", false, "A")
    private val playlist1 = PlaylistRow("pl-1", "Road Trip", "arae", true, false, 1, 180_000, "cov-pl-1", "R", false, "", "", true)
    private val song1 = SongRow("s-1", "Song One", "al-1", "Album One", "ar-1", "Artist One", 1, 1, 180_000, "cov-al-1", true, 0, 0, "S")
    private val song2 = SongRow("s-2", "Song Two", "al-1", "Album One", "ar-1", "Artist One", 2, 1, 180_000, "cov-al-1", false, 0, 0, "S")

    override fun visible(filter: ListFilter): ListFilter = filter.copy(playableOnly = playableOnly).also { lastFilter = it }

    override suspend fun homeAlbums(kind: AlbumListKind): List<AlbumRow> = when (kind) {
        AlbumListKind.RECENT -> listOf(album1)
        AlbumListKind.NEWEST -> listOf(album1, album2)
        else -> emptyList()
    }

    override suspend fun albums(filter: ListFilter, offset: Int, limit: Int): List<AlbumRow> {
        lastFilter = filter
        return listOf(album1)
    }

    override suspend fun artists(filter: ListFilter, offset: Int, limit: Int): List<ArtistRow> {
        lastFilter = filter
        return listOf(artist1)
    }

    override suspend fun playlists(filter: ListFilter, offset: Int, limit: Int): List<PlaylistRow> {
        lastFilter = filter
        return listOf(playlist1)
    }

    override suspend fun songs(filter: ListFilter, offset: Int, limit: Int): List<SongRow> {
        lastFilter = filter
        return when {
            filter.albumId == "al-1" -> listOf(song1, song2)
            filter.starredOnly -> listOf(song1)
            filter.playlistId == "pl-1" -> listOf(song1)
            else -> emptyList()
        }
    }

    override suspend fun album(id: String): AlbumRow? = listOf(album1, album2).firstOrNull { it.id == id }
    override suspend fun artist(id: String): ArtistRow? = artist1.takeIf { it.id == id }
    override suspend fun playlist(id: String): PlaylistRow? = playlist1.takeIf { it.id == id }

    override suspend fun search(query: String): SearchView = SearchView(
        artists = listOf(artist1),
        albums = listOf(album1),
        songs = listOf(song1),
    )

    override suspend fun playList(filter: ListFilter, row: Int) {
        lastFilter = filter
        val key = filter.albumId.ifEmpty { filter.playlistId.ifEmpty { filter.artistId } }
        playedList = key to row
    }

    override fun playSongs(songIds: List<String>, start: Int) {
        playedSongs = songIds to start
    }

    override fun currentQueueSong(songId: String): SongRow? = null
}
