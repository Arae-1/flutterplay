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
import local.arae.araeplay.ui.common.LoadMoreEffect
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
        core.library.albums(filter, offset, limit).let { ListPage(it.rows, it.total) }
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
    val pairs = remember(albums.rows) { albums.rows.chunked(2) }
    val width = gridCardWidth()
    LazyColumn(contentPadding = bottomListPadding(), modifier = Modifier.fillMaxSize().testTag(ListTag)) {
        item(key = "hero") { DetailHero(coverArtId = artist?.coverArtId.orEmpty(), onBack = onBack) }
        if (artist != null) {
            item(key = "title") {
                DetailTitle(title = artist.name, meta = countText(R.plurals.count_albums, artist.albumCount))
            }
            item(key = "actions") {
                ActionRow {
                    PlayListButton(ListFilter(artistId = model.id))
                    ShuffleToggle()
                }
            }
        } else if (model.missing) {
            item(key = "missing") { ListMessage(stringResource(R.string.error_not_found)) }
        } else {
            item(key = "loading") { ListLoading() }
        }
        items(count = pairs.size, key = { pairs[it].first().id }) { index ->
            LoadMoreEffect(albums, index * 2 + 1)
            Row(
                modifier = Modifier.fillMaxWidth().padding(horizontal = ScreenMargin).padding(top = 16.dp),
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                for (album in pairs[index]) {
                    AlbumCard(album = album, width = width, onClick = { onAlbum(album.id) })
                }
                if (pairs[index].size == 1) Spacer(Modifier.width(width))
            }
        }
        item(key = "status") { PagedListStatus(albums, rememberSyncing(), stringResource(R.string.empty_albums)) }
    }
}
