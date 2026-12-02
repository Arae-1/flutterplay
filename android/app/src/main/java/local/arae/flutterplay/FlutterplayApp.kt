// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay

import androidx.compose.animation.AnimatedVisibility
import local.arae.flutterplay.ui.player.PlayerLayer
import local.arae.flutterplay.navigation.TabMetadata
import local.arae.flutterplay.navigation.ScreenFrame
import local.arae.flutterplay.navigation.NavTransitions
import local.arae.flutterplay.core.QueueRow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.geometry.Rect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.animation.scaleOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import local.arae.flutterplay.core.MarkKind
import local.arae.flutterplay.ui.player.LocalPlaybackActions
import local.arae.flutterplay.ui.player.LocalPlaybackFacts
import local.arae.flutterplay.ui.player.PillSong
import local.arae.flutterplay.ui.player.PlaybackActions
import local.arae.flutterplay.ui.player.rememberNotificationPermission
import local.arae.flutterplay.ui.player.PlaybackFacts
import local.arae.flutterplay.ui.player.PlaylistPicker
import local.arae.flutterplay.ui.player.QueueScreen
import local.arae.flutterplay.ui.player.rememberPositionMs
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import androidx.lifecycle.viewmodel.navigation3.rememberViewModelStoreNavEntryDecorator
import androidx.navigation3.runtime.NavKey
import androidx.navigation3.runtime.entryProvider
import androidx.navigation3.runtime.rememberNavBackStack
import androidx.navigation3.runtime.rememberSaveableStateHolderNavEntryDecorator
import androidx.navigation3.ui.NavDisplay
import local.arae.flutterplay.core.GroupErrorKind
import local.arae.flutterplay.core.GroupEventView
import local.arae.flutterplay.core.ListFilter
import local.arae.flutterplay.core.ListKind
import local.arae.flutterplay.core.SortScope
import local.arae.flutterplay.ui.group.GroupBar
import local.arae.flutterplay.ui.group.GroupEntrySheet
import local.arae.flutterplay.ui.group.GroupScreen
import local.arae.flutterplay.ui.group.GroupSessionEndedDialog
import local.arae.flutterplay.ui.group.JoinGroupSheet
import local.arae.flutterplay.ui.group.StartGroupSheet
import local.arae.flutterplay.ui.group.snackbarMessage
import androidx.compose.ui.platform.LocalResources
import local.arae.flutterplay.data.CoreSession
import local.arae.flutterplay.navigation.BottomBar
import local.arae.flutterplay.navigation.BottomBarHeight
import local.arae.flutterplay.navigation.Destination
import local.arae.flutterplay.navigation.Tab
import local.arae.flutterplay.ui.common.ListPage
import local.arae.flutterplay.ui.common.NoticeHost
import local.arae.flutterplay.ui.common.OfflineBar
import local.arae.flutterplay.ui.common.ShareImportDialog
import local.arae.flutterplay.ui.downloads.DownloadsScreen
import local.arae.flutterplay.navigation.SettingsPage
import local.arae.flutterplay.data.offlineBarShown
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.statusBarsPadding
import local.arae.flutterplay.ui.common.LocalBottomInset
import local.arae.flutterplay.ui.common.LocalCore
import local.arae.flutterplay.ui.common.LocalSettings
import local.arae.flutterplay.ui.detail.AlbumDetailScreen
import local.arae.flutterplay.ui.detail.AlbumDetailViewModel
import local.arae.flutterplay.ui.detail.ArtistDetailScreen
import local.arae.flutterplay.ui.detail.ArtistDetailViewModel
import local.arae.flutterplay.ui.detail.PlaylistDetailScreen
import local.arae.flutterplay.ui.detail.PlaylistDetailViewModel
import local.arae.flutterplay.ui.home.HomeScreen
import local.arae.flutterplay.ui.home.HomeViewModel
import local.arae.flutterplay.ui.home.LibraryScreen
import local.arae.flutterplay.ui.home.LibraryViewModel
import local.arae.flutterplay.ui.lists.AlbumKindScreen
import local.arae.flutterplay.ui.lists.AlbumKindViewModel
import local.arae.flutterplay.ui.lists.AlbumsScreen
import local.arae.flutterplay.ui.lists.ArtistsScreen
import local.arae.flutterplay.ui.lists.BookmarksScreen
import local.arae.flutterplay.ui.lists.BookmarksViewModel
import local.arae.flutterplay.ui.radio.RadioScreen
import local.arae.flutterplay.ui.radio.RadioViewModel
import local.arae.flutterplay.ui.lists.FavouritesScreen
import local.arae.flutterplay.ui.lists.FavouritesViewModel
import local.arae.flutterplay.ui.lists.GenresScreen
import local.arae.flutterplay.ui.lists.HistoryScreen
import local.arae.flutterplay.ui.lists.HistoryViewModel
import local.arae.flutterplay.ui.lists.LibraryListViewModel
import local.arae.flutterplay.ui.lists.PlaylistsScreen
import local.arae.flutterplay.ui.lists.SongsScreen
import local.arae.flutterplay.ui.lists.StatsScreen
import local.arae.flutterplay.ui.lists.StatsViewModel
import local.arae.flutterplay.ui.player.NowPlayingPill
import local.arae.flutterplay.ui.settings.EqualizerPage
import local.arae.flutterplay.ui.settings.VisualiserSettingsPage
import local.arae.flutterplay.ui.settings.SettingsDetailScreen
import local.arae.flutterplay.ui.settings.SettingsModel
import local.arae.flutterplay.ui.settings.SettingsRoot
import local.arae.flutterplay.ui.search.SearchScreen
import local.arae.flutterplay.ui.search.SearchViewModel

/** The space under the last row of a list that the pill covers (ANDROID_DESIGN.md, section 4). */
private val PillClearance = 66.dp

/** The scale at which the pill starts and ends when it appears and disappears. */
private const val PillEnterScale = 0.9f

/** The ViewModel of a screen. The factory gets the core. The entry of the back stack owns the ViewModel. */
@Composable
private inline fun <reified VM : ViewModel> coreViewModel(crossinline create: (CoreSession) -> VM): VM {
    val core = LocalCore.current
    return viewModel(factory = viewModelFactory { initializer { create(core) } })
}

/** The shell of the app: the screens of the tabs, the bottom bar, and the pill. The caller sets the theme and the settings. */
@Composable
fun FlutterplayApp() {
    val backStack = rememberNavBackStack(Destination.Home)
    val current = Tab.ofStack(backStack)
    val top = backStack.lastOrNull()
    val showsChrome = current.showsBar &&
        top != Destination.Group &&
        top != Destination.Settings &&
        top !is Destination.SettingsDetail &&
        top != Destination.Equalizer &&
        top != Destination.Visualiser
    val settings = LocalSettings.current
    val barTabs = settings.barTabs
    val hiddenTabs = settings.hiddenTabs
    val navigationBottom = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
    val bottomInset = if (showsChrome) BottomBarHeight + navigationBottom + PillClearance else navigationBottom

    val core = LocalCore.current
    val app = LocalContext.current.applicationContext as FlutterplayApplication
    val offline by core.offline.collectAsStateWithLifecycle()
    val session by core.session.collectAsStateWithLifecycle()
    val barShown = offlineBarShown(offline.kind)
    val scope = rememberCoroutineScope()
    val playerState = core.player.collectAsStateWithLifecycle()
    val queueState = core.queue.collectAsStateWithLifecycle()
    // The player state changes four times each second. The derived values change only when the song or a mode changes,
    // so the shell does not recompose with the position.
    val currentRow by remember {
        derivedStateOf {
            val id = playerState.value?.currentEntryId ?: 0uL
            queueState.value.firstOrNull { it.entryId == id }
        }
    }
    val facts by remember {
        derivedStateOf {
            PlaybackFacts(
                currentSongId = currentRow?.song?.id,
                playing = playerState.value?.playing == true,
                shuffle = playerState.value?.shuffle == true,
            )
        }
    }
    val motion = MaterialTheme.motionScheme
    val transitions = remember(motion) { NavTransitions(motion) }
    var playerOpen by rememberSaveable { mutableStateOf(false) }
    var pillBounds by remember { mutableStateOf<Rect?>(null) }
    // The pill keeps its last song while it leaves, so the exit has something to show.
    var lastRow by remember { mutableStateOf<QueueRow?>(null) }
    LaunchedEffect(currentRow) { currentRow?.let { lastRow = it } }
    var picking by remember { mutableStateOf<List<String>?>(null) }
    val beforePlayback = rememberNotificationPermission()
    val actions = remember(core, scope, beforePlayback) { PlaybackActions(core, scope, beforePlayback) { picking = it } }
    val position = rememberPositionMs(core)

    val open: (NavKey) -> Unit = { key -> backStack.add(key) }
    val selectTab: (Tab) -> Unit = { tab -> backStack.selectTab(tab.destination) }
    // The notification of the downloads asks for the screen "Downloads".
    val downloadsRequested by app.downloadsRequested.collectAsStateWithLifecycle()
    LaunchedEffect(downloadsRequested) {
        if (downloadsRequested) {
            app.downloadsRequested.value = false
            backStack.selectTab(Destination.Downloads)
        }
    }
    var incomingShareText by rememberSaveable { mutableStateOf<String?>(null) }
    val sharedTextRequested by app.sharedTextRequested.collectAsStateWithLifecycle()
    LaunchedEffect(sharedTextRequested) {
        val text = sharedTextRequested
        if (text != null) {
            app.sharedTextRequested.value = null
            incomingShareText = text
        }
    }
    val back: () -> Unit = { if (backStack.size > 1) backStack.removeLastOrNull() }
    val openAlbum: (String) -> Unit = { open(Destination.AlbumDetail(it)) }
    val openArtist: (String) -> Unit = { open(Destination.ArtistDetail(it)) }

    val resources = LocalResources.current
    val groupState by core.group.collectAsStateWithLifecycle()
    var groupEntryOpen by rememberSaveable { mutableStateOf(false) }
    var startGroupOpen by rememberSaveable { mutableStateOf(false) }
    var joinGroupOpen by rememberSaveable { mutableStateOf(false) }
    var joinPrefill by remember { mutableStateOf<local.arae.flutterplay.data.LastJoinAttempt?>(null) }
    var sessionEndedError by remember { mutableStateOf<GroupErrorKind?>(null) }

    LaunchedEffect(core) {
        core.groupEvents.collect { event ->
            when (event) {
                is GroupEventView.SessionEnded -> sessionEndedError = event.error
                else -> event.snackbarMessage(resources)?.let { core.postMessage(it) }
            }
        }
    }

    Surface(modifier = Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.surface, contentColor = MaterialTheme.colorScheme.onSurface) {
      Box(modifier = Modifier.fillMaxSize()) {
        CompositionLocalProvider(
            LocalBottomInset provides bottomInset,
            LocalPlaybackFacts provides facts,
            LocalPlaybackActions provides actions,
        ) {
            val groupBarShown = groupState?.inGroup == true && backStack.lastOrNull() != Destination.Group
            val topBarShown = barShown || groupBarShown
            Column(modifier = Modifier.fillMaxSize()) {
            AnimatedVisibility(
                visible = barShown,
                enter = slideInVertically(motion.defaultSpatialSpec()) { -it },
                exit = slideOutVertically(motion.defaultSpatialSpec()) { -it },
            ) {
                OfflineBar(
                    offline = offline,
                    pendingWrites = session?.pendingWrites ?: 0,
                    onOpen = { selectTab(Tab.Downloads) },
                    onGoOnline = { app.setWorkOffline(false) },
                    modifier = Modifier.statusBarsPadding(),
                )
            }
            AnimatedVisibility(
                visible = groupBarShown,
                enter = slideInVertically(motion.defaultSpatialSpec()) { -it },
                exit = slideOutVertically(motion.defaultSpatialSpec()) { -it },
            ) {
                groupState?.let { state ->
                    GroupBar(
                        state = state,
                        onOpen = { open(Destination.Group) },
                        modifier = if (barShown) Modifier else Modifier.statusBarsPadding(),
                    )
                }
            }
            Box(modifier = Modifier.weight(1f).fillMaxWidth().then(if (topBarShown) Modifier.consumeWindowInsets(WindowInsets.statusBars) else Modifier)) {
            NavDisplay(
                backStack = backStack,
                onBack = back,
                entryDecorators = listOf(
                    rememberSaveableStateHolderNavEntryDecorator(),
                    rememberViewModelStoreNavEntryDecorator(),
                    ScreenFrame,
                ),
                transitionSpec = transitions.forward,
                popTransitionSpec = transitions.back,
                predictivePopTransitionSpec = transitions.predictiveBack,
                entryProvider = entryProvider<NavKey> {
                    entry<Destination.Home>(metadata = TabMetadata) {
                        HomeScreen(
                            model = coreViewModel { HomeViewModel(it) },
                            onOpen = open,
                            onSearch = { selectTab(Tab.Search) },
                            onSettings = { selectTab(Tab.Settings) },
                            onAlbum = openAlbum,
                        )
                    }
                    entry<Destination.Library>(metadata = TabMetadata) {
                        LibraryScreen(
                            model = coreViewModel { LibraryViewModel(it) },
                            onOpen = open,
                            onSearch = { selectTab(Tab.Search) },
                            onSettings = { selectTab(Tab.Settings) },
                            onAlbum = openAlbum,
                        )
                    }
                    entry<Destination.Search>(metadata = TabMetadata) {
                        SearchScreen(
                            model = coreViewModel { SearchViewModel(it) },
                            onBack = back,
                            onArtist = openArtist,
                            onAlbum = openAlbum,
                            onSong = { song -> actions.playSongs(listOf(song.id), 0) },
                        )
                    }
                    entry<Destination.Queue>(metadata = TabMetadata) {
                        QueueScreen(core, onOpenGroup = { open(Destination.Group) })
                    }
                    entry<Destination.Group> {
                        GroupScreen(core = core, onBack = back)
                    }
                    entry<Destination.Settings>(metadata = TabMetadata) {
                        SettingsRoot(onBack = back, onOpen = { page -> open(Destination.SettingsDetail(page)) })
                    }
                    entry<Destination.SettingsDetail> { key ->
                        val app = LocalContext.current.applicationContext as FlutterplayApplication
                        SettingsDetailScreen(
                            page = key.page,
                            model = viewModel(factory = viewModelFactory { initializer { SettingsModel(app) } }),
                            onBack = back,
                            onOpenEqualizer = { open(Destination.Equalizer) },
                            onOpenVisualiser = { open(Destination.Visualiser) },
                        )
                    }
                    entry<Destination.Equalizer> {
                        val app = LocalContext.current.applicationContext as FlutterplayApplication
                        EqualizerPage(
                            settings = LocalSettings.current,
                            model = viewModel(factory = viewModelFactory { initializer { SettingsModel(app) } }),
                            onBack = back,
                        )
                    }
                    entry<Destination.Visualiser> {
                        val app = LocalContext.current.applicationContext as FlutterplayApplication
                        VisualiserSettingsPage(
                            settings = LocalSettings.current,
                            model = viewModel(factory = viewModelFactory { initializer { SettingsModel(app) } }),
                            onBack = back,
                        )
                    }
                    entry<Destination.Downloads>(metadata = TabMetadata) {
                        DownloadsScreen(
                            onBack = back,
                            onOpenAlbum = openAlbum,
                            onOpenPlaylist = { open(Destination.PlaylistDetail(it)) },
                            onSettings = { open(Destination.SettingsDetail(SettingsPage.Downloads)) },
                        )
                    }
                    entry<Destination.Playlists>(metadata = TabMetadata) {
                        PlaylistsScreen(
                            model = coreViewModel { core ->
                                LibraryListViewModel(
                                    core = core,
                                    kind = ListKind.PLAYLISTS,
                                    sortScope = SortScope.PLAYLISTS,
                                    initialBaseFilter = ListFilter(ownPlaylistsOnly = true),
                                    initialSort = settings.sortOrders[SortScope.PLAYLISTS],
                                    onSortSaved = { scope, order ->
                                        app.settings.update { it.copy(sortOrders = it.sortOrders + (scope to order)) }
                                    },
                                ) { filter, offset, limit ->
                                    core.library.playlists(filter, offset, limit).let { ListPage(it.rows, it.total) }
                                }
                            },
                            onBack = back,
                            onPlaylist = { open(Destination.PlaylistDetail(it)) },
                        )
                    }
                    entry<Destination.Favourites>(metadata = TabMetadata) {
                        val favTitle = stringResource(R.string.tab_favourites)
                        FavouritesScreen(
                            model = coreViewModel { FavouritesViewModel(it) },
                            onBack = back,
                            onArtist = openArtist,
                            onAlbum = openAlbum,
                            onSong = { song -> actions.playSongs(listOf(song.id), 0, sourceLabel = favTitle) },
                        )
                    }
                    entry<Destination.Albums> {
                        AlbumsScreen(
                            model = coreViewModel { albumListModel(it, ListFilter(), settings, app) },
                            title = stringResource(R.string.title_albums),
                            onBack = back,
                            onAlbum = openAlbum,
                        )
                    }
                    entry<Destination.GenreAlbums> { key ->
                        AlbumsScreen(
                            model = coreViewModel { albumListModel(it, ListFilter(genre = key.genre), settings, app) },
                            title = key.genre,
                            onBack = back,
                            onAlbum = openAlbum,
                        )
                    }
                    entry<Destination.Artists> {
                        ArtistsScreen(
                            model = coreViewModel { core ->
                                LibraryListViewModel(
                                    core = core,
                                    kind = ListKind.ARTISTS,
                                    sortScope = SortScope.ARTISTS,
                                    initialSort = settings.sortOrders[SortScope.ARTISTS],
                                    onSortSaved = { scope, order ->
                                        app.settings.update { it.copy(sortOrders = it.sortOrders + (scope to order)) }
                                    },
                                ) { filter, offset, limit ->
                                    core.library.artists(filter, offset, limit).let { ListPage(it.rows, it.total) }
                                }
                            },
                            onBack = back,
                            onArtist = openArtist,
                        )
                    }
                    entry<Destination.Songs> {
                        SongsScreen(
                            model = coreViewModel { core ->
                                LibraryListViewModel(
                                    core = core,
                                    kind = ListKind.SONGS,
                                    sortScope = SortScope.SONGS,
                                    initialSort = settings.sortOrders[SortScope.SONGS],
                                    onSortSaved = { scope, order ->
                                        app.settings.update { it.copy(sortOrders = it.sortOrders + (scope to order)) }
                                    },
                                ) { filter, offset, limit ->
                                    core.library.songs(filter, offset, limit).let { ListPage(it.rows, it.total) }
                                }
                            },
                            onBack = back,
                            onArtist = openArtist,
                        )
                    }
                    entry<Destination.Genres> {
                        GenresScreen(
                            model = coreViewModel { core ->
                                LibraryListViewModel(core, ListKind.GENRES, null) { filter, offset, limit ->
                                    core.library.genres(filter, offset, limit).let { ListPage(it.rows, it.total) }
                                }
                            },
                            onBack = back,
                            onGenre = { open(Destination.GenreAlbums(it)) },
                        )
                    }
                    entry<Destination.Bookmarks> {
                        BookmarksScreen(
                            model = coreViewModel { BookmarksViewModel(it) },
                            onBack = back,
                        )
                    }
                    entry<Destination.History> {
                        HistoryScreen(
                            model = coreViewModel { HistoryViewModel(it) },
                            onBack = back,
                            onArtist = openArtist,
                        )
                    }
                    entry<Destination.Stats> {
                        StatsScreen(
                            model = coreViewModel { StatsViewModel(it) },
                            onBack = back,
                            onArtist = openArtist,
                            onAlbum = openAlbum,
                        )
                    }
                    entry<Destination.Radio> {
                        RadioScreen(
                            model = coreViewModel { RadioViewModel(it) },
                            onBack = back,
                        )
                    }
                    entry<Destination.AlbumList> { key ->
                        AlbumKindScreen(
                            model = coreViewModel { AlbumKindViewModel(it, key.list) },
                            onBack = back,
                            onAlbum = openAlbum,
                        )
                    }
                    entry<Destination.AlbumDetail> { key ->
                        AlbumDetailScreen(
                            model = coreViewModel { AlbumDetailViewModel(it, key.id) },
                            onBack = back,
                            onArtist = openArtist,
                        )
                    }
                    entry<Destination.ArtistDetail> { key ->
                        ArtistDetailScreen(
                            model = coreViewModel { ArtistDetailViewModel(it, key.id) },
                            onBack = back,
                            onAlbum = openAlbum,
                            onArtist = openArtist,
                        )
                    }
                    entry<Destination.PlaylistDetail> { key ->
                        PlaylistDetailScreen(
                            model = coreViewModel { PlaylistDetailViewModel(it, key.id) },
                            onBack = back,
                            onArtist = openArtist,
                        )
                    }
                },
            )
            }
            }
        }
        AnimatedVisibility(
            visible = showsChrome,
            modifier = Modifier.align(Alignment.BottomCenter),
            enter = slideInVertically(motion.defaultSpatialSpec()) { it },
            exit = slideOutVertically(motion.defaultSpatialSpec()) { it },
        ) {
            Column {
                AnimatedVisibility(
                    visible = currentRow != null,
                    enter = slideInVertically(motion.defaultSpatialSpec()) { it } + scaleIn(motion.defaultSpatialSpec(), initialScale = PillEnterScale),
                    exit = slideOutVertically(motion.defaultSpatialSpec()) { it } + scaleOut(motion.defaultSpatialSpec(), targetScale = PillEnterScale),
                ) {
                    (currentRow ?: lastRow)?.let { row ->
                        val canControl = groupState?.inGroup != true || groupState?.canControl == true
                        val hostControlsText = stringResource(R.string.group_refused_not_allowed)
                        Column {
                            NowPlayingPill(
                                song = PillSong(row.song.title, row.song.artistName, row.song.coverArtId, row.song.starred),
                                playing = facts.playing,
                                progress = {
                                    val duration = playerState.value?.durationMs ?: 0L
                                    if (duration > 0) position.value.toFloat() / duration else 0f
                                },
                                onOpen = { playerOpen = true },
                                onPrevious = { if (canControl) core.library.previous() else core.postMessage(hostControlsText) },
                                onPlayPause = { if (canControl) core.library.togglePlayPause() else core.postMessage(hostControlsText) },
                                onNext = { if (canControl) core.library.next() else core.postMessage(hostControlsText) },
                                onFavourite = { actions.setFavourite(MarkKind.SONG, row.song.id, !row.song.starred) },
                                modifier = Modifier.padding(horizontal = 8.dp).onGloballyPositioned { pillBounds = it.boundsInRoot() },
                                showProgressFill = settings.progressFill,
                            )
                            Spacer(Modifier.height(8.dp))
                        }
                    }
                }
                BottomBar(
                    tabs = barTabs,
                    hidden = hiddenTabs,
                    selected = current,
                    onSelect = selectTab,
                )
                Spacer(Modifier.fillMaxWidth().background(MaterialTheme.colorScheme.surfaceContainer).navigationBarsPadding())
            }
        }
        PlayerLayer(
            open = playerOpen && currentRow != null,
            core = core,
            pillBounds = { if (showsChrome) pillBounds else null },
            onClose = { playerOpen = false },
            onAlbum = openAlbum,
            onArtist = openArtist,
            onPickPlaylist = { picking = it },
            onEqualizer = { open(Destination.Equalizer) },
            onGroup = {
                if (groupState?.inGroup == true) {
                    open(Destination.Group)
                } else {
                    groupEntryOpen = true
                }
            },
        )
        if (groupEntryOpen) {
            GroupEntrySheet(
                available = groupState?.available ?: (offline.kind == local.arae.flutterplay.core.OfflineKindView.ONLINE),
                onDismiss = { groupEntryOpen = false },
                onStartGroup = { startGroupOpen = true },
                onJoinGroup = {
                    joinPrefill = null
                    joinGroupOpen = true
                },
            )
        }
        if (startGroupOpen) {
            StartGroupSheet(
                core = core,
                defaultUserName = session?.userName.orEmpty(),
                available = groupState?.available ?: (offline.kind == local.arae.flutterplay.core.OfflineKindView.ONLINE),
                onDismiss = { startGroupOpen = false },
                onStarted = { open(Destination.Group) },
            )
        }
        if (joinGroupOpen) {
            JoinGroupSheet(
                core = core,
                defaultUserName = joinPrefill?.name ?: session?.userName.orEmpty(),
                initialManualAddress = joinPrefill?.address.orEmpty(),
                initialManualPort = joinPrefill?.port?.toString().orEmpty(),
                initialManualKey = joinPrefill?.key.orEmpty(),
                onDismiss = {
                    joinGroupOpen = false
                    joinPrefill = null
                },
                onJoined = { open(Destination.Group) },
            )
        }
        sessionEndedError?.let { error ->
            GroupSessionEndedDialog(
                error = error,
                canJoinAgain = core.lastJoinAttempt != null,
                onDismiss = { sessionEndedError = null },
                onJoinAgain = {
                    sessionEndedError = null
                    joinPrefill = core.lastJoinAttempt
                    joinGroupOpen = true
                },
            )
        }
        picking?.let { songIds -> PlaylistPicker(core, songIds) { picking = null } }
        incomingShareText?.let { text ->
            ShareImportDialog(
                core = core,
                title = stringResource(R.string.share_import_title),
                initialText = text,
                onDismiss = { incomingShareText = null },
            )
        }
        NoticeHost(core, Modifier.align(Alignment.BottomCenter).padding(horizontal = 8.dp).padding(bottom = bottomInset))
    }
  }
}

/** The albums of the library (all, or the filter), as a list that has the sort menu. */
private fun albumListModel(
    core: CoreSession,
    base: ListFilter,
    settings: local.arae.flutterplay.data.AppSettings,
    app: FlutterplayApplication,
) =
    LibraryListViewModel(
        core = core,
        kind = ListKind.ALBUMS,
        sortScope = SortScope.ALBUMS,
        initialBaseFilter = base,
        initialSort = settings.sortOrders[SortScope.ALBUMS],
        onSortSaved = { scope, order ->
            app.settings.update { it.copy(sortOrders = it.sortOrders + (scope to order)) }
        },
    ) { filter, offset, limit ->
        core.library.albums(filter, offset, limit).let { ListPage(it.rows, it.total) }
    }

/**
 * Show a tab. A tab key sits above Home in the stack. A tab that the stack holds already becomes the top of the stack:
 * the lists and the detail screens above it close. Any other tab starts a new stack.
 */
private fun MutableList<NavKey>.selectTab(destination: Destination) {
    val index = lastIndexOf(destination)
    if (index >= 0) {
        while (lastIndex > index) removeAt(lastIndex)
        return
    }
    clear()
    add(Destination.Home)
    if (destination != Destination.Home) add(destination)
}
