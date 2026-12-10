// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.home

import local.arae.flutterplay.ui.common.itemMotion
import androidx.compose.material3.IconButtonDefaults
import local.arae.flutterplay.ui.common.AppMenuPopup
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.launch
import local.arae.flutterplay.core.NoticeView
import local.arae.flutterplay.R
import local.arae.flutterplay.ui.common.ListTag
import local.arae.flutterplay.core.AlbumListKind
import local.arae.flutterplay.data.CoreSession
import local.arae.flutterplay.navigation.Destination
import local.arae.flutterplay.ui.common.AlbumCard
import local.arae.flutterplay.ui.common.ListMessage
import local.arae.flutterplay.ui.common.LocalCore
import local.arae.flutterplay.ui.common.LocalSettings
import local.arae.flutterplay.ui.common.ScreenMargin
import local.arae.flutterplay.ui.common.ScreenTitle
import local.arae.flutterplay.ui.common.SectionHeader
import local.arae.flutterplay.ui.common.TopRow
import local.arae.flutterplay.ui.common.bottomListPadding

/** The lists of the Home screen and the pull to refresh. */
class HomeViewModel(private val core: CoreSession) : ViewModel() {
    val recent = HomeAlbumList(core, AlbumListKind.RECENT)
    val frequent = HomeAlbumList(core, AlbumListKind.FREQUENT)
    val random = HomeAlbumList(core, AlbumListKind.RANDOM)
    private val lists = listOf(recent, frequent, random)

    /** The list of a section. */
    fun list(section: HomeSection): HomeAlbumList = when (section) {
        HomeSection.RecentlyPlayed -> recent
        HomeSection.FrequentlyPlayed -> frequent
        HomeSection.RandomAlbums -> random
    }

    var refreshing by mutableStateOf(false)
        private set

    init {
        viewModelScope.launch { loadAll(force = false) }
        // The lists change with the offline mode.
        viewModelScope.launch { core.playableOnly.drop(1).collect { loadAll(force = false) } }
    }

    /** The user pulled down: ask the server for all lists. Offline mode needs no refresh: the user gets the message instead. */
    fun refresh() {
        if (refreshing) return
        if (core.playableOnly.value) return core.postNotice(NoticeView.OfflineNotPossible)
        refreshing = true
        viewModelScope.launch {
            try {
                loadAll(force = true)
            } finally {
                refreshing = false
            }
        }
    }

    private suspend fun loadAll(force: Boolean) = coroutineScope {
        lists.map { async { it.load(force) } }.awaitAll()
    }

    /** All lists failed and none has a row: the screen tells the user. */
    val unreachable: Boolean
        get() = lists.all { it.loaded && it.failed && it.albums.isEmpty() }
}

/** The top row of Home and Library: optional [actions], group listening, search, settings, and account. */
@Composable
fun HomeTopRow(
    onSearch: () -> Unit,
    onSettings: () -> Unit,
    onGroup: () -> Unit = {},
    actions: @Composable RowScope.() -> Unit = {},
) {
    TopRow {
        actions()
        IconButton(onClick = onGroup, shapes = IconButtonDefaults.shapes()) {
            Icon(painterResource(R.drawable.ic_group), contentDescription = stringResource(R.string.group_title))
        }
        IconButton(onClick = onSearch, shapes = IconButtonDefaults.shapes()) {
            Icon(painterResource(R.drawable.ic_search), contentDescription = stringResource(R.string.tab_search))
        }
        IconButton(onClick = onSettings, shapes = IconButtonDefaults.shapes()) {
            Icon(painterResource(R.drawable.ic_settings), contentDescription = stringResource(R.string.tab_settings))
        }
        AccountButton()
    }
}

/** The account icon. Its menu shows the user and the server. */
@Composable
private fun AccountButton() {
    val session by LocalCore.current.session.collectAsStateWithLifecycle()
    var expanded by remember { mutableStateOf(false) }
    Box {
        IconButton(onClick = { expanded = true }, shapes = IconButtonDefaults.shapes()) {
            Icon(painterResource(R.drawable.ic_person), contentDescription = stringResource(R.string.action_account))
        }
        AppMenuPopup(expanded = expanded, onDismiss = { expanded = false }) {
            Column(modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp)) {
                Text(
                    text = session?.userName.orEmpty(),
                    style = MaterialTheme.typography.titleMedium,
                    color = MaterialTheme.colorScheme.onSurface,
                )
                Text(
                    text = session?.serverUrl.orEmpty(),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
    }
}

/** A section of the Home screen: the title with "See all", and a row of album covers. */
fun LazyListScope.albumSection(
    key: String,
    title: String,
    list: HomeAlbumList,
    onSeeAll: () -> Unit,
    onAlbum: (String) -> Unit,
) {
    if (list.loaded && list.albums.isEmpty()) return
    item(key = "$key-header") {
        Column {
            Spacer(Modifier.height(24.dp))
            SectionHeader(title = title, onSeeAll = onSeeAll)
        }
    }
    item(key = "$key-row") {
        val rowState = rememberSaveable(key, saver = LazyListState.Saver) { LazyListState() }
        LazyRow(
            state = rowState,
            contentPadding = PaddingValues(horizontal = ScreenMargin),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            items(list.albums, key = { it.id }) { album ->
                AlbumCard(album = album, width = AlbumCardWidth, onClick = { onAlbum(album.id) }, modifier = itemMotion())
            }
        }
    }
}

private val AlbumCardWidth = 164.dp

@Composable
fun HomeScreen(
    model: HomeViewModel,
    onOpen: (Destination) -> Unit,
    onSearch: () -> Unit,
    onSettings: () -> Unit,
    onAlbum: (String) -> Unit,
) {
    val settings = LocalSettings.current
    val titles = HomeSection.entries.associateWith { stringResource(it.title) }
    val listState = rememberSaveable("home", saver = LazyListState.Saver) { LazyListState() }
    Column(modifier = Modifier.fillMaxSize()) {
        HomeTopRow(onSearch = onSearch, onSettings = onSettings, onGroup = { onOpen(Destination.Group) })
        PullToRefreshBox(isRefreshing = model.refreshing, onRefresh = model::refresh, modifier = Modifier.weight(1f)) {
            LazyColumn(state = listState, contentPadding = bottomListPadding(), modifier = Modifier.fillMaxSize().testTag(ListTag)) {
                item(key = "title") {
                    Column {
                        ScreenTitle(title = stringResource(R.string.tab_home))
                        Spacer(Modifier.height(16.dp))
                    }
                }
                item(key = "tiles") { TileGrid(tiles = settings.shownTiles, onOpen = onOpen, columns = settings.homeColumns) }
                for (section in settings.shownSections) {
                    albumSection(
                        key = section.name,
                        title = titles.getValue(section),
                        list = model.list(section),
                        onSeeAll = { onOpen(Destination.AlbumList(section.list)) },
                        onAlbum = onAlbum,
                    )
                }
                if (model.unreachable) {
                    item(key = "unreachable") { ListMessage(stringResource(R.string.error_home)) }
                }
            }
        }
    }
}
