// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.detail

import local.arae.flutterplay.ui.common.PressShapes
import local.arae.flutterplay.ui.common.MenuEntry
import local.arae.flutterplay.ui.common.nowPlayingState
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.draw.clip
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.launch
import local.arae.flutterplay.R
import local.arae.flutterplay.ui.common.LocalCore
import local.arae.flutterplay.ui.common.SelectionBackHandler
import local.arae.flutterplay.ui.common.SelectionBar
import local.arae.flutterplay.ui.common.allIdsPinned
import local.arae.flutterplay.ui.common.allItemsStarred
import local.arae.flutterplay.ui.common.batchFavourite
import local.arae.flutterplay.ui.common.batchPin
import local.arae.flutterplay.ui.common.rememberSelectionState
import local.arae.flutterplay.ui.common.emptyText
import local.arae.flutterplay.ui.common.ListTag
import local.arae.flutterplay.core.AlbumRow
import local.arae.flutterplay.core.ListFilter
import local.arae.flutterplay.core.MarkKind
import local.arae.flutterplay.core.OfflineKindView
import local.arae.flutterplay.core.PinKindView
import local.arae.flutterplay.ui.player.LocalPlaybackActions
import local.arae.flutterplay.ui.player.LocalPlaybackFacts
import local.arae.flutterplay.core.SongRow
import local.arae.flutterplay.data.CoreSession
import local.arae.flutterplay.data.DeviceDownloader
import local.arae.flutterplay.ui.common.ListLoading
import local.arae.flutterplay.ui.common.ListMessage
import local.arae.flutterplay.ui.common.FastScrollMinRows
import local.arae.flutterplay.ui.common.FastScrollbar
import local.arae.flutterplay.ui.common.detailScrollPadding
import local.arae.flutterplay.ui.common.ListPage
import local.arae.flutterplay.ui.common.PagedList
import local.arae.flutterplay.ui.common.OfflineStateIcon
import local.arae.flutterplay.ui.common.PagedListStatus
import local.arae.flutterplay.ui.common.rememberSongMark
import local.arae.flutterplay.ui.common.PressSurface
import local.arae.flutterplay.ui.common.RowPressedRadius
import local.arae.flutterplay.ui.common.RowRadius
import local.arae.flutterplay.ui.common.ScreenMargin
import local.arae.flutterplay.ui.common.SongMenu
import local.arae.flutterplay.ui.common.bottomListPadding
import local.arae.flutterplay.ui.common.countText
import local.arae.flutterplay.ui.common.formatDuration
import local.arae.flutterplay.ui.common.reloadOnLibraryChange
import local.arae.flutterplay.ui.common.rememberSyncing

/** The album and its songs. */
class AlbumDetailViewModel(private val core: CoreSession, val id: String) : ViewModel() {
    var album: AlbumRow? by mutableStateOf(null)
        private set

    /** The core read the cache and has no album with this id. */
    var missing: Boolean by mutableStateOf(false)
        private set

    var refreshing: Boolean by mutableStateOf(false)
        private set

    // The disc headers need all songs of the album, so one page holds the whole album.
    val songs = PagedList(viewModelScope, pageSize = ALBUM_PAGE_SIZE) { offset, limit ->
        core.library.songs(core.visible(ListFilter(albumId = id)), offset, limit).let { ListPage(it.rows, it.total) }
    }

    init {
        loadAlbum()
        reloadOnLibraryChange(core) {
            loadAlbum()
            songs.refresh()
        }
    }

    fun refresh() {
        if (refreshing) return
        refreshing = true
        viewModelScope.launch {
            try {
                if (core.syncLibraryAndWait(rescan = false)) {
                    loadAlbum()
                    songs.refresh()
                }
            } finally {
                refreshing = false
            }
        }
    }

    private fun loadAlbum() {
        viewModelScope.launch {
            runCatching { core.library.album(id) }.onSuccess {
                album = it
                missing = it == null
            }
        }
    }
}

/** The most songs of an album that one page reads. */
private const val ALBUM_PAGE_SIZE = 1000

/** A row of the song list of an album: a header of a disc, or a song. */
private sealed interface AlbumEntry {
    data class Disc(val number: Int, val index: Int) : AlbumEntry
    data class Song(val row: SongRow, val index: Int) : AlbumEntry
}

private fun albumEntries(songs: List<SongRow>): List<AlbumEntry> {
    val manyDiscs = songs.any { it.discNumber > 1 }
    val entries = ArrayList<AlbumEntry>(songs.size)
    var disc = -1
    songs.forEachIndexed { index, song ->
        if (manyDiscs && song.discNumber != disc) entries += AlbumEntry.Disc(song.discNumber, index)
        disc = song.discNumber
        entries += AlbumEntry.Song(song, index)
    }
    return entries
}

@Composable
fun AlbumDetailScreen(
    model: AlbumDetailViewModel,
    onBack: () -> Unit,
    onArtist: (String) -> Unit,
) {
    val album = model.album
    val core = LocalCore.current
    val context = LocalContext.current
    val offline by core.offline.collectAsStateWithLifecycle()
    val actions = LocalPlaybackActions.current
    val songs = model.songs
    val entries = remember(songs.rows) { albumEntries(songs.rows) }
    val state = rememberLazyListState()
    val pinMap by core.pinMap.collectAsStateWithLifecycle()
    val selection = rememberSelectionState<String>()
    SelectionBackHandler(selection)
    val selectedSongs = remember(songs.rows, selection.selected) { songs.rows.filter { it.id in selection.selected } }
    val selectedSongIds = remember(selectedSongs) { selectedSongs.map { it.id } }
    val pinnedSongIds = remember(pinMap) { pinMap.keys.filter { it.first == PinKindView.SONG }.map { it.second }.toSet() }
    DetailPullToRefreshBox(
        isRefreshing = model.refreshing,
        onRefresh = model::refresh,
        modifier = Modifier.fillMaxSize(),
    ) {
    LazyColumn(state = state, contentPadding = bottomListPadding(), modifier = Modifier.fillMaxSize().testTag(ListTag)) {
        item(key = "hero") {
            DetailHero(coverArtId = album?.coverArtId.orEmpty(), onBack = onBack) {
                HeroMenu(
                    listOf(
                        MenuEntry(
                            text = stringResource(R.string.song_add_to_playlist),
                            enabled = songs.rows.isNotEmpty(),
                            onClick = { actions.pickListPlaylist(ListFilter(albumId = model.id)) },
                        ),
                        MenuEntry(
                            text = stringResource(R.string.mode_play_similar),
                            enabled = songs.rows.isNotEmpty(),
                            onClick = { songs.rows.firstOrNull()?.let { actions.playSimilar(it.id, sourceLabel = album?.name) } },
                        ),
                        MenuEntry(
                            text = stringResource(R.string.song_go_to_artist),
                            enabled = !album?.artistId.isNullOrEmpty(),
                            onClick = { album?.let { onArtist(it.artistId) } },
                        ),
                        MenuEntry(
                            text = stringResource(R.string.action_save_to_downloads),
                            enabled = songs.rows.isNotEmpty() && offline.kind == OfflineKindView.ONLINE,
                            onClick = { DeviceDownloader.saveToDownloads(context, core, PinKindView.ALBUM, model.id) },
                        ),
                    ),
                )
            }
        }
        if (album != null) {
            item(key = "title") {
                DetailTitle(
                    title = album.name,
                    meta = metaLine(
                        album.artistName,
                        album.year.takeIf { it > 0 }?.toString(),
                        countText(R.plurals.count_songs, album.songCount),
                        minutesText(album.durationMs),
                    ),
                )
            }
            item(key = "actions") {
                ActionRow {
                    PlayListButton(ListFilter(albumId = model.id), sourceLabel = album.name)
                    ShuffleListButton(ListFilter(albumId = model.id), sourceLabel = album.name)
                    ActionToggle(
                        checked = album.starred,
                        onChange = { actions.setFavourite(MarkKind.ALBUM, album.id, it) },
                        icon = if (album.starred) R.drawable.ic_favorite else R.drawable.ic_favorite_outline,
                        description = R.string.action_favourite,
                    )
                    PinToggle(PinKindView.ALBUM, album.id)
                }
            }
        } else if (model.missing) {
            item(key = "missing") { ListMessage(stringResource(R.string.error_not_found)) }
        } else {
            item(key = "loading") { ListLoading() }
        }
        items(
            count = entries.size,
            key = { index ->
                when (val entry = entries[index]) {
                    is AlbumEntry.Disc -> "disc-${entry.index}"
                    is AlbumEntry.Song -> entry.row.id
                }
            },
        ) { index ->
            when (val entry = entries[index]) {
                is AlbumEntry.Disc -> Text(
                    text = stringResource(R.string.disc_number, entry.number),
                    style = MaterialTheme.typography.titleMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(start = ScreenMargin, top = 16.dp, bottom = 4.dp),
                )
                is AlbumEntry.Song -> {
                    TrackRow(
                        song = entry.row,
                        selected = selection.isSelected(entry.row.id),
                        onClick = selection.onClick(entry.row.id) {
                            actions.playList(ListFilter(albumId = model.id), entry.index, sourceLabel = album?.name)
                        },
                        onLongClick = selection.onLongClick(entry.row.id),
                        onGoToArtist = { onArtist(entry.row.artistId) },
                    )
                }
            }
        }
        item(key = "status") { PagedListStatus(songs, rememberSyncing(), emptyText(R.string.empty_songs, R.string.empty_songs_offline)) }
    }
    if (songs.count > FastScrollMinRows) FastScrollbar(state = state, contentPadding = detailScrollPadding())
    if (selection.active) {
        SelectionBar(
            count = selection.count,
            onClear = selection::clear,
            onSelectAll = { selection.selectAll(songs.rows.map { it.id }) },
            onPlay = {
                actions.playSongs(selectedSongIds, 0, sourceLabel = album?.name)
                selection.clear()
            },
            onPlayNext = {
                actions.playNext(selectedSongIds)
                selection.clear()
            },
            onAddToQueue = {
                actions.addToQueue(selectedSongIds)
                selection.clear()
            },
            onAddToPlaylist = {
                actions.pickPlaylist(selectedSongIds)
                selection.clear()
            },
            favouriteState = allItemsStarred(selectedSongs) { it.starred },
            onToggleFavourite = {
                val target = !allItemsStarred(selectedSongs) { it.starred }
                batchFavourite(actions, MarkKind.SONG, selectedSongIds, target)
                selection.clear()
            },
            pinState = allIdsPinned(selectedSongIds, pinnedSongIds),
            onTogglePin = {
                batchPin(core, selectedSongIds.map { PinKindView.SONG to it }, pinMap)
                selection.clear()
            },
            modifier = Modifier.align(Alignment.TopCenter),
        )
    }
    }
}

/** A song of an album: the number, the title, the length, and the menu. */
@Composable
private fun TrackRow(
    song: SongRow,
    selected: Boolean,
    onClick: () -> Unit,
    onLongClick: () -> Unit,
    onGoToArtist: () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    val current = LocalPlaybackFacts.current.currentSongId == song.id
    val nowPlaying = stringResource(R.string.queue_now_playing)
    val container = when {
        selected -> colors.secondaryContainer
        current -> colors.primaryContainer
        else -> Color.Unspecified
    }
    val onContainer = when {
        selected -> colors.onSecondaryContainer
        current -> colors.onPrimaryContainer
        else -> colors.onSurface
    }
    val onContainerVariant = when {
        selected -> colors.onSecondaryContainer
        current -> colors.onPrimaryContainer
        else -> colors.onSurfaceVariant
    }
    PressSurface(
        onClick = onClick,
        onLongClick = onLongClick,
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 12.dp)
            .heightIn(min = 56.dp)
            .nowPlayingState(nowPlaying.takeIf { current }),
        shapes = PressShapes(RowRadius, RowPressedRadius),
        color = container,
        contentAlignment = Alignment.CenterStart,
    ) {
        Row(
            modifier = Modifier.fillMaxWidth().padding(start = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (selected) {
                Icon(
                    painterResource(R.drawable.ic_check_circle),
                    contentDescription = null,
                    tint = colors.primary,
                    modifier = Modifier.width(36.dp).padding(end = 12.dp),
                )
            } else if (current) {
                Icon(
                    painterResource(R.drawable.ic_equalizer),
                    contentDescription = null,
                    tint = onContainer,
                    modifier = Modifier.width(36.dp).padding(end = 12.dp),
                )
            } else {
                Text(
                    text = if (song.trackNumber > 0) song.trackNumber.toString() else "",
                    style = MaterialTheme.typography.bodyMedium,
                    color = onContainerVariant,
                    textAlign = TextAlign.Start,
                    modifier = Modifier.width(36.dp),
                )
            }
            Text(
                text = song.title,
                style = MaterialTheme.typography.bodyLarge,
                color = onContainer,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f),
            )
            rememberSongMark(song.id)?.let { OfflineStateIcon(it, modifier = Modifier.padding(start = 8.dp)) }
            if (song.rating > 0) {
                Text(
                    text = "★ ${song.rating}",
                    style = MaterialTheme.typography.labelSmall,
                    color = if (selected || current) onContainer else colors.primary,
                    modifier = Modifier.padding(start = 8.dp),
                )
            }
            if (song.playCount > 0) {
                Text(
                    text = "${song.playCount}×",
                    style = MaterialTheme.typography.labelSmall,
                    color = onContainerVariant,
                    modifier = Modifier.padding(start = 6.dp),
                )
            }
            Text(
                text = formatDuration(song.durationMs),
                style = MaterialTheme.typography.bodyMedium,
                color = onContainerVariant,
                modifier = Modifier.padding(horizontal = 8.dp),
            )
            SongMenu(song = song, onGoToArtist = onGoToArtist)
        }
    }
}
