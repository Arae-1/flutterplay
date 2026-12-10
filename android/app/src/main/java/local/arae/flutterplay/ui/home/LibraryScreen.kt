// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.home

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.launch
import local.arae.flutterplay.R
import local.arae.flutterplay.ui.common.ListTag
import local.arae.flutterplay.core.AlbumListKind
import local.arae.flutterplay.core.NoticeView
import local.arae.flutterplay.data.CoreSession
import local.arae.flutterplay.navigation.AlbumListId
import local.arae.flutterplay.navigation.Destination
import local.arae.flutterplay.ui.common.ScreenTitle
import local.arae.flutterplay.ui.common.bottomListPadding
import local.arae.flutterplay.ui.common.rememberSyncing

/** The list of the Library screen: the albums that were added last. */
class LibraryViewModel(private val core: CoreSession) : ViewModel() {
    val newest = HomeAlbumList(core, AlbumListKind.NEWEST)

    var refreshing by mutableStateOf(false)
        private set

    init {
        viewModelScope.launch { newest.load(force = false) }
        viewModelScope.launch { core.playableOnly.drop(1).collect { newest.load(force = false) } }
    }

    /** Ask the server to scan for new media, sync the library, and reload the newest albums. */
    fun rescan() {
        if (refreshing) return
        if (core.playableOnly.value) return core.postNotice(NoticeView.OfflineNotPossible)
        refreshing = true
        viewModelScope.launch {
            try {
                if (core.syncLibraryAndWait(rescan = true)) {
                    newest.load(force = true)
                }
            } finally {
                refreshing = false
            }
        }
    }
}

@Composable
fun LibraryScreen(
    model: LibraryViewModel,
    onOpen: (Destination) -> Unit,
    onSearch: () -> Unit,
    onSettings: () -> Unit,
    onAlbum: (String) -> Unit,
) {
    val newestTitle = stringResource(R.string.section_recently_added)
    val listState = rememberSaveable("library", saver = LazyListState.Saver) { LazyListState() }
    val syncing = rememberSyncing()
    val busy = model.refreshing || syncing
    Column(modifier = Modifier.fillMaxSize()) {
        HomeTopRow(
            onSearch = onSearch,
            onSettings = onSettings,
            onGroup = { onOpen(Destination.Group) },
            actions = {
                IconButton(
                    onClick = model::rescan,
                    enabled = !busy,
                    shapes = IconButtonDefaults.shapes(),
                ) {
                    if (busy) {
                        CircularProgressIndicator(modifier = Modifier.size(18.dp), strokeWidth = 2.dp)
                    } else {
                        Icon(
                            painterResource(R.drawable.ic_refresh),
                            contentDescription = stringResource(R.string.action_rescan_library),
                        )
                    }
                }
            },
        )
        PullToRefreshBox(
            isRefreshing = model.refreshing,
            onRefresh = model::rescan,
            modifier = Modifier.weight(1f),
        ) {
            LazyColumn(
                state = listState,
                contentPadding = bottomListPadding(),
                modifier = Modifier.fillMaxSize().testTag(ListTag),
            ) {
                item(key = "title") {
                    Column {
                        ScreenTitle(title = stringResource(R.string.tab_library))
                        Spacer(Modifier.height(16.dp))
                    }
                }
                item(key = "tiles") { TileGrid(tiles = Tile.library, onOpen = onOpen) }
                albumSection(
                    key = "newest",
                    title = newestTitle,
                    list = model.newest,
                    onSeeAll = { onOpen(Destination.AlbumList(AlbumListId.NEWEST)) },
                    onAlbum = onAlbum,
                )
            }
        }
    }
}
