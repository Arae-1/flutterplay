// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.playback

import android.net.Uri
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import local.arae.flutterplay.core.AlbumListKind
import local.arae.flutterplay.core.AlbumRow
import local.arae.flutterplay.core.ArtistRow
import local.arae.flutterplay.core.ListFilter
import local.arae.flutterplay.core.PlaylistRow
import local.arae.flutterplay.core.SearchView
import local.arae.flutterplay.core.SongRow
import local.arae.flutterplay.data.CoreSession

/** Top-level browsable tabs exposed by [MediaLibraryTree]. */
enum class TabKind(val id: String, val mediaType: Int) {
    Home("tab:home", MediaMetadata.MEDIA_TYPE_FOLDER_MIXED),
    Albums("tab:albums", MediaMetadata.MEDIA_TYPE_FOLDER_ALBUMS),
    Artists("tab:artists", MediaMetadata.MEDIA_TYPE_FOLDER_ARTISTS),
    Playlists("tab:playlists", MediaMetadata.MEDIA_TYPE_FOLDER_PLAYLISTS),
    Favourites("tab:favourites", MediaMetadata.MEDIA_TYPE_FOLDER_MIXED),
}

/** Optional parent context encoded in a song's media ID so playback starts the full list from that song. */
sealed interface SongContext {
    data object Favourites : SongContext
    data class Album(val albumId: String) : SongContext
    data class Artist(val artistId: String) : SongContext
    data class Playlist(val playlistId: String) : SongContext
}

/** Structured representation of media IDs in the browse tree. */
sealed interface MediaId {
    fun encode(): String

    data object Root : MediaId {
        override fun encode(): String = ROOT_ID
    }

    data class Tab(val kind: TabKind) : MediaId {
        override fun encode(): String = kind.id
    }

    data class Album(val id: String) : MediaId {
        override fun encode(): String = "$PREFIX_ALBUM${escapeId(id)}"
    }

    data class Artist(val id: String) : MediaId {
        override fun encode(): String = "$PREFIX_ARTIST${escapeId(id)}"
    }

    data class Playlist(val id: String) : MediaId {
        override fun encode(): String = "$PREFIX_PLAYLIST${escapeId(id)}"
    }

    data class Song(val id: String, val context: SongContext? = null) : MediaId {
        override fun encode(): String = when (context) {
            null -> "$PREFIX_SONG${escapeId(id)}"
            SongContext.Favourites -> "${PREFIX_SONG}favourites:${escapeId(id)}"
            is SongContext.Album -> "${PREFIX_SONG}album:${escapeId(context.albumId)}:${escapeId(id)}"
            is SongContext.Artist -> "${PREFIX_SONG}artist:${escapeId(context.artistId)}:${escapeId(id)}"
            is SongContext.Playlist -> "${PREFIX_SONG}playlist:${escapeId(context.playlistId)}:${escapeId(id)}"
        }
    }

    companion object {
        const val ROOT_ID = "root"
        private const val PREFIX_ALBUM = "album:"
        private const val PREFIX_ARTIST = "artist:"
        private const val PREFIX_PLAYLIST = "playlist:"
        private const val PREFIX_SONG = "song:"

        fun parse(raw: String): MediaId? = when {
            raw == ROOT_ID -> Root
            raw.startsWith("tab:") -> TabKind.entries.firstOrNull { it.id == raw }?.let(::Tab)
            raw.startsWith(PREFIX_ALBUM) -> raw.removePrefix(PREFIX_ALBUM).takeIf { it.isNotEmpty() }?.let { Album(unescapeId(it)) }
            raw.startsWith(PREFIX_ARTIST) -> raw.removePrefix(PREFIX_ARTIST).takeIf { it.isNotEmpty() }?.let { Artist(unescapeId(it)) }
            raw.startsWith(PREFIX_PLAYLIST) -> raw.removePrefix(PREFIX_PLAYLIST).takeIf { it.isNotEmpty() }?.let { Playlist(unescapeId(it)) }
            raw.startsWith(PREFIX_SONG) -> parseSong(raw.removePrefix(PREFIX_SONG))
            else -> null
        }

        private fun parseSong(rest: String): Song? {
            if (rest.isEmpty()) return null
            if (rest.startsWith("favourites:")) {
                val songId = rest.removePrefix("favourites:")
                return songId.takeIf { it.isNotEmpty() }?.let { Song(unescapeId(it), SongContext.Favourites) }
            }
            for ((prefix, factory) in CONTEXT_PREFIXES) {
                if (rest.startsWith(prefix)) {
                    val afterPrefix = rest.removePrefix(prefix)
                    val sep = afterPrefix.indexOf(':')
                    if (sep > 0 && sep < afterPrefix.length - 1) {
                        val containerId = unescapeId(afterPrefix.substring(0, sep))
                        val songId = unescapeId(afterPrefix.substring(sep + 1))
                        return Song(songId, factory(containerId))
                    }
                    return null
                }
            }
            return Song(unescapeId(rest), null)
        }

        private fun escapeId(value: String): String =
            value.replace("%", "%25").replace(":", "%3A")

        private fun unescapeId(value: String): String = buildString(value.length) {
            var i = 0
            while (i < value.length) {
                if (value[i] == '%' && i + 2 < value.length) {
                    val code = value.substring(i + 1, i + 3)
                    when {
                        code.equals("3A", ignoreCase = true) -> {
                            append(':')
                            i += 3
                            continue
                        }
                        code == "25" -> {
                            append('%')
                            i += 3
                            continue
                        }
                    }
                }
                append(value[i])
                i++
            }
        }

        private val CONTEXT_PREFIXES: List<Pair<String, (String) -> SongContext>> = listOf(
            "album:" to SongContext::Album,
            "artist:" to SongContext::Artist,
            "playlist:" to SongContext::Playlist,
        )
    }
}

/** Display titles for the root and top-level tabs. */
data class TabLabels(
    val root: String = "flutterplay",
    val home: String = "Home",
    val albums: String = "Albums",
    val artists: String = "Artists",
    val playlists: String = "Playlists",
    val favourites: String = "Favourites",
) {
    fun titleOf(kind: TabKind): String = when (kind) {
        TabKind.Home -> home
        TabKind.Albums -> albums
        TabKind.Artists -> artists
        TabKind.Playlists -> playlists
        TabKind.Favourites -> favourites
    }
}

/** Abstraction over [CoreSession] so [MediaLibraryTree] can be unit-tested on the JVM. */
internal interface LibrarySource {
    fun visible(filter: ListFilter): ListFilter
    suspend fun homeAlbums(kind: AlbumListKind): List<AlbumRow>
    suspend fun albums(filter: ListFilter, offset: Int, limit: Int): List<AlbumRow>
    suspend fun artists(filter: ListFilter, offset: Int, limit: Int): List<ArtistRow>
    suspend fun playlists(filter: ListFilter, offset: Int, limit: Int): List<PlaylistRow>
    suspend fun songs(filter: ListFilter, offset: Int, limit: Int): List<SongRow>
    suspend fun album(id: String): AlbumRow?
    suspend fun artist(id: String): ArtistRow?
    suspend fun playlist(id: String): PlaylistRow?
    suspend fun search(query: String): SearchView
    suspend fun playList(filter: ListFilter, row: Int)
    fun playSongs(songIds: List<String>, start: Int)
    fun currentQueueSong(songId: String): SongRow?
}

internal class CoreLibrarySource(private val core: CoreSession) : LibrarySource {
    override fun visible(filter: ListFilter): ListFilter = core.visible(filter)
    override suspend fun homeAlbums(kind: AlbumListKind): List<AlbumRow> = core.library.homeAlbums(kind)
    override suspend fun albums(filter: ListFilter, offset: Int, limit: Int): List<AlbumRow> =
        core.library.albums(filter, offset, limit).rows

    override suspend fun artists(filter: ListFilter, offset: Int, limit: Int): List<ArtistRow> =
        core.library.artists(filter, offset, limit).rows

    override suspend fun playlists(filter: ListFilter, offset: Int, limit: Int): List<PlaylistRow> =
        core.library.playlists(filter, offset, limit).rows

    override suspend fun songs(filter: ListFilter, offset: Int, limit: Int): List<SongRow> =
        core.library.songs(filter, offset, limit).rows

    override suspend fun album(id: String): AlbumRow? = core.library.album(id)
    override suspend fun artist(id: String): ArtistRow? = core.library.artist(id)
    override suspend fun playlist(id: String): PlaylistRow? = core.library.playlist(id)
    override suspend fun search(query: String): SearchView = core.library.search(query, null)
    override suspend fun playList(filter: ListFilter, row: Int) = core.library.playList(filter, row)
    override fun playSongs(songIds: List<String>, start: Int) = core.library.playSongs(songIds, start.toUInt())
    override fun currentQueueSong(songId: String): SongRow? =
        core.queue.value.firstOrNull { it.song.id == songId }?.song
}

/**
 * Builds the Media3 browse tree and routes browse/search playback requests to the Rust core.
 * All list queries apply [LibrarySource.visible] so offline mode filtering is respected.
 */
class MediaLibraryTree internal constructor(
    private val source: LibrarySource,
    private val labels: TabLabels = TabLabels(),
    private val coverUriOf: (String) -> Uri? = ::defaultCoverUri,
) {
    constructor(core: CoreSession, labels: TabLabels = TabLabels()) : this(
        source = CoreLibrarySource(core),
        labels = labels,
    )

    fun getLibraryRoot(): MediaItem = browsableItem(
        mediaId = MediaId.Root.encode(),
        title = labels.root,
        mediaType = MediaMetadata.MEDIA_TYPE_FOLDER_MIXED,
    )

    suspend fun getChildren(parentId: String, page: Int, pageSize: Int): List<MediaItem>? {
        if (page < 0 || pageSize <= 0) return emptyList()
        val parsed = MediaId.parse(parentId) ?: return null
        val offset = page * pageSize
        return when (parsed) {
            MediaId.Root -> paginate(TabKind.entries.map(::tabItem), page, pageSize)
            is MediaId.Tab -> when (parsed.kind) {
                TabKind.Home -> homeAlbumItems(page, pageSize)
                TabKind.Albums -> source.albums(source.visible(ListFilter()), offset, pageSize).map(::albumItem)
                TabKind.Artists -> source.artists(source.visible(ListFilter()), offset, pageSize).map(::artistItem)
                TabKind.Playlists -> source.playlists(source.visible(ListFilter()), offset, pageSize).map(::playlistItem)
                TabKind.Favourites -> source.songs(source.visible(ListFilter(starredOnly = true)), offset, pageSize)
                    .map { songItem(it, SongContext.Favourites) }
            }
            is MediaId.Album -> source.songs(source.visible(ListFilter(albumId = parsed.id)), offset, pageSize)
                .map { songItem(it, SongContext.Album(parsed.id)) }
            is MediaId.Artist -> source.albums(source.visible(ListFilter(artistId = parsed.id)), offset, pageSize)
                .map(::albumItem)
            is MediaId.Playlist -> source.songs(source.visible(ListFilter(playlistId = parsed.id)), offset, pageSize)
                .map { songItem(it, SongContext.Playlist(parsed.id)) }
            is MediaId.Song -> null
        }
    }

    suspend fun getItem(mediaId: String): MediaItem? = when (val parsed = MediaId.parse(mediaId)) {
        null -> null
        MediaId.Root -> getLibraryRoot()
        is MediaId.Tab -> tabItem(parsed.kind)
        is MediaId.Album -> source.album(parsed.id)?.let(::albumItem)
        is MediaId.Artist -> source.artist(parsed.id)?.let(::artistItem)
        is MediaId.Playlist -> source.playlist(parsed.id)?.let(::playlistItem)
        is MediaId.Song -> resolveSong(parsed)?.let { songItem(it, parsed.context) }
    }

    suspend fun search(query: String): Int {
        if (query.isBlank()) return 0
        val result = source.search(query)
        return result.artists.size + result.albums.size + result.songs.size
    }

    suspend fun getSearchResult(query: String, page: Int, pageSize: Int): List<MediaItem> {
        if (query.isBlank() || page < 0 || pageSize <= 0) return emptyList()
        val result = source.search(query)
        val all = buildList {
            result.artists.forEach { add(artistItem(it)) }
            result.albums.forEach { add(albumItem(it)) }
            result.songs.forEach { add(songItem(it, context = null)) }
        }
        return paginate(all, page, pageSize)
    }

    suspend fun playMediaItem(mediaId: String): Boolean {
        return when (val parsed = MediaId.parse(mediaId)) {
            null, MediaId.Root -> false
            is MediaId.Tab -> when (parsed.kind) {
                TabKind.Favourites -> {
                    source.playList(source.visible(ListFilter(starredOnly = true)), 0)
                    true
                }
                else -> false
            }
            is MediaId.Album -> {
                source.playList(source.visible(ListFilter(albumId = parsed.id)), 0)
                true
            }
            is MediaId.Artist -> {
                source.playList(source.visible(ListFilter(artistId = parsed.id)), 0)
                true
            }
            is MediaId.Playlist -> {
                source.playList(source.visible(ListFilter(playlistId = parsed.id)), 0)
                true
            }
            is MediaId.Song -> playSong(parsed)
        }
    }

    suspend fun playSearch(query: String): Boolean {
        if (query.isBlank()) return false
        val result = source.search(query)
        val firstSong = result.songs.firstOrNull()
        if (firstSong != null) {
            source.playSongs(listOf(firstSong.id), 0)
            return true
        }
        val firstAlbum = result.albums.firstOrNull()
        if (firstAlbum != null) {
            source.playList(source.visible(ListFilter(albumId = firstAlbum.id)), 0)
            return true
        }
        val firstArtist = result.artists.firstOrNull()
        if (firstArtist != null) {
            source.playList(source.visible(ListFilter(artistId = firstArtist.id)), 0)
            return true
        }
        return false
    }

    private suspend fun playSong(song: MediaId.Song): Boolean {
        val filter = song.context?.let(::contextFilter)
        if (filter != null) {
            val visibleFilter = source.visible(filter)
            val match = findSongInContext(visibleFilter, song.id)
            if (match != null) {
                source.playList(visibleFilter, match.first)
                return true
            }
        }
        source.playSongs(listOf(song.id), 0)
        return true
    }

    private suspend fun resolveSong(song: MediaId.Song): SongRow? {
        val filter = song.context?.let(::contextFilter)
        if (filter != null) {
            findSongInContext(source.visible(filter), song.id)?.let { return it.second }
        }
        return source.currentQueueSong(song.id)
    }

    private suspend fun findSongInContext(filter: ListFilter, songId: String): Pair<Int, SongRow>? {
        var offset = 0
        while (true) {
            val rows = source.songs(filter, offset, CONTEXT_PAGE_SIZE)
            if (rows.isEmpty()) return null
            val localIndex = rows.indexOfFirst { it.id == songId }
            if (localIndex >= 0) return (offset + localIndex) to rows[localIndex]
            if (rows.size < CONTEXT_PAGE_SIZE) return null
            offset += rows.size
        }
    }

    private suspend fun homeAlbumItems(page: Int, pageSize: Int): List<MediaItem> {
        val recent = source.homeAlbums(AlbumListKind.RECENT)
        val newest = source.homeAlbums(AlbumListKind.NEWEST)
        val merged = LinkedHashMap<String, AlbumRow>()
        for (album in recent) merged.putIfAbsent(album.id, album)
        for (album in newest) merged.putIfAbsent(album.id, album)
        return paginate(merged.values.map(::albumItem), page, pageSize)
    }

    private fun tabItem(kind: TabKind): MediaItem = browsableItem(
        mediaId = kind.id,
        title = labels.titleOf(kind),
        mediaType = kind.mediaType,
    )

    private fun albumItem(album: AlbumRow): MediaItem {
        val metadata = MediaMetadata.Builder()
            .setTitle(album.name)
            .setArtist(album.artistName)
            .setArtworkUri(coverUriOf(album.coverArtId))
            .setIsBrowsable(true)
            .setIsPlayable(true)
            .setMediaType(MediaMetadata.MEDIA_TYPE_ALBUM)
            .build()
        return MediaItem.Builder()
            .setMediaId(MediaId.Album(album.id).encode())
            .setMediaMetadata(metadata)
            .build()
    }

    private fun artistItem(artist: ArtistRow): MediaItem {
        val metadata = MediaMetadata.Builder()
            .setTitle(artist.name)
            .setArtworkUri(coverUriOf(artist.coverArtId))
            .setIsBrowsable(true)
            .setIsPlayable(true)
            .setMediaType(MediaMetadata.MEDIA_TYPE_ARTIST)
            .build()
        return MediaItem.Builder()
            .setMediaId(MediaId.Artist(artist.id).encode())
            .setMediaMetadata(metadata)
            .build()
    }

    private fun playlistItem(playlist: PlaylistRow): MediaItem {
        val metadata = MediaMetadata.Builder()
            .setTitle(playlist.name)
            .setArtworkUri(coverUriOf(playlist.coverArtId))
            .setIsBrowsable(true)
            .setIsPlayable(true)
            .setMediaType(MediaMetadata.MEDIA_TYPE_PLAYLIST)
            .build()
        return MediaItem.Builder()
            .setMediaId(MediaId.Playlist(playlist.id).encode())
            .setMediaMetadata(metadata)
            .build()
    }

    private fun songItem(song: SongRow, context: SongContext?): MediaItem {
        val metadata = MediaMetadata.Builder()
            .setTitle(song.title)
            .setArtist(song.artistName)
            .setAlbumTitle(song.albumName)
            .setTrackNumber(song.trackNumber.takeIf { it > 0 })
            .setDurationMs(song.durationMs.takeIf { it > 0L })
            .setArtworkUri(coverUriOf(song.coverArtId))
            .setIsBrowsable(false)
            .setIsPlayable(true)
            .setMediaType(MediaMetadata.MEDIA_TYPE_MUSIC)
            .build()
        return MediaItem.Builder()
            .setMediaId(MediaId.Song(song.id, context).encode())
            .setMediaMetadata(metadata)
            .build()
    }

    private fun browsableItem(mediaId: String, title: String, mediaType: Int): MediaItem {
        val metadata = MediaMetadata.Builder()
            .setTitle(title)
            .setIsBrowsable(true)
            .setIsPlayable(false)
            .setMediaType(mediaType)
            .build()
        return MediaItem.Builder()
            .setMediaId(mediaId)
            .setMediaMetadata(metadata)
            .build()
    }

    private fun contextFilter(context: SongContext): ListFilter = when (context) {
        SongContext.Favourites -> ListFilter(starredOnly = true)
        is SongContext.Album -> ListFilter(albumId = context.albumId)
        is SongContext.Artist -> ListFilter(artistId = context.artistId)
        is SongContext.Playlist -> ListFilter(playlistId = context.playlistId)
    }

    private fun <T> paginate(items: List<T>, page: Int, pageSize: Int): List<T> {
        val from = page * pageSize
        if (from >= items.size) return emptyList()
        val to = (from + pageSize).coerceAtMost(items.size)
        return items.subList(from, to)
    }

    private companion object {
        const val CONTEXT_PAGE_SIZE = 500
    }
}

private fun defaultCoverUri(coverArtId: String): Uri? =
    coverArtId.takeIf { it.isNotEmpty() }?.let { Uri.fromParts(COVER_URI_SCHEME, it, null) }
