// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.detail

import android.widget.Toast
import androidx.compose.material3.IconButtonDefaults
import local.arae.flutterplay.ui.common.MenuEntry
import local.arae.flutterplay.ui.common.AppMenu
import local.arae.flutterplay.ui.common.LocalCore
import local.arae.flutterplay.ui.common.ShareCodeDialog
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.foundation.layout.Box
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.launch
import local.arae.flutterplay.R
import local.arae.flutterplay.core.MarkKind
import local.arae.flutterplay.ui.common.SelectionBackHandler
import local.arae.flutterplay.ui.common.SelectionBar
import local.arae.flutterplay.ui.common.allIdsPinned
import local.arae.flutterplay.ui.common.allItemsStarred
import local.arae.flutterplay.ui.common.batchFavourite
import local.arae.flutterplay.ui.common.batchPin
import local.arae.flutterplay.ui.common.indicesToRemoveDescending
import local.arae.flutterplay.ui.common.rememberPagedSelection
import local.arae.flutterplay.ui.common.rememberSelectionState
import local.arae.flutterplay.ui.common.emptyText
import local.arae.flutterplay.ui.player.LocalPlaybackActions
import local.arae.flutterplay.ui.common.ListTag
import local.arae.flutterplay.core.ListFilter
import local.arae.flutterplay.core.OfflineKindView
import local.arae.flutterplay.core.PinKindView
import local.arae.flutterplay.core.PlaylistExportView
import local.arae.flutterplay.core.PlaylistRow
import local.arae.flutterplay.core.SongRow
import local.arae.flutterplay.data.CoreSession
import local.arae.flutterplay.data.DeviceDownloader
import local.arae.flutterplay.ui.common.ConfirmDialog
import local.arae.flutterplay.ui.common.DragHandle
import local.arae.flutterplay.ui.common.ListLoading
import local.arae.flutterplay.ui.common.ListMessage
import local.arae.flutterplay.ui.common.ListPage
import local.arae.flutterplay.ui.common.FastScrollMinRows
import local.arae.flutterplay.ui.common.FastScrollbar
import local.arae.flutterplay.ui.common.ListRowPlaceholder
import local.arae.flutterplay.ui.common.PageEffect
import local.arae.flutterplay.ui.common.detailScrollPadding
import local.arae.flutterplay.ui.common.PagedList
import local.arae.flutterplay.ui.common.PagedListStatus
import local.arae.flutterplay.ui.common.SongListRow
import local.arae.flutterplay.ui.common.bottomListPadding
import local.arae.flutterplay.ui.common.RowCoverSize
import local.arae.flutterplay.ui.common.countText
import local.arae.flutterplay.ui.common.draggedRow
import local.arae.flutterplay.ui.common.moveActions
import local.arae.flutterplay.ui.common.rememberRowDrag
import local.arae.flutterplay.ui.common.targetRow
import local.arae.flutterplay.ui.player.NameDialog
import local.arae.flutterplay.ui.playlists.SmartPlaylistEditorDialog
import local.arae.flutterplay.ui.common.reloadOnLibraryChange
import local.arae.flutterplay.ui.common.rememberSyncing

/** The playlist and its songs. The owner of the playlist can change it. */
class PlaylistDetailViewModel(private val core: CoreSession, val id: String) : ViewModel() {
    var playlist: PlaylistRow? by mutableStateOf(null)
        private set
    var missing: Boolean by mutableStateOf(false)
        private set
    var refreshing: Boolean by mutableStateOf(false)
        private set

    val songs = PagedList(viewModelScope) { offset, limit ->
        core.library.songs(core.visible(ListFilter(playlistId = id)), offset, limit).let { ListPage(it.rows, it.total) }
    }

    init {
        loadPlaylist()
        reloadOnLibraryChange(core) {
            loadPlaylist()
            songs.refresh()
        }
    }

    fun refresh() {
        if (refreshing) return
        refreshing = true
        viewModelScope.launch {
            try {
                if (core.syncLibraryAndWait(rescan = false)) {
                    loadPlaylist()
                    songs.refresh()
                }
            } finally {
                refreshing = false
            }
        }
    }

    private fun loadPlaylist() {
        viewModelScope.launch {
            runCatching { core.library.playlist(id) }.onSuccess {
                playlist = it
                missing = it == null
            }
        }
    }

    // The writes go to the core. The core changes the cache when the server has stored the change, and the list reads the rows again.
    // A refused write gives a message (`CoreSession.notices`).

    fun rename(name: String) = core.library.playlistRename(id, name)

    fun updateSmart(name: String, comment: String, public: Boolean, rulesJson: String) =
        core.library.updateSmartPlaylist(id, name, comment, public, rulesJson)

    fun setPublic(public: Boolean) = core.library.playlistSetPublic(id, public)

    fun delete() = core.library.playlistDelete(id)

    fun exportCode() = core.library.exportPlaylistCode(id)

    fun removeAt(row: Int) = core.library.playlistRemoveAt(id, row.toUInt())

    /** Move the song at [from] to [to]. The list shows the new order at once. */
    fun move(from: Int, to: Int) {
        if (from == to) return
        songs.move(from, to)
        core.library.playlistMove(id, from.toUInt(), to.toUInt())
    }
}

/** The tags of the controls that only the owner of a playlist has. */
object PlaylistTags {
    const val Menu = "playlist-menu"
    const val DeleteConfirm = "playlist-delete-confirm"
}

/** A dialog of the playlist menu. */
private enum class PlaylistDialog { Rename, EditRules, Delete }

@Composable
fun PlaylistDetailScreen(
    model: PlaylistDetailViewModel,
    onBack: () -> Unit,
    onArtist: (String) -> Unit,
) {
    val playlist = model.playlist
    val owned = playlist?.owned == true
    val isSmart = playlist?.isSmart == true
    val tracksEditable = owned && (playlist?.isTracksEditable == true)
    val core = LocalCore.current
    val context = LocalContext.current
    val offline by core.offline.collectAsStateWithLifecycle()
    val actions = LocalPlaybackActions.current
    val songs = model.songs
    val state = rememberLazyListState()
    var dialog by remember { mutableStateOf<PlaylistDialog?>(null) }
    var awaitingExport by remember { mutableStateOf(false) }
    var exportedShare by remember { mutableStateOf<Pair<String, String>?>(null) }
    val exportFailedText = stringResource(R.string.share_export_failed)
    val pinMap by core.pinMap.collectAsStateWithLifecycle()
    val selection = rememberSelectionState<Int>()
    SelectionBackHandler(selection)
    val pagedSelection = rememberPagedSelection(songs, selection) { index, _ -> index }
    val selectedSongs = remember(songs.count, selection.selected) { pagedSelection.items }
    val selectedSongIds = remember(selectedSongs) { selectedSongs.map { it.id } }
    val pinnedSongIds = remember(pinMap) { pinMap.keys.filter { it.first == PinKindView.SONG }.map { it.second }.toSet() }

    LaunchedEffect(core) {
        core.playlistExports.collect { export ->
            if (!awaitingExport) return@collect
            when (export) {
                is PlaylistExportView.Copied -> {
                    awaitingExport = false
                    exportedShare = export.name to export.code
                }
                is PlaylistExportView.Failed -> {
                    awaitingExport = false
                    Toast.makeText(context, exportFailedText, Toast.LENGTH_SHORT).show()
                }
                is PlaylistExportView.Saved -> Unit
            }
        }
    }
    DetailPullToRefreshBox(
        isRefreshing = model.refreshing,
        onRefresh = model::refresh,
        modifier = Modifier.fillMaxSize(),
    ) {
    LazyColumn(state = state, contentPadding = bottomListPadding(), modifier = Modifier.fillMaxSize().testTag(ListTag)) {
        item(key = "hero") { DetailHero(coverArtId = playlist?.coverArtId.orEmpty(), onBack = onBack) }
        if (playlist != null) {
            item(key = "title") {
                DetailTitle(
                    title = playlist.name,
                    meta = metaLine(
                        stringResource(R.string.playlist_smart).takeIf { isSmart },
                        playlist.owner,
                        countText(R.plurals.count_songs, playlist.songCount),
                        minutesText(playlist.durationMs),
                        stringResource(R.string.playlist_public).takeIf { playlist.isPublic },
                    ),
                )
            }
            item(key = "actions") {
                ActionRow {
                    PlayListButton(ListFilter(playlistId = model.id), sourceLabel = playlist.name)
                    ShuffleListButton(ListFilter(playlistId = model.id), sourceLabel = playlist.name)
                    PinToggle(PinKindView.PLAYLIST, model.id)
                    PlaylistMenu(
                        owned = owned,
                        isSmart = isSmart,
                        public = playlist.isPublic,
                        canSaveToDownloads = offline.kind == OfflineKindView.ONLINE,
                        onAddToPlaylist = { actions.pickListPlaylist(ListFilter(playlistId = model.id)) },
                        onSaveToDownloads = { DeviceDownloader.saveToDownloads(context, core, PinKindView.PLAYLIST, model.id) },
                        onShare = {
                            awaitingExport = true
                            model.exportCode()
                        },
                        onEditRules = { dialog = PlaylistDialog.EditRules },
                        onRename = { dialog = PlaylistDialog.Rename },
                        onSetPublic = model::setPublic,
                        onDelete = { dialog = PlaylistDialog.Delete },
                    )
                }
            }
        } else if (model.missing) {
            item(key = "missing") { ListMessage(stringResource(R.string.error_not_found)) }
        } else {
            item(key = "loading") { ListLoading() }
        }
        items(songs.count, key = { index -> index }) { index ->
            PageEffect(songs, index)
            val song = songs[index]
            if (song == null) {
                ListRowPlaceholder()
            } else if (tracksEditable) {
                OwnedSongRow(
                    model = model,
                    song = song,
                    index = index,
                    playlistName = playlist?.name,
                    selected = selection.isSelected(index),
                    onClick = selection.onClick(index) {
                        actions.playList(ListFilter(playlistId = model.id), index, sourceLabel = playlist?.name)
                    },
                    onLongClick = selection.onLongClick(index),
                    onArtist = onArtist,
                )
            } else {
                SongListRow(
                    song = song,
                    subtitle = song.artistName,
                    selected = selection.isSelected(index),
                    onClick = selection.onClick(index) {
                        actions.playList(ListFilter(playlistId = model.id), index, sourceLabel = playlist?.name)
                    },
                    onLongClick = selection.onLongClick(index),
                    onGoToArtist = { onArtist(song.artistId) },
                )
            }
        }
        item(key = "status") { PagedListStatus(songs, rememberSyncing(), emptyText(R.string.empty_songs, R.string.empty_songs_offline)) }
    }
    if (songs.count > FastScrollMinRows) FastScrollbar(state = state, contentPadding = detailScrollPadding())
    if (selection.active) {
        SelectionBar(
            count = selection.count,
            onClear = selection::clear,
            onSelectAll = pagedSelection::selectAll,
            onPlay = {
                actions.playSongs(selectedSongIds, 0, sourceLabel = playlist?.name)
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
            removeLabel = if (tracksEditable) stringResource(R.string.playlist_remove_song) else null,
            onRemove = if (tracksEditable) {
                {
                    indicesToRemoveDescending(selection.selected).forEach { model.removeAt(it) }
                    selection.clear()
                }
            } else {
                null
            },
            modifier = Modifier.align(Alignment.TopCenter),
        )
    }
    }
    when (dialog) {
        PlaylistDialog.Rename -> NameDialog(
            title = stringResource(R.string.playlist_rename_title),
            confirmLabel = stringResource(R.string.playlist_rename),
            initial = playlist?.name.orEmpty(),
            onCancel = { dialog = null },
            onConfirm = {
                model.rename(it)
                dialog = null
            },
        )
        PlaylistDialog.EditRules -> SmartPlaylistEditorDialog(
            title = stringResource(R.string.playlist_edit_rules),
            confirmLabel = stringResource(R.string.action_save),
            initialName = playlist?.name.orEmpty(),
            initialComment = playlist?.comment.orEmpty(),
            initialPublic = playlist?.isPublic == true,
            initialRulesJson = playlist?.rulesJson.orEmpty(),
            onDismiss = { dialog = null },
            onSave = { name, comment, public, rulesJson ->
                model.updateSmart(name, comment, public, rulesJson)
                dialog = null
            },
        )
        PlaylistDialog.Delete -> ConfirmDialog(
            title = stringResource(R.string.playlist_delete_title),
            text = stringResource(R.string.playlist_delete_text, playlist?.name.orEmpty()),
            confirmLabel = stringResource(R.string.playlist_delete),
            onConfirm = {
                model.delete()
                onBack()
            },
            onDismiss = { dialog = null },
            confirmModifier = Modifier.testTag(PlaylistTags.DeleteConfirm),
        )
        null -> Unit
    }
    exportedShare?.let { (name, code) ->
        ShareCodeDialog(
            title = stringResource(R.string.share_playlist_title),
            code = code,
            defaultFileName = "${name.ifBlank { "flutterplay-playlist" }}.txt",
            onDismiss = { exportedShare = null },
        )
    }
}

/** A song of a playlist of the user: a drag handle to reorder, and "Remove from playlist" in the menu of the song. */
@Composable
private fun OwnedSongRow(
    model: PlaylistDetailViewModel,
    song: SongRow,
    index: Int,
    playlistName: String?,
    selected: Boolean,
    onClick: () -> Unit,
    onLongClick: () -> Unit,
    onArtist: (String) -> Unit,
) {
    val songs = model.songs
    // The list has one row for each index, so a moved row does not travel to its new place: it jumps (no settle).
    val moved: (Int) -> Unit = { rows -> model.move(index, targetRow(index, rows, songs.count)) }
    val drag = rememberRowDrag(PlaylistRowHeight, settles = false, onDropped = moved)
    SongListRow(
        song = song,
        subtitle = song.artistName,
        selected = selected,
        onClick = onClick,
        onLongClick = onLongClick,
        onGoToArtist = { onArtist(song.artistId) },
        modifier = Modifier.draggedRow(drag).moveActions(index, songs.count, moved),
        handle = { DragHandle(drag, key = index) },
        menuEntries = listOf(MenuEntry(stringResource(R.string.playlist_remove_song), onClick = { model.removeAt(index) })),
    )
}

/** The height of a song row: the cover and the padding of the row. */
private val PlaylistRowHeight = RowCoverSize + 16.dp

/** The menu of a playlist. */
@Composable
private fun PlaylistMenu(
    owned: Boolean,
    isSmart: Boolean,
    public: Boolean,
    canSaveToDownloads: Boolean,
    onAddToPlaylist: () -> Unit,
    onSaveToDownloads: () -> Unit,
    onShare: () -> Unit,
    onEditRules: () -> Unit,
    onRename: () -> Unit,
    onSetPublic: (Boolean) -> Unit,
    onDelete: () -> Unit,
) {
    var expanded by remember { mutableStateOf(false) }
    Box {
        IconButton(onClick = { expanded = true }, shapes = IconButtonDefaults.shapes(), modifier = Modifier.testTag(PlaylistTags.Menu)) {
            Icon(painterResource(R.drawable.ic_more_vert), contentDescription = stringResource(R.string.action_more_options))
        }
        AppMenu(
            expanded = expanded,
            onDismiss = { expanded = false },
            entries = buildList {
                add(MenuEntry(stringResource(R.string.song_add_to_playlist), onClick = onAddToPlaylist))
                add(MenuEntry(stringResource(R.string.action_save_to_downloads), onClick = onSaveToDownloads, enabled = canSaveToDownloads))
                add(MenuEntry(stringResource(R.string.share_playlist), onClick = onShare))
                if (owned) {
                    if (isSmart) {
                        add(MenuEntry(stringResource(R.string.playlist_edit_rules), onClick = onEditRules))
                    }
                    add(MenuEntry(stringResource(R.string.playlist_rename), onClick = onRename))
                    add(
                        MenuEntry(
                            stringResource(if (public) R.string.playlist_make_private else R.string.playlist_make_public),
                            onClick = { onSetPublic(!public) },
                        ),
                    )
                    add(MenuEntry(stringResource(R.string.playlist_delete), onClick = onDelete))
                }
            },
        )
    }
}
