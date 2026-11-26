// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay.ui.lists

import local.arae.araeplay.ui.common.itemMotion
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
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import local.arae.araeplay.R
import local.arae.araeplay.ui.player.LocalPlaybackActions
import local.arae.araeplay.ui.common.ListTag
import local.arae.araeplay.core.AlbumRow
import local.arae.araeplay.core.ArtistRow
import local.arae.araeplay.core.GenreRow
import local.arae.araeplay.core.PlaylistRow
import local.arae.araeplay.core.SongRow
import local.arae.araeplay.ui.common.AlbumCard
import local.arae.araeplay.ui.common.ListRow
import local.arae.araeplay.ui.common.LoadMoreEffect
import local.arae.araeplay.ui.common.PagedList
import local.arae.araeplay.ui.common.PagedListStatus
import local.arae.araeplay.ui.common.RowCover
import local.arae.araeplay.ui.common.RowCoverSize
import local.arae.araeplay.ui.common.ScreenMargin
import local.arae.araeplay.ui.common.ScreenTitle
import local.arae.araeplay.ui.common.SectionLetter
import local.arae.araeplay.ui.common.SongListRow
import local.arae.araeplay.ui.common.bottomListPadding
import local.arae.araeplay.ui.common.rememberSyncing
import local.arae.araeplay.ui.common.countText

/** What a list shows between the rows: a letter, or a row with its place in the list. */
private sealed interface Entry<out T> {
    data class Letter(val letter: String) : Entry<Nothing>
    data class Item<T>(val row: T, val index: Int) : Entry<T>
}

/** The rows with the letters of their sections. A list that is not sorted by name has no letters. */
private fun <T> entriesOf(rows: List<T>, sections: Boolean, section: (T) -> String): List<Entry<T>> {
    val entries = ArrayList<Entry<T>>(rows.size + if (sections) SECTION_ESTIMATE else 0)
    var last: String? = null
    rows.forEachIndexed { index, row ->
        if (sections) {
            val letter = section(row)
            if (letter != last) entries += Entry.Letter(letter)
            last = letter
        }
        entries += Entry.Item(row, index)
    }
    return entries
}

private const val SECTION_ESTIMATE = 27

/** The sort fields that order a list by a name. Only these lists show letters. */
private fun LibraryListViewModel<*>.sortedByName(): Boolean = sort?.field.let { it == null || it == "name" || it == "title" }

/** A list of rows in one column, under the title of the screen. */
@Composable
private fun <T : Any> ColumnList(
    model: LibraryListViewModel<T>,
    title: String,
    count: @Composable (Int) -> String,
    emptyText: String,
    section: (T) -> String,
    key: (T) -> Any,
    row: @Composable (T) -> Unit,
) {
    val list = model.list
    val entries = remember(list.rows, model.sort) { entriesOf(list.rows, model.sortedByName(), section) }
    LazyColumn(contentPadding = bottomListPadding(), modifier = Modifier.fillMaxSize().testTag(ListTag)) {
        item(key = "title") { ScreenTitle(title = title, subtitle = list.total?.let { count(it) }) }
        items(
            count = entries.size,
            key = { index ->
                when (val entry = entries[index]) {
                    is Entry.Letter -> "letter-${entry.letter}"
                    is Entry.Item -> key(entry.row)
                }
            },
        ) { index ->
            Box(modifier = itemMotion()) {
                when (val entry = entries[index]) {
                    is Entry.Letter -> SectionLetter(entry.letter)
                    is Entry.Item -> {
                        LoadMoreEffect(list, entry.index)
                        row(entry.row)
                    }
                }
            }
        }
        item(key = "status") { PagedListStatus(list, rememberSyncing(), emptyText) }
    }
}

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
    ListFrame(model, onBack) {
        ColumnList(
            model = model,
            title = stringResource(R.string.title_artists),
            count = { countText(R.plurals.count_artists, it) },
            emptyText = stringResource(R.string.empty_artists),
            section = { it.section },
            key = { it.id },
        ) { artist ->
            ListRow(
                title = artist.name,
                subtitle = countText(R.plurals.count_albums, artist.albumCount),
                onClick = { onArtist(artist.id) },
                leading = { RowCover(artist.coverArtId) },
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
    ListFrame(model, onBack) {
        ColumnList(
            model = model,
            title = stringResource(R.string.title_songs),
            count = { countText(R.plurals.count_songs, it) },
            emptyText = stringResource(R.string.empty_songs),
            section = { it.section },
            key = { it.id },
        ) { song ->
            SongListRow(
                song = song,
                subtitle = song.artistName,
                // The queue gets the songs of the list in its order, and the song that the user tapped plays.
                onClick = { actions.playList(model.currentFilter(), model.list.rows.indexOfFirst { it.id == song.id }) },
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
            emptyText = stringResource(R.string.empty_genres),
            section = { it.section },
            key = { it.name },
        ) { genre ->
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
    ListFrame(model, onBack) {
        ColumnList(
            model = model,
            title = stringResource(R.string.tab_playlists),
            count = { countText(R.plurals.count_playlists, it) },
            emptyText = stringResource(R.string.empty_playlists),
            section = { it.section },
            key = { it.id },
        ) { playlist ->
            ListRow(
                title = playlist.name,
                subtitle = countText(R.plurals.count_songs, playlist.songCount),
                onClick = { onPlaylist(playlist.id) },
                leading = { RowCover(playlist.coverArtId) },
            )
        }
    }
}

/** The albums of the library or of a genre, as a grid of covers. */
@Composable
fun AlbumsScreen(model: LibraryListViewModel<AlbumRow>, title: String, onBack: () -> Unit, onAlbum: (String) -> Unit) {
    ListFrame(model, onBack) {
        val list = model.list
        AlbumGridList(
            title = title,
            subtitle = list.total?.let { countText(R.plurals.count_albums, it) },
            albums = list.rows,
            sections = model.sortedByName(),
            onAlbum = onAlbum,
            pages = list,
            status = { PagedListStatus(list, rememberSyncing(), stringResource(R.string.empty_albums)) },
        )
    }
}

/**
 * A grid of album covers in two columns, under the title of the screen. [sections] puts the letter of each section above its covers.
 * [pages] is the paged list that the albums come from. The grid reads its next page when the user comes near the end.
 */
@Composable
fun AlbumGridList(
    title: String,
    subtitle: String?,
    albums: List<AlbumRow>,
    sections: Boolean,
    onAlbum: (String) -> Unit,
    modifier: Modifier = Modifier,
    pages: PagedList<*>? = null,
    status: @Composable () -> Unit = {},
) {
    val entries = remember(albums, sections) { entriesOf(albums, sections) { it.section } }
    val width = gridCardWidth()
    LazyVerticalGrid(
        columns = GridCells.Fixed(2),
        contentPadding = gridPadding(),
        horizontalArrangement = Arrangement.spacedBy(GridSpacing),
        verticalArrangement = Arrangement.spacedBy(16.dp),
        modifier = modifier.fillMaxSize().testTag(ListTag),
    ) {
        item(key = "title", span = { GridItemSpan(maxLineSpan) }) { TitleInGrid(title = title, subtitle = subtitle) }
        items(
            count = entries.size,
            key = { index ->
                when (val entry = entries[index]) {
                    is Entry.Letter -> "letter-${entry.letter}"
                    is Entry.Item -> entry.row.id
                }
            },
            span = { index -> GridItemSpan(if (entries[index] is Entry.Letter) maxLineSpan else 1) },
        ) { index ->
            when (val entry = entries[index]) {
                is Entry.Letter -> LetterInGrid(entry.letter)
                is Entry.Item -> {
                    if (pages != null) LoadMoreEffect(pages, entry.index)
                    AlbumCard(album = entry.row, width = width, onClick = { onAlbum(entry.row.id) }, modifier = itemMotion())
                }
            }
        }
        item(key = "status", span = { GridItemSpan(maxLineSpan) }) { Box(Modifier.fillMaxWidth()) { status() } }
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
