// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.lists

import androidx.annotation.StringRes
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import local.arae.flutterplay.core.ListFilter
import local.arae.flutterplay.core.MarkKind
import local.arae.flutterplay.core.NoticeView
import local.arae.flutterplay.core.PinKindView
import local.arae.flutterplay.R
import local.arae.flutterplay.ui.common.LocalCore
import local.arae.flutterplay.ui.common.SelectionBackHandler
import local.arae.flutterplay.ui.common.SelectionBar
import local.arae.flutterplay.ui.common.allIdsPinned
import local.arae.flutterplay.ui.common.allItemsStarred
import local.arae.flutterplay.ui.common.batchFavourite
import local.arae.flutterplay.ui.common.batchPin
import local.arae.flutterplay.ui.common.emptyText
import local.arae.flutterplay.ui.common.rememberSelectionState
import local.arae.flutterplay.ui.player.LocalPlaybackActions
import local.arae.flutterplay.core.AlbumListKind
import local.arae.flutterplay.data.CoreSession
import local.arae.flutterplay.navigation.AlbumListId
import local.arae.flutterplay.ui.common.ListPage
import local.arae.flutterplay.ui.common.PagedList
import local.arae.flutterplay.ui.common.PagedListStatus
import local.arae.flutterplay.ui.common.TopRow
import local.arae.flutterplay.ui.common.rememberPagedSelection
import local.arae.flutterplay.ui.common.rememberSyncing

/** The core kind of an album list of the navigation. */
fun AlbumListId.toKind(): AlbumListKind = when (this) {
    AlbumListId.RECENT -> AlbumListKind.RECENT
    AlbumListId.FREQUENT -> AlbumListKind.FREQUENT
    AlbumListId.NEWEST -> AlbumListKind.NEWEST
    AlbumListId.RANDOM -> AlbumListKind.RANDOM
}

/** The title of an album list. */
@StringRes
fun AlbumListId.title(): Int = when (this) {
    AlbumListId.RECENT -> R.string.section_recently_played
    AlbumListId.FREQUENT -> R.string.section_frequently_played
    AlbumListId.NEWEST -> R.string.section_recently_added
    AlbumListId.RANDOM -> R.string.section_random_albums
}

/** An album list that the server makes. The user can ask for a new random list. */
class AlbumKindViewModel(private val core: CoreSession, val list: AlbumListId) : ViewModel() {
    val albums = PagedList(scope = viewModelScope) { offset, limit ->
        if (core.playableOnly.value) {
            if (offset == 0) {
                val rows = core.library.homeAlbums(list.toKind())
                ListPage(rows, rows.size)
            } else {
                ListPage(emptyList(), 0)
            }
        } else {
            val rows = core.library.homeAlbumsPage(list.toKind(), limit, offset)
            val total = if (rows.size >= limit) offset + rows.size + 1 else offset + rows.size
            ListPage(rows, total)
        }
    }

    var refreshing by mutableStateOf(false)
        private set

    init {
        viewModelScope.launch { core.playableOnly.drop(1).collect { albums.reset() } }
    }

    fun refresh() {
        if (refreshing) return
        if (core.playableOnly.value) return core.postNotice(NoticeView.OfflineNotPossible)
        refreshing = true
        albums.reset()
        viewModelScope.launch {
            try {
                snapshotFlow { albums.loading }.first { !it }
            } finally {
                refreshing = false
            }
        }
    }
}

@Composable
fun AlbumKindScreen(model: AlbumKindViewModel, onBack: () -> Unit, onAlbum: (String) -> Unit) {
    val core = LocalCore.current
    val actions = LocalPlaybackActions.current
    val pinMap by core.pinMap.collectAsStateWithLifecycle()
    val list = model.albums
    val selection = rememberSelectionState<String>()
    SelectionBackHandler(selection)
    val pagedSelection = rememberPagedSelection(list, selection) { _, item -> item.id }
    val selectedAlbums = remember(list.count, selection.selected) { pagedSelection.items }
    val selectedIds = remember(selectedAlbums) { selectedAlbums.map { it.id } }
    val selectedFilters = remember(selectedIds) { selectedIds.map { ListFilter(albumId = it) } }
    val pinnedAlbumIds = remember(pinMap) { pinMap.keys.filter { it.first == PinKindView.ALBUM }.map { it.second }.toSet() }
    val title = stringResource(model.list.title())

    Column(modifier = Modifier.fillMaxSize()) {
        if (selection.active) {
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
        } else {
            TopRow(onBack = onBack) {
                if (model.list == AlbumListId.RANDOM) {
                    IconButton(onClick = model::refresh, shapes = IconButtonDefaults.shapes()) {
                        Icon(painterResource(R.drawable.ic_refresh), contentDescription = stringResource(R.string.action_refresh))
                    }
                }
            }
        }
        PullToRefreshBox(
            isRefreshing = model.refreshing,
            onRefresh = model::refresh,
            modifier = Modifier.weight(1f),
        ) {
            AlbumGridList(
                title = title,
                subtitle = null,
                layout = list.layout,
                albumAt = list::get,
                onAlbum = onAlbum,
                isSelected = { selection.isSelected(it.id) },
                onAlbumClick = { album -> selection.onClick(album.id) { onAlbum(album.id) }.invoke() },
                onAlbumLongClick = { album -> selection.onLongClick(album.id).invoke() },
                pages = list,
                modifier = Modifier.fillMaxSize(),
                status = { PagedListStatus(list, rememberSyncing(), emptyText(R.string.empty_albums, R.string.empty_albums_offline)) },
            )
        }
    }
}
