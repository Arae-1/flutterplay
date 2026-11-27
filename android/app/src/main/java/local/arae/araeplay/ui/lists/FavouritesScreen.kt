// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay.ui.lists

import local.arae.araeplay.ui.common.LocalSettings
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
import local.arae.araeplay.ui.common.ListRowPlaceholder
import local.arae.araeplay.ui.common.PageEffect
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
        core.library.artists(core.visible(starred), offset, limit).let { ListPage(it.rows, it.total) }
    }
    val albums = PagedList(viewModelScope) { offset, limit ->
        core.library.albums(core.visible(starred), offset, limit).let { ListPage(it.rows, it.total) }
    }
    val songs = PagedList(viewModelScope) { offset, limit ->
        core.library.songs(core.visible(starred), offset, limit).let { ListPage(it.rows, it.total) }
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
        val empty = lists.all { it.count == 0 }
        LazyColumn(contentPadding = bottomListPadding(), modifier = Modifier.weight(1f).testTag(ListTag)) {
            item(key = "title") { ScreenTitle(title = stringResource(R.string.tab_favourites)) }
            if (model.artists.count > 0) {
                item(key = "artists-header") { SectionTitle(stringResource(R.string.title_artists)) }
                items(model.artists.count, key = { "artist-$it" }) { index ->
                    PageEffect(model.artists, index)
                    val artist = model.artists[index] ?: return@items ListRowPlaceholder(itemMotion())
                    val showArtistImages = LocalSettings.current.showArtistImages
                    ListRow(
                        title = artist.name,
                        subtitle = countText(R.plurals.count_albums, artist.albumCount),
                        onClick = { onArtist(artist.id) },
                        leading = { RowCover(if (showArtistImages) artist.coverArtId else "") },
                        modifier = itemMotion(),
                    )
                }
            }
            if (model.albums.count > 0) {
                item(key = "albums-header") { SectionTitle(stringResource(R.string.title_albums)) }
                items(model.albums.count, key = { "album-$it" }) { index ->
                    PageEffect(model.albums, index)
                    val album = model.albums[index] ?: return@items ListRowPlaceholder(itemMotion())
                    ListRow(
                        title = album.name,
                        subtitle = albumSubtitle(album),
                        onClick = { onAlbum(album.id) },
                        leading = { RowCover(album.coverArtId) },
                        modifier = itemMotion(),
                    )
                }
            }
            if (model.songs.count > 0) {
                item(key = "songs-header") { SectionTitle(stringResource(R.string.title_songs)) }
                items(model.songs.count, key = { "song-$it" }) { index ->
                    PageEffect(model.songs, index)
                    val song = model.songs[index] ?: return@items ListRowPlaceholder(itemMotion())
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
