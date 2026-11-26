// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay.ui.detail

import androidx.compose.material3.IconButtonDefaults
import local.arae.araeplay.ui.common.MenuEntry
import local.arae.araeplay.ui.common.AppMenu
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.foundation.layout.Box
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.launch
import local.arae.araeplay.R
import local.arae.araeplay.ui.player.LocalPlaybackActions
import local.arae.araeplay.ui.common.ListTag
import local.arae.araeplay.core.ListFilter
import local.arae.araeplay.core.PlaylistRow
import local.arae.araeplay.core.SongRow
import local.arae.araeplay.data.CoreSession
import local.arae.araeplay.ui.common.ListLoading
import local.arae.araeplay.ui.common.ListMessage
import local.arae.araeplay.ui.common.ListPage
import local.arae.araeplay.ui.common.FastScrollMinRows
import local.arae.araeplay.ui.common.FastScrollbar
import local.arae.araeplay.ui.common.ListRowPlaceholder
import local.arae.araeplay.ui.common.PageEffect
import local.arae.araeplay.ui.common.detailScrollPadding
import local.arae.araeplay.ui.common.PagedList
import local.arae.araeplay.ui.common.PagedListStatus
import local.arae.araeplay.ui.common.SongListRow
import local.arae.araeplay.ui.common.bottomListPadding
import local.arae.araeplay.ui.common.countText
import local.arae.araeplay.ui.common.reloadOnLibraryChange
import local.arae.araeplay.ui.common.rememberSyncing

/** The playlist and its songs. */
class PlaylistDetailViewModel(private val core: CoreSession, val id: String) : ViewModel() {
    var playlist: PlaylistRow? by mutableStateOf(null)
        private set
    var missing: Boolean by mutableStateOf(false)
        private set

    val songs = PagedList(viewModelScope) { offset, limit ->
        core.library.songs(ListFilter(playlistId = id), offset, limit).let { ListPage(it.rows, it.total) }
    }

    init {
        loadPlaylist()
        reloadOnLibraryChange(core) {
            loadPlaylist()
            songs.refresh()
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
}

@Composable
fun PlaylistDetailScreen(
    model: PlaylistDetailViewModel,
    onBack: () -> Unit,
    onArtist: (String) -> Unit,
) {
    val playlist = model.playlist
    val actions = LocalPlaybackActions.current
    val songs = model.songs
    val state = rememberLazyListState()
    Box(modifier = Modifier.fillMaxSize()) {
    LazyColumn(state = state, contentPadding = bottomListPadding(), modifier = Modifier.fillMaxSize().testTag(ListTag)) {
        item(key = "hero") { DetailHero(coverArtId = playlist?.coverArtId.orEmpty(), onBack = onBack) }
        if (playlist != null) {
            item(key = "title") {
                DetailTitle(
                    title = playlist.name,
                    meta = metaLine(
                        playlist.owner,
                        countText(R.plurals.count_songs, playlist.songCount),
                        minutesText(playlist.durationMs),
                    ),
                )
            }
            item(key = "actions") {
                ActionRow {
                    PlayListButton(ListFilter(playlistId = model.id))
                    ShuffleListButton(ListFilter(playlistId = model.id))
                    PlaylistMenu()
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
            } else {
                SongListRow(
                    song = song,
                    subtitle = song.artistName,
                    onClick = { actions.playList(ListFilter(playlistId = model.id), index) },
                    onGoToArtist = { onArtist(song.artistId) },
                )
            }
        }
        item(key = "status") { PagedListStatus(songs, rememberSyncing(), stringResource(R.string.empty_songs)) }
    }
    if (songs.count > FastScrollMinRows) FastScrollbar(state = state, contentPadding = detailScrollPadding())
    }
}

/** The menu of a playlist. The playlist writes (rename, delete) are not part of this milestone: the entries only close the menu. */
@Composable
private fun PlaylistMenu() {
    var expanded by remember { mutableStateOf(false) }
    Box {
        IconButton(onClick = { expanded = true }, shapes = IconButtonDefaults.shapes()) {
            Icon(painterResource(R.drawable.ic_more_vert), contentDescription = stringResource(R.string.action_more_options))
        }
        AppMenu(
            expanded = expanded,
            onDismiss = { expanded = false },
            entries = listOf(R.string.playlist_rename, R.string.playlist_delete).map { MenuEntry(stringResource(it), onClick = {}) },
        )
    }
}
