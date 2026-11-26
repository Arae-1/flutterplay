// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay.ui.lists

import local.arae.araeplay.ui.common.itemMotion
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import local.arae.araeplay.R
import local.arae.araeplay.ui.common.ListTag
import local.arae.araeplay.core.ListFilter
import local.arae.araeplay.data.CoreSession
import local.arae.araeplay.ui.common.ListPage
import local.arae.araeplay.ui.common.ListRow
import local.arae.araeplay.ui.common.LoadMoreEffect
import local.arae.araeplay.ui.common.PagedList
import local.arae.araeplay.ui.common.PagedListStatus
import local.arae.araeplay.ui.common.RowCover
import local.arae.araeplay.ui.common.ScreenMargin
import local.arae.araeplay.ui.common.ScreenTitle
import local.arae.araeplay.ui.common.SongListRow
import local.arae.araeplay.ui.common.TopRow
import local.arae.araeplay.ui.common.bottomListPadding
import local.arae.araeplay.ui.common.countText
import local.arae.araeplay.ui.common.reloadOnLibraryChange
import local.arae.araeplay.ui.common.rememberSyncing

/** The starred artists, albums, and songs. They show in this order, as in Navidrome. */
class FavouritesViewModel(core: CoreSession) : ViewModel() {
    private val starred = ListFilter(starredOnly = true)

    val artists = PagedList(viewModelScope) { offset, limit ->
        core.library.artists(starred, offset, limit).let { ListPage(it.rows, it.total) }
    }
    val albums = PagedList(viewModelScope) { offset, limit ->
        core.library.albums(starred, offset, limit).let { ListPage(it.rows, it.total) }
    }
    val songs = PagedList(viewModelScope) { offset, limit ->
        core.library.songs(starred, offset, limit).let { ListPage(it.rows, it.total) }
    }

    init {
        reloadOnLibraryChange(core) {
            artists.refresh()
            albums.refresh()
            songs.refresh()
        }
    }
}

@Composable
fun FavouritesScreen(
    model: FavouritesViewModel,
    onBack: () -> Unit,
    onArtist: (String) -> Unit,
    onAlbum: (String) -> Unit,
    onSong: (local.arae.araeplay.core.SongRow) -> Unit,
) {
    Column(modifier = Modifier.fillMaxSize()) {
        TopRow(onBack = onBack)
        val lists = listOf(model.artists, model.albums, model.songs)
        val empty = lists.all { it.rows.isEmpty() }
        LazyColumn(contentPadding = bottomListPadding(), modifier = Modifier.weight(1f).testTag(ListTag)) {
            item(key = "title") { ScreenTitle(title = stringResource(R.string.tab_favourites)) }
            if (model.artists.rows.isNotEmpty()) {
                item(key = "artists-header") { SectionTitle(stringResource(R.string.title_artists)) }
                items(model.artists.rows.size, key = { "artist-${model.artists.rows[it].id}" }) { index ->
                    val artist = model.artists.rows[index]
                    LoadMoreEffect(model.artists, index)
                    ListRow(
                        title = artist.name,
                        subtitle = countText(R.plurals.count_albums, artist.albumCount),
                        onClick = { onArtist(artist.id) },
                        leading = { RowCover(artist.coverArtId) },
                        modifier = itemMotion(),
                    )
                }
            }
            if (model.albums.rows.isNotEmpty()) {
                item(key = "albums-header") { SectionTitle(stringResource(R.string.title_albums)) }
                items(model.albums.rows.size, key = { "album-${model.albums.rows[it].id}" }) { index ->
                    val album = model.albums.rows[index]
                    LoadMoreEffect(model.albums, index)
                    ListRow(
                        title = album.name,
                        subtitle = albumSubtitle(album),
                        onClick = { onAlbum(album.id) },
                        leading = { RowCover(album.coverArtId) },
                        modifier = itemMotion(),
                    )
                }
            }
            if (model.songs.rows.isNotEmpty()) {
                item(key = "songs-header") { SectionTitle(stringResource(R.string.title_songs)) }
                items(model.songs.rows.size, key = { "song-${model.songs.rows[it].id}" }) { index ->
                    val song = model.songs.rows[index]
                    LoadMoreEffect(model.songs, index)
                    SongListRow(
                        song = song,
                        subtitle = song.artistName,
                        onClick = { onSong(song) },
                        onGoToArtist = { onArtist(song.artistId) },
                        modifier = itemMotion(),
                    )
                }
            }
            if (empty) {
                item(key = "status") {
                    PagedListStatus(model.songs, rememberSyncing(), stringResource(R.string.empty_favourites))
                }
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
