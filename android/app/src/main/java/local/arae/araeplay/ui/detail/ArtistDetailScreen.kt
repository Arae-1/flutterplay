// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay.ui.detail

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.launch
import local.arae.araeplay.R
import local.arae.araeplay.ui.common.emptyText
import local.arae.araeplay.ui.common.ListTag
import local.arae.araeplay.core.AlbumRow
import local.arae.araeplay.core.ArtistRow
import local.arae.araeplay.core.ListFilter
import local.arae.araeplay.core.SortScope
import local.arae.araeplay.core.defaultSortOrder
import local.arae.araeplay.data.CoreSession
import local.arae.araeplay.ui.common.AlbumCard
import local.arae.araeplay.ui.common.ListLoading
import local.arae.araeplay.ui.common.ListMessage
import local.arae.araeplay.ui.common.ListPage
import local.arae.araeplay.ui.common.AlbumCardPlaceholder
import local.arae.araeplay.ui.common.FastScrollMinRows
import local.arae.araeplay.ui.common.FastScrollbar
import local.arae.araeplay.ui.common.PageEffect
import local.arae.araeplay.ui.common.detailScrollPadding
import local.arae.araeplay.ui.common.PagedList
import local.arae.araeplay.ui.common.PagedListStatus
import local.arae.araeplay.ui.common.ScreenMargin
import local.arae.araeplay.ui.common.bottomListPadding
import local.arae.araeplay.ui.common.countText
import local.arae.araeplay.ui.common.reloadOnLibraryChange
import local.arae.araeplay.ui.common.rememberSyncing
import local.arae.araeplay.ui.lists.gridCardWidth

/** The artist and the albums of the artist. */
class ArtistDetailViewModel(private val core: CoreSession, val id: String) : ViewModel() {
    var artist: ArtistRow? by mutableStateOf(null)
        private set
    var missing: Boolean by mutableStateOf(false)
        private set

    val albums = PagedList(viewModelScope) { offset, limit ->
        val filter = ListFilter(artistId = id, sort = defaultSortOrder(SortScope.ARTIST_ALBUMS))
        core.library.albums(core.visible(filter), offset, limit).let { ListPage(it.rows, it.total) }
    }

    init {
        loadArtist()
        reloadOnLibraryChange(core) {
            loadArtist()
            albums.refresh()
        }
    }

    private fun loadArtist() {
        viewModelScope.launch {
            runCatching { core.library.artist(id) }.onSuccess {
                artist = it
                missing = it == null
            }
        }
    }
}

@Composable
fun ArtistDetailScreen(model: ArtistDetailViewModel, onBack: () -> Unit, onAlbum: (String) -> Unit) {
    val artist = model.artist
    val albums = model.albums
    val pairs = (albums.count + 1) / 2
    val width = gridCardWidth()
    val state = rememberLazyListState()
    Box(modifier = Modifier.fillMaxSize()) {
    LazyColumn(state = state, contentPadding = bottomListPadding(), modifier = Modifier.fillMaxSize().testTag(ListTag)) {
        item(key = "hero") { DetailHero(coverArtId = artist?.coverArtId.orEmpty(), onBack = onBack) }
        if (artist != null) {
            item(key = "title") {
                DetailTitle(title = artist.name, meta = countText(R.plurals.count_albums, artist.albumCount))
            }
            item(key = "actions") {
                ActionRow {
                    PlayListButton(ListFilter(artistId = model.id))
                    ShuffleListButton(ListFilter(artistId = model.id))
                }
            }
        } else if (model.missing) {
            item(key = "missing") { ListMessage(stringResource(R.string.error_not_found)) }
        } else {
            item(key = "loading") { ListLoading() }
        }
        items(count = pairs, key = { it }) { index ->
            PageEffect(albums, index * 2)
            Row(
                modifier = Modifier.fillMaxWidth().padding(horizontal = ScreenMargin).padding(top = 16.dp),
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                for (row in index * 2 until minOf(index * 2 + 2, albums.count)) {
                    val album = albums[row]
                    if (album == null) {
                        AlbumCardPlaceholder(width)
                    } else {
                        AlbumCard(album = album, width = width, onClick = { onAlbum(album.id) })
                    }
                }
                if (index * 2 + 1 >= albums.count) Spacer(Modifier.width(width))
            }
        }
        item(key = "status") { PagedListStatus(albums, rememberSyncing(), emptyText(R.string.empty_albums, R.string.empty_albums_offline)) }
    }
    if (albums.count > FastScrollMinRows) FastScrollbar(state = state, contentPadding = detailScrollPadding())
    }
}
