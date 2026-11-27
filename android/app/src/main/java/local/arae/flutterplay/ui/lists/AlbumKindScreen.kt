// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.lists

import androidx.annotation.StringRes
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.flow.drop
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
import local.arae.flutterplay.ui.common.ListLayout
import local.arae.flutterplay.ui.common.ListLoading
import local.arae.flutterplay.ui.common.ListMessage
import local.arae.flutterplay.ui.common.TopRow
import local.arae.flutterplay.ui.home.HomeAlbumList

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
    val albums = HomeAlbumList(core, list.toKind())

    init {
        viewModelScope.launch { albums.load(force = false) }
        viewModelScope.launch { core.playableOnly.drop(1).collect { albums.load(force = false) } }
    }

    fun refresh() {
        if (core.playableOnly.value) return core.postNotice(NoticeView.OfflineNotPossible)
        viewModelScope.launch { albums.load(force = true) }
    }
}

@Composable
fun AlbumKindScreen(model: AlbumKindViewModel, onBack: () -> Unit, onAlbum: (String) -> Unit) {
    val core = LocalCore.current
    val actions = LocalPlaybackActions.current
    val pinMap by core.pinMap.collectAsStateWithLifecycle()
    val albums = model.albums
    val selection = rememberSelectionState<String>()
    SelectionBackHandler(selection)
    val selectedAlbums = remember(albums.albums, selection.selected) {
        albums.albums.filter { it.id in selection.selected }
    }
    val selectedIds = remember(selectedAlbums) { selectedAlbums.map { it.id } }
    val selectedFilters = remember(selectedIds) { selectedIds.map { ListFilter(albumId = it) } }
    val pinnedAlbumIds = remember(pinMap) { pinMap.keys.filter { it.first == PinKindView.ALBUM }.map { it.second }.toSet() }
    val title = stringResource(model.list.title())

    Column(modifier = Modifier.fillMaxSize()) {
        if (selection.active) {
            SelectionBar(
                count = selection.count,
                onClear = selection::clear,
                onSelectAll = { selection.selectAll(albums.albums.map { it.id }) },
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
        AlbumGridList(
            title = title,
            subtitle = null,
            layout = remember(albums.albums.size) { ListLayout(albums.albums.size) },
            albumAt = albums.albums::getOrNull,
            onAlbum = onAlbum,
            isSelected = { selection.isSelected(it.id) },
            onAlbumClick = { album -> selection.onClick(album.id) { onAlbum(album.id) }.invoke() },
            onAlbumLongClick = { album -> selection.onLongClick(album.id).invoke() },
            modifier = Modifier.weight(1f),
            status = {
                when {
                    !albums.loaded -> ListLoading()
                    albums.albums.isEmpty() && albums.failed -> ListMessage(stringResource(R.string.error_list))
                    albums.albums.isEmpty() -> ListMessage(emptyText(R.string.empty_albums, R.string.empty_albums_offline))
                }
            },
        )
    }
}
