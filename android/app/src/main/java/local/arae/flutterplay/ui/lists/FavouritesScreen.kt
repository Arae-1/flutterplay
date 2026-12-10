// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.lists

import local.arae.flutterplay.ui.common.LocalSettings
import local.arae.flutterplay.ui.common.itemMotion
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlinx.coroutines.launch
import local.arae.flutterplay.core.MarkKind
import local.arae.flutterplay.core.PinKindView
import local.arae.flutterplay.ui.common.LocalCore
import local.arae.flutterplay.ui.common.SelectionBackHandler
import local.arae.flutterplay.ui.common.SelectionBar
import local.arae.flutterplay.ui.common.allItemsStarred
import local.arae.flutterplay.ui.common.batchFavourite
import local.arae.flutterplay.ui.common.batchPin
import local.arae.flutterplay.ui.common.rememberPagedSelection
import local.arae.flutterplay.ui.common.rememberSelectionState
import local.arae.flutterplay.ui.player.LocalPlaybackActions
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import local.arae.flutterplay.R
import local.arae.flutterplay.ui.common.ListTag
import local.arae.flutterplay.core.ListFilter
import local.arae.flutterplay.data.CoreSession
import local.arae.flutterplay.ui.common.DIMMED_ALPHA
import local.arae.flutterplay.ui.common.FastScrollMinRows
import local.arae.flutterplay.ui.common.FastScrollbar
import local.arae.flutterplay.ui.common.ListPage
import local.arae.flutterplay.ui.common.ListRow
import local.arae.flutterplay.ui.common.ListRowPlaceholder
import local.arae.flutterplay.ui.common.PageEffect
import local.arae.flutterplay.ui.common.PagedList
import local.arae.flutterplay.ui.common.PagedListStatus
import local.arae.flutterplay.ui.common.RowCover
import local.arae.flutterplay.ui.common.ScreenMargin
import local.arae.flutterplay.ui.common.ScreenTitle
import local.arae.flutterplay.ui.common.SongListRow
import local.arae.flutterplay.ui.common.TopRow
import local.arae.flutterplay.ui.common.bottomListPadding
import local.arae.flutterplay.ui.common.countText
import local.arae.flutterplay.ui.common.reloadOnLibraryChange
import local.arae.flutterplay.ui.common.rememberSyncing

/** The starred artists, albums, and songs. They show in this order, as in Navidrome. */
class FavouritesViewModel(private val core: CoreSession) : ViewModel() {
    private val starred = ListFilter(starredOnly = true)

    var refreshing by mutableStateOf(false)
        private set

    val artists = PagedList(viewModelScope) { offset, limit ->
        core.library.artists(core.visible(starred), offset, limit).let { ListPage(it.rows, it.total) }
    }
    val albums = PagedList(viewModelScope) { offset, limit ->
        core.library.albums(core.visible(starred), offset, limit).let { ListPage(it.rows, it.total) }
    }
    val songs = PagedList(viewModelScope) { offset, limit ->
        core.library.songs(core.visible(starred), offset, limit).let { ListPage(it.rows, it.total) }
    }

    init {
        reloadOnLibraryChange(core) {
            artists.refresh()
            albums.refresh()
            songs.refresh()
        }
    }

    fun refresh() {
        if (refreshing) return
        refreshing = true
        viewModelScope.launch {
            try {
                if (core.syncLibraryAndWait(rescan = false)) {
                    artists.refresh()
                    albums.refresh()
                    songs.refresh()
                }
            } finally {
                refreshing = false
            }
        }
    }
}

private sealed interface FavKey {
    data class Artist(val id: String) : FavKey
    data class Album(val id: String) : FavKey
    data class Song(val id: String) : FavKey
}

@Composable
fun FavouritesScreen(
    model: FavouritesViewModel,
    onBack: () -> Unit,
    onArtist: (String) -> Unit,
    onAlbum: (String) -> Unit,
    onSong: (local.arae.flutterplay.core.SongRow) -> Unit,
) {
    val core = LocalCore.current
    val actions = LocalPlaybackActions.current
    val scope = rememberCoroutineScope()
    val pinMap by core.pinMap.collectAsStateWithLifecycle()
    val selection = rememberSelectionState<FavKey>()
    SelectionBackHandler(selection)

    val artistsSelection = rememberPagedSelection(model.artists, selection) { _, item -> FavKey.Artist(item.id) }
    val albumsSelection = rememberPagedSelection(model.albums, selection) { _, item -> FavKey.Album(item.id) }
    val songsSelection = rememberPagedSelection(model.songs, selection) { _, item -> FavKey.Song(item.id) }

    val selectedArtists = remember(model.artists.count, selection.selected) { artistsSelection.items }
    val selectedAlbums = remember(model.albums.count, selection.selected) { albumsSelection.items }
    val selectedSongs = remember(model.songs.count, selection.selected) { songsSelection.items }

    suspend fun resolveSongIds(): List<String> {
        val artistIds = selectedArtists.flatMap {
            runCatching { core.library.songIds(core.visible(ListFilter(artistId = it.id))) }.getOrDefault(emptyList())
        }
        val albumIds = selectedAlbums.flatMap {
            runCatching { core.library.songIds(core.visible(ListFilter(albumId = it.id))) }.getOrDefault(emptyList())
        }
        return artistIds + albumIds + selectedSongs.map { it.id }
    }

    val pinnableItems = remember(selectedAlbums, selectedSongs) {
        selectedAlbums.map { PinKindView.ALBUM to it.id } + selectedSongs.map { PinKindView.SONG to it.id }
    }
    val allFavStarred = remember(selectedArtists, selectedAlbums, selectedSongs) {
        (selectedArtists.isNotEmpty() || selectedAlbums.isNotEmpty() || selectedSongs.isNotEmpty()) &&
            selectedArtists.all { it.starred } &&
            selectedAlbums.all { it.starred } &&
            selectedSongs.all { it.starred }
    }
    val favTitle = stringResource(R.string.tab_favourites)

    Column(modifier = Modifier.fillMaxSize()) {
        if (selection.active) {
            SelectionBar(
                count = selection.count,
                onClear = selection::clear,
                onSelectAll = {
                    scope.launch {
                        val keys = artistsSelection.cacheItems(model.artists.allItems()) +
                            albumsSelection.cacheItems(model.albums.allItems()) +
                            songsSelection.cacheItems(model.songs.allItems())
                        selection.selectAll(keys)
                    }
                },
                onPlay = {
                    scope.launch {
                        val ids = resolveSongIds()
                        if (ids.isNotEmpty()) actions.playSongs(ids, 0, sourceLabel = favTitle)
                    }
                    selection.clear()
                },
                onPlayNext = {
                    scope.launch {
                        val ids = resolveSongIds()
                        if (ids.isNotEmpty()) actions.playNext(ids)
                    }
                    selection.clear()
                },
                onAddToQueue = {
                    scope.launch {
                        val ids = resolveSongIds()
                        if (ids.isNotEmpty()) actions.addToQueue(ids)
                    }
                    selection.clear()
                },
                onAddToPlaylist = {
                    scope.launch {
                        val ids = resolveSongIds()
                        if (ids.isNotEmpty()) actions.pickPlaylist(ids)
                    }
                    selection.clear()
                },
                favouriteState = allFavStarred,
                onToggleFavourite = {
                    val target = !allFavStarred
                    batchFavourite(actions, MarkKind.ARTIST, selectedArtists.map { it.id }, target)
                    batchFavourite(actions, MarkKind.ALBUM, selectedAlbums.map { it.id }, target)
                    batchFavourite(actions, MarkKind.SONG, selectedSongs.map { it.id }, target)
                    selection.clear()
                },
                pinState = if (pinnableItems.isNotEmpty()) pinnableItems.all { it in pinMap } else null,
                onTogglePin = if (pinnableItems.isNotEmpty()) {
                    {
                        batchPin(core, pinnableItems, pinMap)
                        selection.clear()
                    }
                } else {
                    null
                },
            )
        } else {
            TopRow(onBack = onBack)
        }
        val lists = listOf(model.artists, model.albums, model.songs)
        val empty = lists.all { it.count == 0 }
        val totalRows = model.artists.count + model.albums.count + model.songs.count
        val listState = rememberSaveable("favourites", saver = LazyListState.Saver) { LazyListState() }
        PullToRefreshBox(
            isRefreshing = model.refreshing,
            onRefresh = model::refresh,
            modifier = Modifier.weight(1f).fillMaxSize(),
        ) {
        LazyColumn(state = listState, contentPadding = bottomListPadding(), modifier = Modifier.fillMaxSize().testTag(ListTag)) {
            item(key = "title") { ScreenTitle(title = favTitle) }
            if (model.artists.count > 0) {
                item(key = "artists-header") { SectionTitle(stringResource(R.string.title_artists)) }
                items(model.artists.count, key = { "artist-$it" }) { index ->
                    PageEffect(model.artists, index)
                    val artist = model.artists[index] ?: return@items ListRowPlaceholder(itemMotion())
                    val showArtistImages = LocalSettings.current.showArtistImages
                    val key = FavKey.Artist(artist.id)
                    ListRow(
                        title = artist.name,
                        subtitle = countText(R.plurals.count_albums, artist.albumCount),
                        selected = selection.isSelected(key),
                        onClick = selection.onClick(key) { onArtist(artist.id) },
                        onLongClick = selection.onLongClick(key),
                        leading = { RowCover(if (showArtistImages) artist.coverArtId else "") },
                        modifier = itemMotion(),
                    )
                }
            }
            if (model.albums.count > 0) {
                item(key = "albums-header") { SectionTitle(stringResource(R.string.title_albums)) }
                items(model.albums.count, key = { "album-$it" }) { index ->
                    PageEffect(model.albums, index)
                    val album = model.albums[index] ?: return@items ListRowPlaceholder(itemMotion())
                    val key = FavKey.Album(album.id)
                    ListRow(
                        title = album.name,
                        subtitle = albumSubtitle(album),
                        selected = selection.isSelected(key),
                        onClick = selection.onClick(key) { onAlbum(album.id) },
                        onLongClick = selection.onLongClick(key),
                        leading = { RowCover(album.coverArtId) },
                        modifier = itemMotion(),
                    )
                }
            }
            if (model.songs.count > 0) {
                item(key = "songs-header") { SectionTitle(stringResource(R.string.title_songs)) }
                items(model.songs.count, key = { "song-$it" }) { index ->
                    PageEffect(model.songs, index)
                    val song = model.songs[index] ?: return@items ListRowPlaceholder(itemMotion())
                    val key = FavKey.Song(song.id)
                    SongListRow(
                        song = song,
                        subtitle = song.artistName,
                        selected = selection.isSelected(key),
                        onClick = selection.onClick(key) { onSong(song) },
                        onLongClick = selection.onLongClick(key),
                        onGoToArtist = { onArtist(song.artistId) },
                        modifier = itemMotion(),
                    )
                }
            }
            if (empty) {
                item(key = "status") {
                    PagedListStatus(model.songs, rememberSyncing(), stringResource(R.string.empty_favourites))
                }
            }
        }
        if (totalRows > FastScrollMinRows) FastScrollbar(state = listState)
        }
    }
}

@Composable
private fun SectionTitle(text: String) {
    Text(
        text = text,
        style = MaterialTheme.typography.titleLarge,
        color = MaterialTheme.colorScheme.onSurface,
        modifier = Modifier.padding(start = ScreenMargin, end = ScreenMargin, top = 24.dp, bottom = 8.dp),
    )
}
