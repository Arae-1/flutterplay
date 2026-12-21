// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.lists

import local.arae.flutterplay.ui.common.AppMenu
import local.arae.flutterplay.ui.common.LocalSettings
import local.arae.flutterplay.ui.common.MenuEntry
import local.arae.flutterplay.ui.common.ShareImportDialog
import local.arae.flutterplay.ui.common.rememberOfflineGate
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.grid.LazyGridState
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.PrimaryTabRow
import androidx.compose.material3.Tab
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import local.arae.flutterplay.R
import local.arae.flutterplay.core.ListFilter
import local.arae.flutterplay.core.MarkKind
import local.arae.flutterplay.ui.common.ConfirmDialog
import local.arae.flutterplay.ui.common.SelectionBackHandler
import local.arae.flutterplay.ui.common.SelectionBar
import local.arae.flutterplay.ui.common.allIdsPinned
import local.arae.flutterplay.ui.common.allItemsStarred
import local.arae.flutterplay.ui.common.batchFavourite
import local.arae.flutterplay.ui.common.batchPin
import local.arae.flutterplay.ui.common.emptyText
import local.arae.flutterplay.ui.common.rememberPagedSelection
import local.arae.flutterplay.ui.common.rememberSelectionState
import local.arae.flutterplay.ui.player.LocalPlaybackActions
import local.arae.flutterplay.ui.player.NameDialog
import local.arae.flutterplay.ui.playlists.SmartPlaylistEditorDialog
import local.arae.flutterplay.ui.common.ListTag
import local.arae.flutterplay.core.AlbumRow
import local.arae.flutterplay.core.ArtistRow
import local.arae.flutterplay.core.GenreRow
import local.arae.flutterplay.core.PlaylistRow
import local.arae.flutterplay.core.SongRow
import local.arae.flutterplay.ui.common.AlbumCard
import local.arae.flutterplay.ui.common.ListRow
import local.arae.flutterplay.ui.common.AlbumCardPlaceholder
import local.arae.flutterplay.ui.common.FastScrollbar
import local.arae.flutterplay.ui.common.ListLayout
import local.arae.flutterplay.ui.common.LocalCore
import local.arae.flutterplay.ui.common.ListRowPlaceholder
import local.arae.flutterplay.ui.common.OfflineIconSize
import local.arae.flutterplay.ui.common.OfflineStateIcon
import local.arae.flutterplay.ui.common.PageEffect
import local.arae.flutterplay.ui.common.rememberPinMark
import local.arae.flutterplay.core.PinKindView
import local.arae.flutterplay.ui.common.PagedList
import local.arae.flutterplay.ui.common.PagedListStatus
import local.arae.flutterplay.ui.common.RowCover
import local.arae.flutterplay.ui.common.RowCoverSize
import local.arae.flutterplay.ui.common.ScreenMargin
import local.arae.flutterplay.ui.common.ScreenTitle
import local.arae.flutterplay.ui.common.SectionLetter
import local.arae.flutterplay.ui.common.SongListRow
import local.arae.flutterplay.ui.common.bottomListPadding
import local.arae.flutterplay.ui.common.rememberSyncing
import local.arae.flutterplay.ui.common.countText

/** A list of rows in one column, under the title of the screen. [row] gets the row and its place in the list. */
@Composable
private fun <T : Any> ColumnList(
    model: LibraryListViewModel<T>,
    title: String,
    count: @Composable (Int) -> String,
    emptyText: String,
    row: @Composable (item: T, index: Int) -> Unit,
) {
    val list = model.list
    val layout = list.layout
    val state = rememberSaveable(title, saver = LazyListState.Saver) { LazyListState() }
    Box(modifier = Modifier.fillMaxSize()) {
        LazyColumn(state = state, contentPadding = bottomListPadding(), modifier = Modifier.fillMaxSize().testTag(ListTag)) {
            item(key = "title") { ScreenTitle(title = title, subtitle = list.total?.let { count(it) }) }
            items(count = layout.itemCount, key = { item -> layout.key(item) }) { item ->
                val header = layout.headerAt(item)
                if (header >= 0) {
                    SectionLetter(layout.sections[header].letter)
                } else {
                    val index = layout.rowAt(item)
                    PageEffect(list, index)
                    val loaded = list[index]
                    if (loaded == null) ListRowPlaceholder() else row(loaded, index)
                }
            }
            item(key = "status") { PagedListStatus(list, rememberSyncing(), emptyText) }
        }
        FastScrollbar(state = state, label = { layout.letterAt(it - TitleItems) })
    }
}

/** The items that come before the first row of a list: the title. */
private const val TitleItems = 1

/** The width of a card in a grid of two columns. */
@Composable
fun gridCardWidth(): Dp {
    val screen = LocalConfiguration.current.screenWidthDp.dp
    return (screen - ScreenMargin * 2 - GridSpacing) / 2
}

private val GridSpacing = 12.dp

/** The padding of a grid of two columns. */
@Composable
private fun gridPadding(): PaddingValues {
    val bottom = bottomListPadding().calculateBottomPadding()
    return PaddingValues(start = ScreenMargin, end = ScreenMargin, bottom = bottom)
}

@Composable
fun ArtistsScreen(model: LibraryListViewModel<ArtistRow>, onBack: () -> Unit, onArtist: (String) -> Unit) {
    val showArtistImages = LocalSettings.current.showArtistImages
    val actions = LocalPlaybackActions.current
    val selection = rememberSelectionState<String>()
    SelectionBackHandler(selection)
    val list = model.list
    val pagedSelection = rememberPagedSelection(list, selection) { _, item -> item.id }
    val selectedArtists = remember(list.count, selection.selected) { pagedSelection.items }
    val selectedIds = remember(selectedArtists) { selectedArtists.map { it.id } }
    val selectedFilters = remember(selectedIds) { selectedIds.map { ListFilter(artistId = it) } }
    val title = stringResource(R.string.title_artists)
    ListFrame(
        model = model,
        onBack = onBack,
        selectionBar = if (selection.active) {
            {
                SelectionBar(
                    count = selection.count,
                    onClear = selection::clear,
                    onSelectAll = pagedSelection::selectAll,
                    onPlay = {
                        actions.playFilters(selectedFilters, sourceLabel = title)
                        selection.clear()
                    },
                    onPlayNext = {
                        actions.playNextFilters(selectedFilters)
                        selection.clear()
                    },
                    onAddToQueue = {
                        actions.addToQueueFilters(selectedFilters)
                        selection.clear()
                    },
                    onAddToPlaylist = {
                        actions.pickPlaylistFilters(selectedFilters)
                        selection.clear()
                    },
                    favouriteState = allItemsStarred(selectedArtists) { it.starred },
                    onToggleFavourite = {
                        val target = !allItemsStarred(selectedArtists) { it.starred }
                        batchFavourite(actions, MarkKind.ARTIST, selectedIds, target)
                        selection.clear()
                    },
                )
            }
        } else {
            null
        },
    ) {
        ColumnList(
            model = model,
            title = title,
            count = { countText(R.plurals.count_artists, it) },
            emptyText = emptyText(R.string.empty_artists, R.string.empty_artists_offline),
        ) { artist, _ ->
            ListRow(
                title = artist.name,
                subtitle = countText(R.plurals.count_albums, artist.albumCount),
                selected = selection.isSelected(artist.id),
                onClick = selection.onClick(artist.id) { onArtist(artist.id) },
                onLongClick = selection.onLongClick(artist.id),
                leading = { RowCover(if (showArtistImages) artist.coverArtId else "") },
            )
        }
    }
}

@Composable
fun SongsScreen(
    model: LibraryListViewModel<SongRow>,
    onBack: () -> Unit,
    onArtist: (String) -> Unit,
) {
    val core = LocalCore.current
    val actions = LocalPlaybackActions.current
    val title = stringResource(R.string.title_songs)
    val pinMap by core.pinMap.collectAsStateWithLifecycle()
    val selection = rememberSelectionState<String>()
    SelectionBackHandler(selection)
    val list = model.list
    val pagedSelection = rememberPagedSelection(list, selection) { _, item -> item.id }
    val selectedSongs = remember(list.count, selection.selected) { pagedSelection.items }
    val selectedIds = remember(selectedSongs) { selectedSongs.map { it.id } }
    val pinnedSongIds = remember(pinMap) { pinMap.keys.filter { it.first == PinKindView.SONG }.map { it.second }.toSet() }
    ListFrame(
        model = model,
        onBack = onBack,
        selectionBar = if (selection.active) {
            {
                SelectionBar(
                    count = selection.count,
                    onClear = selection::clear,
                    onSelectAll = pagedSelection::selectAll,
                    onPlay = {
                        actions.playSongs(selectedIds, 0, sourceLabel = title)
                        selection.clear()
                    },
                    onPlayNext = {
                        actions.playNext(selectedIds)
                        selection.clear()
                    },
                    onAddToQueue = {
                        actions.addToQueue(selectedIds)
                        selection.clear()
                    },
                    onAddToPlaylist = {
                        actions.pickPlaylist(selectedIds)
                        selection.clear()
                    },
                    favouriteState = allItemsStarred(selectedSongs) { it.starred },
                    onToggleFavourite = {
                        val target = !allItemsStarred(selectedSongs) { it.starred }
                        batchFavourite(actions, MarkKind.SONG, selectedIds, target)
                        selection.clear()
                    },
                    pinState = allIdsPinned(selectedIds, pinnedSongIds),
                    onTogglePin = {
                        batchPin(core, selectedIds.map { PinKindView.SONG to it }, pinMap)
                        selection.clear()
                    },
                )
            }
        } else {
            null
        },
    ) {
        ColumnList(
            model = model,
            title = title,
            count = { countText(R.plurals.count_songs, it) },
            emptyText = emptyText(R.string.empty_songs, R.string.empty_songs_offline),
        ) { song, index ->
            SongListRow(
                song = song,
                subtitle = song.artistName,
                selected = selection.isSelected(song.id),
                // The queue gets the songs of the list in its order, and the song that the user tapped plays.
                onClick = selection.onClick(song.id) { actions.playList(model.currentFilter(), index, sourceLabel = title) },
                onLongClick = selection.onLongClick(song.id),
                onGoToArtist = { onArtist(song.artistId) },
            )
        }
    }
}

@Composable
fun GenresScreen(model: LibraryListViewModel<GenreRow>, onBack: () -> Unit, onGenre: (String) -> Unit) {
    val actions = LocalPlaybackActions.current
    val selection = rememberSelectionState<String>()
    SelectionBackHandler(selection)
    val list = model.list
    val pagedSelection = rememberPagedSelection(list, selection) { _, item -> item.name }
    val selectedNames = remember(list.count, selection.selected) { pagedSelection.items.map { it.name } }
    val selectedFilters = remember(selectedNames) { selectedNames.map { ListFilter(genre = it) } }
    val title = stringResource(R.string.title_genres)
    ListFrame(
        model = model,
        onBack = onBack,
        selectionBar = if (selection.active) {
            {
                SelectionBar(
                    count = selection.count,
                    onClear = selection::clear,
                    onSelectAll = pagedSelection::selectAll,
                    onPlay = {
                        actions.playFilters(selectedFilters, sourceLabel = title)
                        selection.clear()
                    },
                    onPlayNext = {
                        actions.playNextFilters(selectedFilters)
                        selection.clear()
                    },
                    onAddToQueue = {
                        actions.addToQueueFilters(selectedFilters)
                        selection.clear()
                    },
                    onAddToPlaylist = {
                        actions.pickPlaylistFilters(selectedFilters)
                        selection.clear()
                    },
                )
            }
        } else {
            null
        },
    ) {
        ColumnList(
            model = model,
            title = title,
            count = { countText(R.plurals.count_genres, it) },
            emptyText = emptyText(R.string.empty_genres, R.string.empty_genres_offline),
        ) { genre, _ ->
            ListRow(
                title = genre.name,
                subtitle = listOf(
                    countText(R.plurals.count_albums, genre.albumCount),
                    countText(R.plurals.count_songs, genre.songCount),
                ).joinToString(SEPARATOR),
                selected = selection.isSelected(genre.name),
                onClick = selection.onClick(genre.name) { onGenre(genre.name) },
                onLongClick = selection.onLongClick(genre.name),
                leading = {
                    Box(
                        modifier = Modifier
                            .size(RowCoverSize)
                            .background(MaterialTheme.colorScheme.primaryContainer, RoundedCornerShape(12.dp)),
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(
                            painterResource(R.drawable.ic_label),
                            contentDescription = null,
                            tint = MaterialTheme.colorScheme.onPrimaryContainer,
                        )
                    }
                },
            )
        }
    }
}

@Composable
fun PlaylistsScreen(model: LibraryListViewModel<PlaylistRow>, onBack: () -> Unit, onPlaylist: (String) -> Unit) {
    val core = LocalCore.current
    val actions = LocalPlaybackActions.current
    var creating by remember { mutableStateOf(false) }
    var creatingSmart by remember { mutableStateOf(false) }
    var menuOpen by remember { mutableStateOf(false) }
    var importing by remember { mutableStateOf(false) }
    var confirmDelete by remember { mutableStateOf(false) }
    val sharedTab = model.baseFilter.sharedPlaylistsOnly
    val offlineGate = rememberOfflineGate()
    val pinMap by core.pinMap.collectAsStateWithLifecycle()
    val selection = rememberSelectionState<String>()
    SelectionBackHandler(selection)
    val list = model.list
    val pagedSelection = rememberPagedSelection(list, selection) { _, item -> item.id }
    val selectedPlaylists = remember(list.count, selection.selected) { pagedSelection.items }
    val selectedIds = remember(selectedPlaylists) { selectedPlaylists.map { it.id } }
    val selectedFilters = remember(selectedIds) { selectedIds.map { ListFilter(playlistId = it) } }
    val pinnedPlaylistIds = remember(pinMap) { pinMap.keys.filter { it.first == PinKindView.PLAYLIST }.map { it.second }.toSet() }
    val allOwned = selectedPlaylists.isNotEmpty() && selectedPlaylists.all { it.owned }
    val title = stringResource(R.string.tab_playlists)
    ListFrame(
        model = model,
        onBack = onBack,
        actions = {
            IconButton(onClick = { offlineGate { creating = true } }, shapes = IconButtonDefaults.shapes(), modifier = Modifier.testTag(PlaylistsTags.New)) {
                Icon(painterResource(R.drawable.ic_add), contentDescription = stringResource(R.string.picker_new))
            }
            Box {
                IconButton(onClick = { menuOpen = true }, shapes = IconButtonDefaults.shapes(), modifier = Modifier.testTag(PlaylistsTags.Menu)) {
                    Icon(painterResource(R.drawable.ic_more_vert), contentDescription = stringResource(R.string.action_more_options))
                }
                AppMenu(
                    expanded = menuOpen,
                    onDismiss = { menuOpen = false },
                    entries = listOf(
                        MenuEntry(stringResource(R.string.playlist_new_smart), onClick = { offlineGate { creatingSmart = true } }),
                        MenuEntry(stringResource(R.string.share_import_playlist), onClick = { importing = true }),
                    ),
                )
            }
        },
        selectionBar = if (selection.active) {
            {
                SelectionBar(
                    count = selection.count,
                    onClear = selection::clear,
                    onSelectAll = pagedSelection::selectAll,
                    onPlay = {
                        actions.playFilters(selectedFilters, sourceLabel = title)
                        selection.clear()
                    },
                    onPlayNext = {
                        actions.playNextFilters(selectedFilters)
                        selection.clear()
                    },
                    onAddToQueue = {
                        actions.addToQueueFilters(selectedFilters)
                        selection.clear()
                    },
                    onAddToPlaylist = {
                        actions.pickPlaylistFilters(selectedFilters)
                        selection.clear()
                    },
                    pinState = allIdsPinned(selectedIds, pinnedPlaylistIds),
                    onTogglePin = {
                        batchPin(core, selectedIds.map { PinKindView.PLAYLIST to it }, pinMap)
                        selection.clear()
                    },
                    removeLabel = if (allOwned) stringResource(R.string.playlist_delete) else null,
                    onRemove = if (allOwned) { { confirmDelete = true } } else null,
                )
            }
        } else {
            null
        },
    ) {
        Column(modifier = Modifier.fillMaxSize()) {
            PrimaryTabRow(selectedTabIndex = if (sharedTab) 1 else 0) {
                Tab(
                    selected = !sharedTab,
                    onClick = {
                        selection.clear()
                        model.updateBaseFilter(local.arae.flutterplay.core.ListFilter(ownPlaylistsOnly = true))
                    },
                    text = { Text(stringResource(R.string.playlists_own)) },
                )
                Tab(
                    selected = sharedTab,
                    onClick = {
                        selection.clear()
                        model.updateBaseFilter(local.arae.flutterplay.core.ListFilter(sharedPlaylistsOnly = true))
                    },
                    text = { Text(stringResource(R.string.playlists_shared)) },
                )
            }
            ColumnList(
                model = model,
                title = title,
                count = { countText(R.plurals.count_playlists, it) },
                emptyText = emptyText(R.string.empty_playlists, R.string.empty_playlists_offline),
            ) { playlist, _ ->
                ListRow(
                    title = playlist.name,
                    // The name of the owner shows only for a playlist of another user.
                    subtitle = listOfNotNull(
                        stringResource(R.string.playlist_smart).takeIf { playlist.isSmart },
                        countText(R.plurals.count_songs, playlist.songCount),
                        playlist.owner.takeIf { !playlist.owned },
                    ).joinToString(SEPARATOR),
                    selected = selection.isSelected(playlist.id),
                    onClick = selection.onClick(playlist.id) { onPlaylist(playlist.id) },
                    onLongClick = selection.onLongClick(playlist.id),
                    leading = { RowCover(playlist.coverArtId) },
                    trailing = {
                        val pinMark = rememberPinMark(PinKindView.PLAYLIST, playlist.id)
                        if (playlist.isSmart || pinMark != null) {
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                                modifier = Modifier.padding(end = 16.dp),
                            ) {
                                if (playlist.isSmart) {
                                    Icon(
                                        painterResource(R.drawable.ic_auto_awesome),
                                        contentDescription = stringResource(R.string.playlist_smart),
                                        tint = LocalContentColor.current,
                                        modifier = Modifier.size(OfflineIconSize),
                                    )
                                }
                                if (pinMark != null) {
                                    OfflineStateIcon(pinMark)
                                }
                            }
                        }
                    },
                )
            }
        }
    }
    if (confirmDelete) {
        ConfirmDialog(
            title = stringResource(R.string.selection_delete_playlists_title),
            text = stringResource(R.string.selection_delete_playlists_text, selectedIds.size),
            confirmLabel = stringResource(R.string.playlist_delete),
            onConfirm = {
                selectedIds.forEach { core.library.playlistDelete(it) }
                selection.clear()
            },
            onDismiss = { confirmDelete = false },
        )
    }
    if (creating) {
        NameDialog(
            title = stringResource(R.string.picker_new),
            confirmLabel = stringResource(R.string.action_create),
            onCancel = { creating = false },
            onConfirm = {
                core.library.playlistCreate(it, emptyList())
                creating = false
            },
        )
    }
    if (creatingSmart) {
        SmartPlaylistEditorDialog(
            title = stringResource(R.string.playlist_new_smart),
            confirmLabel = stringResource(R.string.action_create),
            onDismiss = { creatingSmart = false },
            onSave = { name, comment, public, rulesJson ->
                core.library.createSmartPlaylist(name, comment, public, rulesJson)
                creatingSmart = false
            },
        )
    }
    if (importing) {
        ShareImportDialog(
            core = core,
            title = stringResource(R.string.share_import_playlist),
            onDismiss = { importing = false },
        )
    }
}

/** The tags of the controls of the Playlists screen. */
object PlaylistsTags {
    const val New = "playlist-new"
    const val NewSmart = "playlist-new-smart"
    const val Menu = "playlist-list-menu"
}

/** The albums of the library or of a genre, as a grid of covers. */
@Composable
fun AlbumsScreen(model: LibraryListViewModel<AlbumRow>, title: String, onBack: () -> Unit, onAlbum: (String) -> Unit) {
    val core = LocalCore.current
    val actions = LocalPlaybackActions.current
    val pinMap by core.pinMap.collectAsStateWithLifecycle()
    val selection = rememberSelectionState<String>()
    SelectionBackHandler(selection)
    val list = model.list
    val pagedSelection = rememberPagedSelection(list, selection) { _, item -> item.id }
    val selectedAlbums = remember(list.count, selection.selected) { pagedSelection.items }
    val selectedIds = remember(selectedAlbums) { selectedAlbums.map { it.id } }
    val selectedFilters = remember(selectedIds) { selectedIds.map { ListFilter(albumId = it) } }
    val pinnedAlbumIds = remember(pinMap) { pinMap.keys.filter { it.first == PinKindView.ALBUM }.map { it.second }.toSet() }
    ListFrame(
        model = model,
        onBack = onBack,
        selectionBar = if (selection.active) {
            {
                SelectionBar(
                    count = selection.count,
                    onClear = selection::clear,
                    onSelectAll = pagedSelection::selectAll,
                    onPlay = {
                        actions.playFilters(selectedFilters, sourceLabel = title)
                        selection.clear()
                    },
                    onPlayNext = {
                        actions.playNextFilters(selectedFilters)
                        selection.clear()
                    },
                    onAddToQueue = {
                        actions.addToQueueFilters(selectedFilters)
                        selection.clear()
                    },
                    onAddToPlaylist = {
                        actions.pickPlaylistFilters(selectedFilters)
                        selection.clear()
                    },
                    favouriteState = allItemsStarred(selectedAlbums) { it.starred },
                    onToggleFavourite = {
                        val target = !allItemsStarred(selectedAlbums) { it.starred }
                        batchFavourite(actions, MarkKind.ALBUM, selectedIds, target)
                        selection.clear()
                    },
                    pinState = allIdsPinned(selectedIds, pinnedAlbumIds),
                    onTogglePin = {
                        batchPin(core, selectedIds.map { PinKindView.ALBUM to it }, pinMap)
                        selection.clear()
                    },
                )
            }
        } else {
            null
        },
    ) {
        AlbumGridList(
            title = title,
            subtitle = list.total?.let { countText(R.plurals.count_albums, it) },
            layout = list.layout,
            albumAt = list::get,
            onAlbum = onAlbum,
            isSelected = { selection.isSelected(it.id) },
            onAlbumClick = { album -> selection.onClick(album.id) { onAlbum(album.id) }.invoke() },
            onAlbumLongClick = { album -> selection.onLongClick(album.id).invoke() },
            pages = list,
            status = { PagedListStatus(list, rememberSyncing(), emptyText(R.string.empty_albums, R.string.empty_albums_offline)) },
        )
    }
}

/**
 * A grid of album covers in two columns, under the title of the screen. [layout] has the letter headers (none for a list that has no
 * sections). [albumAt] gives the album at a row, or `null` for a row whose page is not loaded: the grid shows a placeholder.
 * [pages] is the paged list that the albums come from. The grid reads the page of a row when the row shows.
 */
@Composable
fun AlbumGridList(
    title: String,
    subtitle: String?,
    layout: ListLayout,
    albumAt: (Int) -> AlbumRow?,
    onAlbum: (String) -> Unit,
    modifier: Modifier = Modifier,
    isSelected: (AlbumRow) -> Boolean = { false },
    onAlbumClick: (AlbumRow) -> Unit = { onAlbum(it.id) },
    onAlbumLongClick: ((AlbumRow) -> Unit)? = null,
    pages: PagedList<*>? = null,
    status: @Composable () -> Unit = {},
) {
    val width = gridCardWidth()
    val state = rememberSaveable(title, saver = LazyGridState.Saver) { LazyGridState() }
    Box(modifier = modifier.fillMaxSize()) {
        LazyVerticalGrid(
            state = state,
            columns = GridCells.Fixed(2),
            contentPadding = gridPadding(),
            horizontalArrangement = Arrangement.spacedBy(GridSpacing),
            verticalArrangement = Arrangement.spacedBy(16.dp),
            modifier = Modifier.fillMaxSize().testTag(ListTag),
        ) {
            item(key = "title", span = { GridItemSpan(maxLineSpan) }) { TitleInGrid(title = title, subtitle = subtitle) }
            items(
                count = layout.itemCount,
                key = { item -> layout.key(item) },
                span = { item -> GridItemSpan(if (layout.headerAt(item) >= 0) maxLineSpan else 1) },
            ) { item ->
                val header = layout.headerAt(item)
                if (header >= 0) {
                    LetterInGrid(layout.sections[header].letter)
                } else {
                    val index = layout.rowAt(item)
                    if (pages != null) PageEffect(pages, index)
                    val album = albumAt(index)
                    if (album == null) {
                        AlbumCardPlaceholder(width)
                    } else {
                        AlbumCard(
                            album = album,
                            width = width,
                            selected = isSelected(album),
                            onClick = { onAlbumClick(album) },
                            onLongClick = onAlbumLongClick?.let { handler -> { handler(album) } },
                        )
                    }
                }
            }
            item(key = "status", span = { GridItemSpan(maxLineSpan) }) { Box(Modifier.fillMaxWidth()) { status() } }
        }
        FastScrollbar(state = state, label = { layout.letterAt(it - TitleItems) })
    }
}

/** The title of a screen inside a grid that has the screen margin already. */
@Composable
fun TitleInGrid(title: String, subtitle: String?) {
    Column {
        Text(text = title, style = MaterialTheme.typography.headlineMedium, color = MaterialTheme.colorScheme.onSurface)
        if (subtitle != null) {
            Text(
                text = subtitle,
                style = MaterialTheme.typography.bodyLarge,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(top = 8.dp),
            )
        }
    }
}

@Composable
private fun LetterInGrid(letter: String) {
    Text(
        text = letter,
        style = MaterialTheme.typography.bodyLarge,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier.padding(top = 4.dp),
    )
}

/** The separator of the parts of a line, as in "Mira Vance · 2023". */
const val SEPARATOR = " · "

/** The second line of an album in a list: the artist and the year. */
fun albumSubtitle(album: AlbumRow): String =
    listOfNotNull(album.artistName.ifEmpty { null }, album.year.takeIf { it > 0 }?.toString()).joinToString(SEPARATOR)
