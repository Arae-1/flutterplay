// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.lists

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.filterIsInstance
import kotlinx.coroutines.launch
import local.arae.flutterplay.R
import local.arae.flutterplay.core.BookmarkView
import local.arae.flutterplay.core.CoreUpdate
import local.arae.flutterplay.core.MarkKind
import local.arae.flutterplay.core.PinKindView
import local.arae.flutterplay.data.CoreSession
import local.arae.flutterplay.ui.common.ConfirmDialog
import local.arae.flutterplay.ui.common.DIMMED_ALPHA
import local.arae.flutterplay.ui.common.ListLoading
import local.arae.flutterplay.ui.common.ListMessage
import local.arae.flutterplay.ui.common.ListRow
import local.arae.flutterplay.ui.common.ListTag
import local.arae.flutterplay.ui.common.LocalCore
import local.arae.flutterplay.ui.common.RowCover
import local.arae.flutterplay.ui.common.ScreenTitle
import local.arae.flutterplay.ui.common.SelectionBackHandler
import local.arae.flutterplay.ui.common.SelectionBar
import local.arae.flutterplay.ui.common.TopRow
import local.arae.flutterplay.ui.common.allIdsPinned
import local.arae.flutterplay.ui.common.allItemsStarred
import local.arae.flutterplay.ui.common.batchFavourite
import local.arae.flutterplay.ui.common.batchPin
import local.arae.flutterplay.ui.common.bottomListPadding
import local.arae.flutterplay.ui.common.formatDuration
import local.arae.flutterplay.ui.common.itemMotion
import local.arae.flutterplay.ui.common.rememberOfflineGate
import local.arae.flutterplay.ui.common.rememberSelectionState
import local.arae.flutterplay.ui.player.LocalPlaybackActions

/** Bookmarks stored on the server, refreshed on [CoreUpdate.BookmarksChanged] or pull-to-refresh. */
class BookmarksViewModel(private val core: CoreSession) : ViewModel() {
    var bookmarks by mutableStateOf<List<BookmarkView>>(emptyList())
        private set
    var loading by mutableStateOf(true)
        private set
    var refreshing by mutableStateOf(false)
        private set
    var error by mutableStateOf(false)
        private set

    init {
        viewModelScope.launch { load(isRefresh = false) }
        viewModelScope.launch {
            core.updates.filterIsInstance<CoreUpdate.BookmarksChanged>().collect {
                load(isRefresh = false)
            }
        }
        viewModelScope.launch {
            core.playableOnly.drop(1).collect { offline ->
                if (!offline) load(isRefresh = false)
            }
        }
    }

    fun refresh() {
        viewModelScope.launch { load(isRefresh = true) }
    }

    fun play(bookmark: BookmarkView) {
        viewModelScope.launch {
            runCatching { core.library.playBookmark(bookmark.song.id, bookmark.positionMs) }
        }
    }

    fun delete(bookmark: BookmarkView) {
        core.library.deleteBookmark(bookmark.song.id)
    }

    private suspend fun load(isRefresh: Boolean) {
        if (isRefresh) refreshing = true else if (bookmarks.isEmpty()) loading = true
        val result = runCatching { core.library.bookmarks() }
        result.onSuccess { list ->
            bookmarks = list
            error = false
        }.onFailure {
            error = true
        }
        loading = false
        refreshing = false
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun BookmarksScreen(
    model: BookmarksViewModel,
    onBack: () -> Unit,
) {
    val core = LocalCore.current
    val actions = LocalPlaybackActions.current
    val offline by core.playableOnly.collectAsStateWithLifecycle()
    val pinMap by core.pinMap.collectAsStateWithLifecycle()
    val offlineGate = rememberOfflineGate()
    var pendingDelete by remember { mutableStateOf<BookmarkView?>(null) }
    var confirmBatchDelete by remember { mutableStateOf(false) }
    val selection = rememberSelectionState<String>()
    SelectionBackHandler(selection)
    val selectedBookmarks = remember(model.bookmarks, selection.selected) {
        model.bookmarks.filter { it.song.id in selection.selected }
    }
    val selectedSongs = remember(selectedBookmarks) { selectedBookmarks.map { it.song } }
    val selectedSongIds = remember(selectedSongs) { selectedSongs.map { it.id } }
    val pinnedSongIds = remember(pinMap) { pinMap.keys.filter { it.first == PinKindView.SONG }.map { it.second }.toSet() }

    Column(modifier = Modifier.fillMaxSize()) {
        if (selection.active) {
            SelectionBar(
                count = selection.count,
                onClear = selection::clear,
                onSelectAll = { selection.selectAll(model.bookmarks.map { it.song.id }) },
                onPlay = {
                    selectedBookmarks.firstOrNull()?.let { first ->
                        offlineGate { model.play(first) }
                    }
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
                removeLabel = stringResource(R.string.action_delete),
                onRemove = { offlineGate { confirmBatchDelete = true } },
            )
        } else {
            TopRow(onBack = onBack)
        }
        PullToRefreshBox(
            isRefreshing = model.refreshing,
            onRefresh = model::refresh,
            modifier = Modifier.weight(1f),
        ) {
            LazyColumn(
                contentPadding = bottomListPadding(),
                modifier = Modifier.fillMaxSize().testTag(ListTag),
            ) {
                item(key = "title") {
                    ScreenTitle(title = stringResource(R.string.title_bookmarks))
                }
                when {
                    model.loading -> item(key = "status") { ListLoading() }
                    offline && model.bookmarks.isEmpty() -> item(key = "status") {
                        ListMessage(stringResource(R.string.notice_offline_not_possible))
                    }
                    model.error && model.bookmarks.isEmpty() -> item(key = "status") {
                        ListMessage(
                            text = stringResource(R.string.error_list),
                            actionLabel = stringResource(R.string.action_retry),
                            onAction = model::refresh,
                        )
                    }
                    model.bookmarks.isEmpty() -> item(key = "status") {
                        ListMessage(stringResource(R.string.empty_bookmarks))
                    }
                    else -> items(model.bookmarks, key = { it.song.id }) { bookmark ->
                        val position = formatDuration(bookmark.positionMs)
                        val subtitle = buildString {
                            append(bookmark.song.artistName)
                            append(" • ")
                            append(position)
                            if (bookmark.comment.isNotBlank()) {
                                append(" — ")
                                append(bookmark.comment)
                            }
                        }
                        ListRow(
                            title = bookmark.song.title,
                            subtitle = subtitle,
                            selected = selection.isSelected(bookmark.song.id),
                            onClick = selection.onClick(bookmark.song.id) { offlineGate { model.play(bookmark) } },
                            onLongClick = selection.onLongClick(bookmark.song.id),
                            modifier = itemMotion().alpha(if (offline) DIMMED_ALPHA else 1f),
                            leading = { RowCover(bookmark.song.coverArtId) },
                            trailing = {
                                IconButton(
                                    onClick = { offlineGate { pendingDelete = bookmark } },
                                    shapes = IconButtonDefaults.shapes(),
                                ) {
                                    Icon(
                                        painter = painterResource(R.drawable.ic_delete),
                                        contentDescription = stringResource(R.string.action_delete),
                                        tint = MaterialTheme.colorScheme.onSurfaceVariant,
                                    )
                                }
                            },
                        )
                    }
                }
            }
        }
    }

    pendingDelete?.let { target ->
        AlertDialog(
            onDismissRequest = { pendingDelete = null },
            title = { Text(stringResource(R.string.bookmark_delete_title)) },
            text = { Text(stringResource(R.string.bookmark_delete_message, target.song.title)) },
            confirmButton = {
                TextButton(
                    onClick = {
                        model.delete(target)
                        pendingDelete = null
                    },
                ) {
                    Text(stringResource(R.string.action_delete))
                }
            },
            dismissButton = {
                TextButton(onClick = { pendingDelete = null }) {
                    Text(stringResource(R.string.action_cancel))
                }
            },
        )
    }
    if (confirmBatchDelete) {
        ConfirmDialog(
            title = stringResource(R.string.selection_delete_bookmarks_title),
            text = stringResource(R.string.selection_delete_bookmarks_text, selectedBookmarks.size),
            confirmLabel = stringResource(R.string.action_delete),
            onConfirm = {
                selectedBookmarks.forEach { model.delete(it) }
                selection.clear()
            },
            onDismiss = { confirmBatchDelete = false },
        )
    }
}
