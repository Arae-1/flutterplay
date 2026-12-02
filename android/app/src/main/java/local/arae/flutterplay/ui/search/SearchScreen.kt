// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.search

import local.arae.flutterplay.ui.common.LocalSettings
import local.arae.flutterplay.ui.common.PressShapes
import local.arae.flutterplay.ui.common.PressSurface
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextField
import androidx.compose.material3.TextFieldDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlinx.coroutines.launch
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import local.arae.flutterplay.R
import local.arae.flutterplay.core.ListFilter
import local.arae.flutterplay.core.MarkKind
import local.arae.flutterplay.core.PinKindView
import local.arae.flutterplay.ui.common.ListTag
import local.arae.flutterplay.core.SearchView
import local.arae.flutterplay.core.SongRow
import local.arae.flutterplay.core.SortOrder
import local.arae.flutterplay.core.SortScope
import local.arae.flutterplay.core.defaultSortOrder
import local.arae.flutterplay.data.CoreSession
import local.arae.flutterplay.ui.common.CoverImage
import local.arae.flutterplay.ui.common.ListLoading
import local.arae.flutterplay.ui.common.ListMessage
import local.arae.flutterplay.ui.common.ListRow
import local.arae.flutterplay.ui.common.LocalCore
import local.arae.flutterplay.ui.common.RowCover
import local.arae.flutterplay.ui.common.ScreenMargin
import local.arae.flutterplay.ui.common.SelectionBackHandler
import local.arae.flutterplay.ui.common.SelectionBar
import local.arae.flutterplay.ui.common.SelectionCheckBadge
import local.arae.flutterplay.ui.common.SelectionState
import local.arae.flutterplay.ui.common.SongListRow
import local.arae.flutterplay.ui.common.batchFavourite
import local.arae.flutterplay.ui.common.batchPin
import local.arae.flutterplay.ui.common.bottomListPadding
import local.arae.flutterplay.ui.common.countText
import local.arae.flutterplay.ui.common.rememberSelectionState
import local.arae.flutterplay.ui.lists.SEPARATOR
import local.arae.flutterplay.ui.lists.SortButton
import local.arae.flutterplay.ui.lists.albumSubtitle
import local.arae.flutterplay.ui.player.LocalPlaybackActions

/** The kinds of result that the chips show. */
enum class SearchFilter { All, Artists, Albums, Songs }

/** The text, the filter, and the result of the search. The search starts when the user did not type for a short time. */
class SearchViewModel(private val core: CoreSession) : ViewModel() {
    var query: String by mutableStateOf("")
        private set
    var filter: SearchFilter by mutableStateOf(SearchFilter.All)
        private set
    var sort: SortOrder by mutableStateOf(defaultSortOrder(SortScope.SEARCH_SONGS))
        private set

    /** The result for [query]. `null` when the text is empty or the first answer is not here. */
    var result: SearchView? by mutableStateOf(null)
        private set
    var searching: Boolean by mutableStateOf(false)
        private set
    var failed: Boolean by mutableStateOf(false)
        private set

    private var job: Job? = null

    fun changeQuery(text: String) {
        query = text
        job?.cancel()
        if (text.isBlank()) {
            result = null
            searching = false
            failed = false
            return
        }
        runSearch(text = text, order = sort, delayMs = SEARCH_DELAY_MS)
    }

    fun changeFilter(value: SearchFilter) {
        filter = value
    }

    fun changeSort(value: SortOrder) {
        if (sort == value) return
        sort = value
        if (query.isBlank()) return
        job?.cancel()
        runSearch(text = query, order = value, delayMs = 0L)
    }

    private fun runSearch(text: String, order: SortOrder, delayMs: Long) {
        searching = true
        job = viewModelScope.launch {
            if (delayMs > 0L) delay(delayMs)
            runCatching { core.library.search(text, order) }
                .onSuccess {
                    result = it
                    failed = false
                }
                .onFailure { error ->
                    if (error is kotlinx.coroutines.CancellationException) throw error
                    failed = true
                }
            searching = false
        }
    }

    private companion object {
        /** The search starts 300 ms after the last key press (ANDROID_DESIGN.md, section 7.5). */
        const val SEARCH_DELAY_MS = 300L
    }
}

private sealed interface SearchKey {
    data class Artist(val id: String) : SearchKey
    data class Album(val id: String) : SearchKey
    data class Song(val id: String) : SearchKey
}

@Composable
fun SearchScreen(
    model: SearchViewModel,
    onBack: () -> Unit,
    onArtist: (String) -> Unit,
    onAlbum: (String) -> Unit,
    onSong: (SongRow) -> Unit,
) {
    val core = LocalCore.current
    val actions = LocalPlaybackActions.current
    val scope = rememberCoroutineScope()
    val pinMap by core.pinMap.collectAsStateWithLifecycle()
    val selection = rememberSelectionState<SearchKey>()
    SelectionBackHandler(selection)

    val result = model.result
    val visibleArtists = remember(result, model.filter) {
        if (result == null) {
            emptyList()
        } else {
            when (model.filter) {
                SearchFilter.All -> result.artists.take(1)
                SearchFilter.Artists -> result.artists
                else -> emptyList()
            }
        }
    }
    val visibleAlbums = remember(result, model.filter) {
        if (result != null && (model.filter == SearchFilter.All || model.filter == SearchFilter.Albums)) result.albums else emptyList()
    }
    val visibleSongs = remember(result, model.filter) {
        if (result != null && (model.filter == SearchFilter.All || model.filter == SearchFilter.Songs)) result.songs else emptyList()
    }

    val selectedArtists = remember(visibleArtists, selection.selected) {
        visibleArtists.filter { SearchKey.Artist(it.id) in selection.selected }
    }
    val selectedAlbums = remember(visibleAlbums, selection.selected) {
        visibleAlbums.filter { SearchKey.Album(it.id) in selection.selected }
    }
    val selectedSongs = remember(visibleSongs, selection.selected) {
        visibleSongs.filter { SearchKey.Song(it.id) in selection.selected }
    }

    suspend fun resolveSongIds(): List<String> {
        val artistIds = selectedArtists.flatMap {
            runCatching { core.library.songIds(core.visible(ListFilter(artistId = it.id))) }.getOrDefault(emptyList())
        }
        val albumIds = selectedAlbums.flatMap {
            runCatching { core.library.songIds(core.visible(ListFilter(albumId = it.id))) }.getOrDefault(emptyList())
        }
        return artistIds + albumIds + selectedSongs.map { it.id }
    }

    val pinnableItems = remember(selectedAlbums, selectedSongs) {
        selectedAlbums.map { PinKindView.ALBUM to it.id } + selectedSongs.map { PinKindView.SONG to it.id }
    }
    val allFavStarred = remember(selectedArtists, selectedAlbums, selectedSongs) {
        (selectedArtists.isNotEmpty() || selectedAlbums.isNotEmpty() || selectedSongs.isNotEmpty()) &&
            selectedArtists.all { it.starred } &&
            selectedAlbums.all { it.starred } &&
            selectedSongs.all { it.starred }
    }

    var initialFocusDone by rememberSaveable { mutableStateOf(false) }

    Column(modifier = Modifier.fillMaxSize()) {
        if (selection.active) {
            SelectionBar(
                count = selection.count,
                onClear = selection::clear,
                onSelectAll = {
                    val keys = visibleArtists.map { SearchKey.Artist(it.id) } +
                        visibleAlbums.map { SearchKey.Album(it.id) } +
                        visibleSongs.map { SearchKey.Song(it.id) }
                    selection.selectAll(keys)
                },
                onPlay = {
                    scope.launch {
                        val ids = resolveSongIds()
                        if (ids.isNotEmpty()) actions.playSongs(ids, 0)
                    }
                    selection.clear()
                },
                onPlayNext = {
                    scope.launch {
                        val ids = resolveSongIds()
                        if (ids.isNotEmpty()) actions.playNext(ids)
                    }
                    selection.clear()
                },
                onAddToQueue = {
                    scope.launch {
                        val ids = resolveSongIds()
                        if (ids.isNotEmpty()) actions.addToQueue(ids)
                    }
                    selection.clear()
                },
                onAddToPlaylist = {
                    scope.launch {
                        val ids = resolveSongIds()
                        if (ids.isNotEmpty()) actions.pickPlaylist(ids)
                    }
                    selection.clear()
                },
                favouriteState = allFavStarred,
                onToggleFavourite = {
                    val target = !allFavStarred
                    batchFavourite(actions, MarkKind.ARTIST, selectedArtists.map { it.id }, target)
                    batchFavourite(actions, MarkKind.ALBUM, selectedAlbums.map { it.id }, target)
                    batchFavourite(actions, MarkKind.SONG, selectedSongs.map { it.id }, target)
                    selection.clear()
                },
                pinState = if (pinnableItems.isNotEmpty()) pinnableItems.all { it in pinMap } else null,
                onTogglePin = if (pinnableItems.isNotEmpty()) {
                    {
                        batchPin(core, pinnableItems, pinMap)
                        selection.clear()
                    }
                } else {
                    null
                },
            )
        } else {
            Column(modifier = Modifier.fillMaxWidth().statusBarsPadding()) {
                SearchField(
                    text = model.query,
                    onChange = model::changeQuery,
                    onBack = onBack,
                    autoFocus = !initialFocusDone,
                    onAutoFocused = { initialFocusDone = true },
                )
                Row(
                    modifier = Modifier.fillMaxWidth().padding(start = ScreenMargin, end = 8.dp, top = 12.dp, bottom = 12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Row(
                        modifier = Modifier.weight(1f).horizontalScroll(rememberScrollState()),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        for ((value, label) in FilterLabels) {
                            FilterChip(
                                selected = model.filter == value,
                                onClick = { model.changeFilter(value) },
                                label = { Text(stringResource(label)) },
                                shapes = FilterChipDefaults.shapes(),
                                colors = FilterChipDefaults.filterChipColors(),
                            )
                        }
                    }
                    if (model.filter == SearchFilter.All || model.filter == SearchFilter.Songs) {
                        SortButton(
                            scope = SortScope.SEARCH_SONGS,
                            sort = model.sort,
                            onChoose = model::changeSort,
                            modifier = Modifier.testTag("search-sort"),
                        )
                    }
                }
            }
        }
        when {
            model.query.isBlank() -> Unit
            result == null && model.failed -> ListMessage(stringResource(R.string.error_search))
            result == null -> ListLoading()
            else -> Results(
                result = result,
                filter = model.filter,
                selection = selection,
                onArtist = onArtist,
                onAlbum = onAlbum,
                onSong = onSong,
            )
        }
    }
}

private val FilterLabels = listOf(
    SearchFilter.All to R.string.filter_all,
    SearchFilter.Artists to R.string.title_artists,
    SearchFilter.Albums to R.string.title_albums,
    SearchFilter.Songs to R.string.title_songs,
)

/** The search bar: a pill with the back arrow, the text, and the button that clears the text. The keyboard opens with the screen. */
@Composable
private fun SearchField(
    text: String,
    onChange: (String) -> Unit,
    onBack: () -> Unit,
    autoFocus: Boolean,
    onAutoFocused: () -> Unit,
) {
    val focus = remember { FocusRequester() }
    LaunchedEffect(autoFocus) {
        if (autoFocus) {
            focus.requestFocus()
            onAutoFocused()
        }
    }
    TextField(
        value = text,
        onValueChange = onChange,
        singleLine = true,
        shape = CircleShape,
        placeholder = { Text(stringResource(R.string.search_hint)) },
        leadingIcon = {
            IconButton(onClick = onBack, shapes = IconButtonDefaults.shapes()) {
                Icon(painterResource(R.drawable.ic_arrow_back), contentDescription = stringResource(R.string.action_back))
            }
        },
        trailingIcon = {
            if (text.isNotEmpty()) {
                IconButton(onClick = { onChange("") }, shapes = IconButtonDefaults.shapes()) {
                    Icon(painterResource(R.drawable.ic_close), contentDescription = stringResource(R.string.action_clear))
                }
            }
        },
        colors = TextFieldDefaults.colors(
            focusedContainerColor = MaterialTheme.colorScheme.surfaceContainerHigh,
            unfocusedContainerColor = MaterialTheme.colorScheme.surfaceContainerHigh,
            focusedIndicatorColor = Color.Transparent,
            unfocusedIndicatorColor = Color.Transparent,
        ),
        modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp).focusRequester(focus),
    )
}

@Composable
private fun Results(
    result: SearchView,
    filter: SearchFilter,
    selection: SelectionState<SearchKey>,
    onArtist: (String) -> Unit,
    onAlbum: (String) -> Unit,
    onSong: (SongRow) -> Unit,
) {
    val artists = if (filter == SearchFilter.All || filter == SearchFilter.Artists) result.artists else emptyList()
    val albums = if (filter == SearchFilter.All || filter == SearchFilter.Albums) result.albums else emptyList()
    val songs = if (filter == SearchFilter.All || filter == SearchFilter.Songs) result.songs else emptyList()
    if (artists.isEmpty() && albums.isEmpty() && songs.isEmpty()) {
        ListMessage(stringResource(R.string.empty_search))
        return
    }
    val showArtistImages = LocalSettings.current.showArtistImages
    LazyColumn(contentPadding = bottomListPadding(), modifier = Modifier.fillMaxSize().testTag(ListTag)) {
        // The best artist has a card. With the filter "Artists" every artist has a row.
        if (filter == SearchFilter.All) {
            result.artists.firstOrNull()?.let { artist ->
                item(key = "best-artist") {
                    val key = SearchKey.Artist(artist.id)
                    BestArtist(
                        name = artist.name,
                        coverArtId = if (showArtistImages) artist.coverArtId else "",
                        albumCount = artist.albumCount,
                        selected = selection.isSelected(key),
                        onClick = selection.onClick(key) { onArtist(artist.id) },
                        onLongClick = selection.onLongClick(key),
                    )
                }
            }
        } else if (artists.isNotEmpty()) {
            items(artists.size, key = { "artist-${artists[it].id}" }) { index ->
                val artist = artists[index]
                val key = SearchKey.Artist(artist.id)
                ListRow(
                    title = artist.name,
                    subtitle = countText(R.plurals.count_albums, artist.albumCount),
                    selected = selection.isSelected(key),
                    onClick = selection.onClick(key) { onArtist(artist.id) },
                    onLongClick = selection.onLongClick(key),
                    leading = { RowCover(if (showArtistImages) artist.coverArtId else "", shape = CircleShape) },
                )
            }
        }
        if (albums.isNotEmpty()) {
            if (filter == SearchFilter.All) item(key = "albums-title") { SectionTitle(stringResource(R.string.title_albums)) }
            items(albums.size, key = { "album-${albums[it].id}" }) { index ->
                val album = albums[index]
                val key = SearchKey.Album(album.id)
                ListRow(
                    title = album.name,
                    subtitle = albumSubtitle(album),
                    selected = selection.isSelected(key),
                    onClick = selection.onClick(key) { onAlbum(album.id) },
                    onLongClick = selection.onLongClick(key),
                    leading = { RowCover(album.coverArtId) },
                )
            }
        }
        if (songs.isNotEmpty()) {
            if (filter == SearchFilter.All) item(key = "songs-title") { SectionTitle(stringResource(R.string.title_songs)) }
            items(songs.size, key = { "song-${songs[it].id}" }) { index ->
                val song = songs[index]
                val key = SearchKey.Song(song.id)
                SongListRow(
                    song = song,
                    subtitle = listOf(song.artistName, song.albumName).filter { it.isNotEmpty() }.joinToString(SEPARATOR),
                    selected = selection.isSelected(key),
                    onClick = selection.onClick(key) { onSong(song) },
                    onLongClick = selection.onLongClick(key),
                    onGoToArtist = { onArtist(song.artistId) },
                )
            }
        }
    }
}

@Composable
private fun SectionTitle(text: String) {
    Text(
        text = text,
        style = MaterialTheme.typography.titleLarge,
        color = MaterialTheme.colorScheme.onSurface,
        modifier = Modifier.padding(start = ScreenMargin, end = ScreenMargin, top = 24.dp, bottom = 8.dp),
    )
}

/** The card of the best artist: the round image, the name, and the number of albums. */
@Composable
private fun BestArtist(
    name: String,
    coverArtId: String,
    albumCount: Int,
    selected: Boolean,
    onClick: () -> Unit,
    onLongClick: () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    PressSurface(
        onClick = onClick,
        onLongClick = onLongClick,
        shapes = PressShapes(28.dp, 18.dp),
        color = if (selected) colors.secondaryContainer else colors.surfaceContainer,
        modifier = Modifier.fillMaxWidth().padding(horizontal = ScreenMargin).padding(top = 8.dp),
        contentAlignment = Alignment.CenterStart,
    ) {
        Row(modifier = Modifier.padding(24.dp), verticalAlignment = Alignment.CenterVertically) {
            Box {
                CoverImage(coverArtId = coverArtId, width = 72.dp, modifier = Modifier.size(72.dp), shape = CircleShape)
                if (selected) {
                    SelectionCheckBadge(modifier = Modifier.align(Alignment.BottomEnd))
                }
            }
            Spacer(Modifier.size(24.dp))
            Column {
                Text(
                    text = name,
                    style = MaterialTheme.typography.titleLarge,
                    fontWeight = FontWeight.Bold,
                    color = if (selected) colors.onSecondaryContainer else colors.onSurface,
                )
                Text(
                    text = listOf(stringResource(R.string.kind_artist), countText(R.plurals.count_albums, albumCount)).joinToString(SEPARATOR),
                    style = MaterialTheme.typography.bodyMedium,
                    color = if (selected) colors.onSecondaryContainer else colors.onSurfaceVariant,
                )
            }
        }
    }
}
