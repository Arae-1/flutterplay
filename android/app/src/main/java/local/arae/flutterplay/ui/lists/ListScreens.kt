// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.lists

import local.arae.flutterplay.ui.common.AppMenu
import local.arae.flutterplay.ui.common.LocalSettings
import local.arae.flutterplay.ui.common.MenuEntry
import local.arae.flutterplay.ui.common.ShareImportDialog
import local.arae.flutterplay.ui.common.rememberOfflineGate
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.grid.LazyGridState
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.PrimaryTabRow
import androidx.compose.material3.Tab
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import local.arae.flutterplay.R
import local.arae.flutterplay.ui.common.emptyText
import local.arae.flutterplay.ui.player.LocalPlaybackActions
import local.arae.flutterplay.ui.player.NameDialog
import local.arae.flutterplay.ui.common.ListTag
import local.arae.flutterplay.core.AlbumRow
import local.arae.flutterplay.core.ArtistRow
import local.arae.flutterplay.core.GenreRow
import local.arae.flutterplay.core.PlaylistRow
import local.arae.flutterplay.core.SongRow
import local.arae.flutterplay.ui.common.AlbumCard
import local.arae.flutterplay.ui.common.ListRow
import local.arae.flutterplay.ui.common.AlbumCardPlaceholder
import local.arae.flutterplay.ui.common.FastScrollbar
import local.arae.flutterplay.ui.common.ListLayout
import local.arae.flutterplay.ui.common.LocalCore
import local.arae.flutterplay.ui.common.ListRowPlaceholder
import local.arae.flutterplay.ui.common.OfflineStateIcon
import local.arae.flutterplay.ui.common.PageEffect
import local.arae.flutterplay.ui.common.rememberPinMark
import local.arae.flutterplay.core.PinKindView
import local.arae.flutterplay.ui.common.PagedList
import local.arae.flutterplay.ui.common.PagedListStatus
import local.arae.flutterplay.ui.common.RowCover
import local.arae.flutterplay.ui.common.RowCoverSize
import local.arae.flutterplay.ui.common.ScreenMargin
import local.arae.flutterplay.ui.common.ScreenTitle
import local.arae.flutterplay.ui.common.SectionLetter
import local.arae.flutterplay.ui.common.SongListRow
import local.arae.flutterplay.ui.common.bottomListPadding
import local.arae.flutterplay.ui.common.rememberSyncing
import local.arae.flutterplay.ui.common.countText

/** A list of rows in one column, under the title of the screen. [row] gets the row and its place in the list. */
@Composable
private fun <T : Any> ColumnList(
    model: LibraryListViewModel<T>,
    title: String,
    count: @Composable (Int) -> String,
    emptyText: String,
    row: @Composable (item: T, index: Int) -> Unit,
) {
    val list = model.list
    val layout = list.layout
    val state = rememberSaveable(title, saver = LazyListState.Saver) { LazyListState() }
    Box(modifier = Modifier.fillMaxSize()) {
        LazyColumn(state = state, contentPadding = bottomListPadding(), modifier = Modifier.fillMaxSize().testTag(ListTag)) {
            item(key = "title") { ScreenTitle(title = title, subtitle = list.total?.let { count(it) }) }
            items(count = layout.itemCount, key = { item -> layout.key(item) }) { item ->
                val header = layout.headerAt(item)
                if (header >= 0) {
                    SectionLetter(layout.sections[header].letter)
                } else {
                    val index = layout.rowAt(item)
                    PageEffect(list, index)
                    val loaded = list[index]
                    if (loaded == null) ListRowPlaceholder() else row(loaded, index)
                }
            }
            item(key = "status") { PagedListStatus(list, rememberSyncing(), emptyText) }
        }
        FastScrollbar(state = state, label = { layout.letterAt(it - TitleItems) })
    }
}

/** The items that come before the first row of a list: the title. */
private const val TitleItems = 1

/** The width of a card in a grid of two columns. */
@Composable
fun gridCardWidth(): Dp {
    val screen = LocalConfiguration.current.screenWidthDp.dp
    return (screen - ScreenMargin * 2 - GridSpacing) / 2
}

private val GridSpacing = 12.dp

/** The padding of a grid of two columns. */
@Composable
private fun gridPadding(): PaddingValues {
    val bottom = bottomListPadding().calculateBottomPadding()
    return PaddingValues(start = ScreenMargin, end = ScreenMargin, bottom = bottom)
}

@Composable
fun ArtistsScreen(model: LibraryListViewModel<ArtistRow>, onBack: () -> Unit, onArtist: (String) -> Unit) {
    val showArtistImages = LocalSettings.current.showArtistImages
    ListFrame(model, onBack) {
        ColumnList(
            model = model,
            title = stringResource(R.string.title_artists),
            count = { countText(R.plurals.count_artists, it) },
            emptyText = emptyText(R.string.empty_artists, R.string.empty_artists_offline),
        ) { artist, _ ->
            ListRow(
                title = artist.name,
                subtitle = countText(R.plurals.count_albums, artist.albumCount),
                onClick = { onArtist(artist.id) },
                leading = { RowCover(if (showArtistImages) artist.coverArtId else "") },
            )
        }
    }
}

@Composable
fun SongsScreen(
    model: LibraryListViewModel<SongRow>,
    onBack: () -> Unit,
    onArtist: (String) -> Unit,
) {
    val actions = LocalPlaybackActions.current
    val title = stringResource(R.string.title_songs)
    ListFrame(model, onBack) {
        ColumnList(
            model = model,
            title = title,
            count = { countText(R.plurals.count_songs, it) },
            emptyText = emptyText(R.string.empty_songs, R.string.empty_songs_offline),
        ) { song, index ->
            SongListRow(
                song = song,
                subtitle = song.artistName,
                // The queue gets the songs of the list in its order, and the song that the user tapped plays.
                onClick = { actions.playList(model.currentFilter(), index, sourceLabel = title) },
                onGoToArtist = { onArtist(song.artistId) },
            )
        }
    }
}

@Composable
fun GenresScreen(model: LibraryListViewModel<GenreRow>, onBack: () -> Unit, onGenre: (String) -> Unit) {
    ListFrame(model, onBack) {
        ColumnList(
            model = model,
            title = stringResource(R.string.title_genres),
            count = { countText(R.plurals.count_genres, it) },
            emptyText = emptyText(R.string.empty_genres, R.string.empty_genres_offline),
        ) { genre, _ ->
            ListRow(
                title = genre.name,
                subtitle = listOf(
                    countText(R.plurals.count_albums, genre.albumCount),
                    countText(R.plurals.count_songs, genre.songCount),
                ).joinToString(SEPARATOR),
                onClick = { onGenre(genre.name) },
                leading = {
                    Box(
                        modifier = Modifier
                            .size(RowCoverSize)
                            .background(MaterialTheme.colorScheme.primaryContainer, RoundedCornerShape(12.dp)),
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(
                            painterResource(R.drawable.ic_label),
                            contentDescription = null,
                            tint = MaterialTheme.colorScheme.onPrimaryContainer,
                        )
                    }
                },
            )
        }
    }
}

@Composable
fun PlaylistsScreen(model: LibraryListViewModel<PlaylistRow>, onBack: () -> Unit, onPlaylist: (String) -> Unit) {
    val core = LocalCore.current
    var creating by remember { mutableStateOf(false) }
    var menuOpen by remember { mutableStateOf(false) }
    var importing by remember { mutableStateOf(false) }
    var sharedTab by rememberSaveable { mutableStateOf(false) }
    val offlineGate = rememberOfflineGate()
    ListFrame(
        model = model,
        onBack = onBack,
        actions = {
            IconButton(onClick = { offlineGate { creating = true } }, shapes = IconButtonDefaults.shapes(), modifier = Modifier.testTag(PlaylistsTags.New)) {
                Icon(painterResource(R.drawable.ic_add), contentDescription = stringResource(R.string.picker_new))
            }
            Box {
                IconButton(onClick = { menuOpen = true }, shapes = IconButtonDefaults.shapes(), modifier = Modifier.testTag(PlaylistsTags.Menu)) {
                    Icon(painterResource(R.drawable.ic_more_vert), contentDescription = stringResource(R.string.action_more_options))
                }
                AppMenu(
                    expanded = menuOpen,
                    onDismiss = { menuOpen = false },
                    entries = listOf(
                        MenuEntry(stringResource(R.string.share_import_playlist), onClick = { importing = true }),
                    ),
                )
            }
        },
    ) {
        Column(modifier = Modifier.fillMaxSize()) {
            PrimaryTabRow(selectedTabIndex = if (sharedTab) 1 else 0) {
                Tab(
                    selected = !sharedTab,
                    onClick = {
                        sharedTab = false
                        model.updateBaseFilter(local.arae.flutterplay.core.ListFilter(ownPlaylistsOnly = true))
                    },
                    text = { Text(stringResource(R.string.playlists_own)) },
                )
                Tab(
                    selected = sharedTab,
                    onClick = {
                        sharedTab = true
                        model.updateBaseFilter(local.arae.flutterplay.core.ListFilter(sharedPlaylistsOnly = true))
                    },
                    text = { Text(stringResource(R.string.playlists_shared)) },
                )
            }
            ColumnList(
                model = model,
                title = stringResource(R.string.tab_playlists),
                count = { countText(R.plurals.count_playlists, it) },
                emptyText = emptyText(R.string.empty_playlists, R.string.empty_playlists_offline),
            ) { playlist, _ ->
                ListRow(
                    title = playlist.name,
                    // The name of the owner shows only for a playlist of another user.
                    subtitle = listOfNotNull(
                        countText(R.plurals.count_songs, playlist.songCount),
                        playlist.owner.takeIf { !playlist.owned },
                    ).joinToString(SEPARATOR),
                    onClick = { onPlaylist(playlist.id) },
                    leading = { RowCover(playlist.coverArtId) },
                    trailing = rememberPinMark(PinKindView.PLAYLIST, playlist.id)?.let { mark ->
                        { OfflineStateIcon(mark, modifier = Modifier.padding(end = 16.dp)) }
                    },
                )
            }
        }
    }
    if (creating) {
        NameDialog(
            title = stringResource(R.string.picker_new),
            confirmLabel = stringResource(R.string.action_create),
            onCancel = { creating = false },
            onConfirm = {
                core.library.playlistCreate(it, emptyList())
                creating = false
            },
        )
    }
    if (importing) {
        ShareImportDialog(
            core = core,
            title = stringResource(R.string.share_import_playlist),
            onDismiss = { importing = false },
        )
    }
}

/** The tags of the controls of the Playlists screen. */
object PlaylistsTags {
    const val New = "playlist-new"
    const val Menu = "playlist-list-menu"
}

/** The albums of the library or of a genre, as a grid of covers. */
@Composable
fun AlbumsScreen(model: LibraryListViewModel<AlbumRow>, title: String, onBack: () -> Unit, onAlbum: (String) -> Unit) {
    ListFrame(model, onBack) {
        val list = model.list
        AlbumGridList(
            title = title,
            subtitle = list.total?.let { countText(R.plurals.count_albums, it) },
            layout = list.layout,
            albumAt = list::get,
            onAlbum = onAlbum,
            pages = list,
            status = { PagedListStatus(list, rememberSyncing(), emptyText(R.string.empty_albums, R.string.empty_albums_offline)) },
        )
    }
}

/**
 * A grid of album covers in two columns, under the title of the screen. [layout] has the letter headers (none for a list that has no
 * sections). [albumAt] gives the album at a row, or `null` for a row whose page is not loaded: the grid shows a placeholder.
 * [pages] is the paged list that the albums come from. The grid reads the page of a row when the row shows.
 */
@Composable
fun AlbumGridList(
    title: String,
    subtitle: String?,
    layout: ListLayout,
    albumAt: (Int) -> AlbumRow?,
    onAlbum: (String) -> Unit,
    modifier: Modifier = Modifier,
    pages: PagedList<*>? = null,
    status: @Composable () -> Unit = {},
) {
    val width = gridCardWidth()
    val state = rememberSaveable(title, saver = LazyGridState.Saver) { LazyGridState() }
    Box(modifier = modifier.fillMaxSize()) {
        LazyVerticalGrid(
            state = state,
            columns = GridCells.Fixed(2),
            contentPadding = gridPadding(),
            horizontalArrangement = Arrangement.spacedBy(GridSpacing),
            verticalArrangement = Arrangement.spacedBy(16.dp),
            modifier = Modifier.fillMaxSize().testTag(ListTag),
        ) {
            item(key = "title", span = { GridItemSpan(maxLineSpan) }) { TitleInGrid(title = title, subtitle = subtitle) }
            items(
                count = layout.itemCount,
                key = { item -> layout.key(item) },
                span = { item -> GridItemSpan(if (layout.headerAt(item) >= 0) maxLineSpan else 1) },
            ) { item ->
                val header = layout.headerAt(item)
                if (header >= 0) {
                    LetterInGrid(layout.sections[header].letter)
                } else {
                    val index = layout.rowAt(item)
                    if (pages != null) PageEffect(pages, index)
                    val album = albumAt(index)
                    if (album == null) {
                        AlbumCardPlaceholder(width)
                    } else {
                        AlbumCard(album = album, width = width, onClick = { onAlbum(album.id) })
                    }
                }
            }
            item(key = "status", span = { GridItemSpan(maxLineSpan) }) { Box(Modifier.fillMaxWidth()) { status() } }
        }
        FastScrollbar(state = state, label = { layout.letterAt(it - TitleItems) })
    }
}

/** The title of a screen inside a grid that has the screen margin already. */
@Composable
fun TitleInGrid(title: String, subtitle: String?) {
    Column {
        Text(text = title, style = MaterialTheme.typography.headlineMedium, color = MaterialTheme.colorScheme.onSurface)
        if (subtitle != null) {
            Text(
                text = subtitle,
                style = MaterialTheme.typography.bodyLarge,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(top = 8.dp),
            )
        }
    }
}

@Composable
private fun LetterInGrid(letter: String) {
    Text(
        text = letter,
        style = MaterialTheme.typography.bodyLarge,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier.padding(top = 4.dp),
    )
}

/** The separator of the parts of a line, as in "Mira Vance · 2023". */
const val SEPARATOR = " · "

/** The second line of an album in a list: the artist and the year. */
fun albumSubtitle(album: AlbumRow): String =
    listOfNotNull(album.artistName.ifEmpty { null }, album.year.takeIf { it > 0 }?.toString()).joinToString(SEPARATOR)
