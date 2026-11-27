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
import androidx.compose.runtime.setValue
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
import local.arae.flutterplay.ui.common.RowCover
import local.arae.flutterplay.ui.common.ScreenMargin
import local.arae.flutterplay.ui.common.SongListRow
import local.arae.flutterplay.ui.common.bottomListPadding
import local.arae.flutterplay.ui.common.countText
import local.arae.flutterplay.ui.lists.SEPARATOR
import local.arae.flutterplay.ui.lists.SortButton
import local.arae.flutterplay.ui.lists.albumSubtitle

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

@Composable
fun SearchScreen(
    model: SearchViewModel,
    onBack: () -> Unit,
    onArtist: (String) -> Unit,
    onAlbum: (String) -> Unit,
    onSong: (SongRow) -> Unit,
) {
    Column(modifier = Modifier.fillMaxSize().statusBarsPadding()) {
        SearchField(text = model.query, onChange = model::changeQuery, onBack = onBack)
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
        val result = model.result
        when {
            model.query.isBlank() -> Unit
            result == null && model.failed -> ListMessage(stringResource(R.string.error_search))
            result == null -> ListLoading()
            else -> Results(result = result, filter = model.filter, onArtist = onArtist, onAlbum = onAlbum, onSong = onSong)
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
private fun SearchField(text: String, onChange: (String) -> Unit, onBack: () -> Unit) {
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { focus.requestFocus() }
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
                    BestArtist(
                        name = artist.name,
                        coverArtId = if (showArtistImages) artist.coverArtId else "",
                        albumCount = artist.albumCount,
                        onClick = { onArtist(artist.id) },
                    )
                }
            }
        } else if (artists.isNotEmpty()) {
            items(artists.size, key = { "artist-${artists[it].id}" }) { index ->
                val artist = artists[index]
                ListRow(
                    title = artist.name,
                    subtitle = countText(R.plurals.count_albums, artist.albumCount),
                    onClick = { onArtist(artist.id) },
                    leading = { RowCover(if (showArtistImages) artist.coverArtId else "", shape = CircleShape) },
                )
            }
        }
        if (albums.isNotEmpty()) {
            if (filter == SearchFilter.All) item(key = "albums-title") { SectionTitle(stringResource(R.string.title_albums)) }
            items(albums.size, key = { "album-${albums[it].id}" }) { index ->
                val album = albums[index]
                ListRow(
                    title = album.name,
                    subtitle = albumSubtitle(album),
                    onClick = { onAlbum(album.id) },
                    leading = { RowCover(album.coverArtId) },
                )
            }
        }
        if (songs.isNotEmpty()) {
            if (filter == SearchFilter.All) item(key = "songs-title") { SectionTitle(stringResource(R.string.title_songs)) }
            items(songs.size, key = { "song-${songs[it].id}" }) { index ->
                val song = songs[index]
                SongListRow(
                    song = song,
                    subtitle = listOf(song.artistName, song.albumName).filter { it.isNotEmpty() }.joinToString(SEPARATOR),
                    onClick = { onSong(song) },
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
private fun BestArtist(name: String, coverArtId: String, albumCount: Int, onClick: () -> Unit) {
    PressSurface(
        onClick = onClick,
        shapes = PressShapes(28.dp, 18.dp),
        color = MaterialTheme.colorScheme.surfaceContainer,
        modifier = Modifier.fillMaxWidth().padding(horizontal = ScreenMargin).padding(top = 8.dp),
        contentAlignment = Alignment.CenterStart,
    ) {
        Row(modifier = Modifier.padding(24.dp), verticalAlignment = Alignment.CenterVertically) {
            CoverImage(coverArtId = coverArtId, width = 72.dp, modifier = Modifier.size(72.dp), shape = CircleShape)
            Spacer(Modifier.size(24.dp))
            Column {
                Text(
                    text = name,
                    style = MaterialTheme.typography.titleLarge,
                    fontWeight = FontWeight.Bold,
                    color = MaterialTheme.colorScheme.onSurface,
                )
                Text(
                    text = listOf(stringResource(R.string.kind_artist), countText(R.plurals.count_albums, albumCount)).joinToString(SEPARATOR),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
    }
}
