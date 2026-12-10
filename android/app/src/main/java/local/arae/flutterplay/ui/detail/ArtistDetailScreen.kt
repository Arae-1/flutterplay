// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.detail

import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.launch
import local.arae.flutterplay.R
import local.arae.flutterplay.core.PinKindView
import local.arae.flutterplay.ui.common.LocalCore
import local.arae.flutterplay.ui.common.SelectionBackHandler
import local.arae.flutterplay.ui.common.SelectionBar
import local.arae.flutterplay.ui.common.allIdsPinned
import local.arae.flutterplay.ui.common.allItemsStarred
import local.arae.flutterplay.ui.common.batchFavourite
import local.arae.flutterplay.ui.common.batchPin
import local.arae.flutterplay.ui.common.rememberPagedSelection
import local.arae.flutterplay.ui.common.rememberSelectionState
import local.arae.flutterplay.core.AlbumRow
import local.arae.flutterplay.core.ArtistInfoResult
import local.arae.flutterplay.core.ArtistRow
import local.arae.flutterplay.core.ListFilter
import local.arae.flutterplay.core.MarkKind
import local.arae.flutterplay.core.OfflineKindView
import local.arae.flutterplay.core.SortScope
import local.arae.flutterplay.core.defaultSortOrder
import local.arae.flutterplay.data.CoreSession
import local.arae.flutterplay.ui.common.AlbumCard
import local.arae.flutterplay.ui.common.AlbumCardPlaceholder
import local.arae.flutterplay.ui.common.CoverImage
import local.arae.flutterplay.ui.common.FastScrollMinRows
import local.arae.flutterplay.ui.common.FastScrollbar
import local.arae.flutterplay.ui.common.ListLoading
import local.arae.flutterplay.ui.common.ListMessage
import local.arae.flutterplay.ui.common.ListPage
import local.arae.flutterplay.ui.common.ListTag
import local.arae.flutterplay.ui.common.LocalSettings
import local.arae.flutterplay.ui.common.PageEffect
import local.arae.flutterplay.ui.common.PagedList
import local.arae.flutterplay.ui.common.PagedListStatus
import local.arae.flutterplay.ui.common.PressShapes
import local.arae.flutterplay.ui.common.PressSurface
import local.arae.flutterplay.ui.common.ScreenMargin
import local.arae.flutterplay.ui.common.bottomListPadding
import local.arae.flutterplay.ui.common.countText
import local.arae.flutterplay.ui.common.detailScrollPadding
import local.arae.flutterplay.ui.common.emptyText
import local.arae.flutterplay.ui.common.reloadOnLibraryChange
import local.arae.flutterplay.ui.common.rememberSyncing
import local.arae.flutterplay.ui.lists.gridCardWidth
import local.arae.flutterplay.ui.player.LocalPlaybackActions

internal const val ARTIST_INFO_LIFETIME_MS = 7L * 24L * 60L * 60L * 1000L
private const val SIMILAR_ARTIST_COUNT = 20u
private const val BIOGRAPHY_COLLAPSED_LINES = 4
private val SIMILAR_CARD_WIDTH = 120.dp

internal fun shouldRefreshArtistInfo(info: ArtistInfoResult, isOnline: Boolean, nowMs: Long): Boolean {
    if (!isOnline) return false
    return info.fetchedAtMs <= 0L || nowMs - info.fetchedAtMs >= ARTIST_INFO_LIFETIME_MS
}

internal fun ArtistInfoResult.hasContent(): Boolean =
    biography.isNotEmpty() || lastFmUrl.isNotEmpty() || musicbrainzId.isNotEmpty() || similarArtists.isNotEmpty()

/** The artist, the artist info, and the albums of the artist. */
class ArtistDetailViewModel(private val core: CoreSession, val id: String) : ViewModel() {
    var artist: ArtistRow? by mutableStateOf(null)
        private set
    var missing: Boolean by mutableStateOf(false)
        private set
    var artistInfo: ArtistInfoResult? by mutableStateOf(null)
        private set
    var refreshing: Boolean by mutableStateOf(false)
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

    fun refresh() {
        if (refreshing) return
        refreshing = true
        viewModelScope.launch {
            try {
                if (core.syncLibraryAndWait(rescan = false)) {
                    loadArtist()
                    albums.refresh()
                }
            } finally {
                refreshing = false
            }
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

    fun loadArtistInfo(showArtistInfo: Boolean) {
        if (!showArtistInfo) return
        viewModelScope.launch {
            val cached = runCatching { core.library.artistInfo(id) }.getOrNull()
            if (cached != null) {
                artistInfo = cached
            }
            val online = core.offline.value.kind == OfflineKindView.ONLINE
            val needsRefresh = cached == null || shouldRefreshArtistInfo(cached, online, System.currentTimeMillis())
            if (needsRefresh && online) {
                runCatching { core.library.refreshArtistInfo(id, SIMILAR_ARTIST_COUNT) }.onSuccess {
                    artistInfo = it
                }
            }
        }
    }
}

@Composable
fun ArtistDetailScreen(
    model: ArtistDetailViewModel,
    onBack: () -> Unit,
    onAlbum: (String) -> Unit,
    onArtist: (String) -> Unit,
) {
    val artist = model.artist
    val albums = model.albums
    val core = LocalCore.current
    val settings = LocalSettings.current
    val actions = LocalPlaybackActions.current
    val pinMap by core.pinMap.collectAsStateWithLifecycle()
    val selection = rememberSelectionState<String>()
    SelectionBackHandler(selection)
    val pagedSelection = rememberPagedSelection(albums, selection) { _, item -> item.id }
    val selectedAlbums = remember(albums.count, selection.selected) { pagedSelection.items }
    val selectedAlbumIds = remember(selectedAlbums) { selectedAlbums.map { it.id } }
    val selectedFilters = remember(selectedAlbumIds) { selectedAlbumIds.map { ListFilter(albumId = it) } }
    val pinnedAlbumIds = remember(pinMap) { pinMap.keys.filter { it.first == PinKindView.ALBUM }.map { it.second }.toSet() }
    val pairs = (albums.count + 1) / 2
    val width = gridCardWidth()
    val state = rememberLazyListState()

    LaunchedEffect(model.id, settings.showArtistInfo) {
        model.loadArtistInfo(settings.showArtistInfo)
    }

    val info = model.artistInfo?.takeIf { settings.showArtistInfo && it.hasContent() }

    DetailPullToRefreshBox(
        isRefreshing = model.refreshing,
        onRefresh = model::refresh,
        modifier = Modifier.fillMaxSize(),
    ) {
        LazyColumn(state = state, contentPadding = bottomListPadding(), modifier = Modifier.fillMaxSize().testTag(ListTag)) {
            item(key = "hero") {
                DetailHero(
                    coverArtId = if (settings.showArtistImages) artist?.coverArtId.orEmpty() else "",
                    onBack = onBack,
                )
            }
            if (artist != null) {
                item(key = "title") {
                    DetailTitle(title = artist.name, meta = countText(R.plurals.count_albums, artist.albumCount))
                }
                item(key = "actions") {
                    ActionRow {
                        PlayListButton(ListFilter(artistId = model.id))
                        ShuffleListButton(ListFilter(artistId = model.id))
                        ActionToggle(
                            checked = artist.starred,
                            onChange = { actions.setFavourite(MarkKind.ARTIST, artist.id, it) },
                            icon = if (artist.starred) R.drawable.ic_favorite else R.drawable.ic_favorite_outline,
                            description = R.string.action_favourite,
                        )
                    }
                }
            } else if (model.missing) {
                item(key = "missing") { ListMessage(stringResource(R.string.error_not_found)) }
            } else {
                item(key = "loading") { ListLoading() }
            }
            if (info != null) {
                item(key = "artist-info") {
                    ArtistInfoSection(
                        info = info,
                        showArtistImages = settings.showArtistImages,
                        onArtist = onArtist,
                    )
                }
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
                            AlbumCard(
                                album = album,
                                width = width,
                                selected = selection.isSelected(album.id),
                                onClick = selection.onClick(album.id) { onAlbum(album.id) },
                                onLongClick = selection.onLongClick(album.id),
                            )
                        }
                    }
                    if (index * 2 + 1 >= albums.count) Spacer(Modifier.width(width))
                }
            }
            item(key = "status") { PagedListStatus(albums, rememberSyncing(), emptyText(R.string.empty_albums, R.string.empty_albums_offline)) }
        }
        if (albums.count > FastScrollMinRows) FastScrollbar(state = state, contentPadding = detailScrollPadding())
        if (selection.active) {
            SelectionBar(
                count = selection.count,
                onClear = selection::clear,
                onSelectAll = pagedSelection::selectAll,
                onPlay = {
                    actions.playFilters(selectedFilters, sourceLabel = artist?.name)
                    selection.clear()
                },
                onPlayNext = {
                    actions.playNextFilters(selectedFilters)
                    selection.clear()
                },
                onAddToQueue = {
                    actions.addToQueueFilters(selectedFilters)
                    selection.clear()
                },
                onAddToPlaylist = {
                    actions.pickPlaylistFilters(selectedFilters)
                    selection.clear()
                },
                favouriteState = allItemsStarred(selectedAlbums) { it.starred },
                onToggleFavourite = {
                    val target = !allItemsStarred(selectedAlbums) { it.starred }
                    batchFavourite(actions, MarkKind.ALBUM, selectedAlbumIds, target)
                    selection.clear()
                },
                pinState = allIdsPinned(selectedAlbumIds, pinnedAlbumIds),
                onTogglePin = {
                    batchPin(core, selectedAlbumIds.map { PinKindView.ALBUM to it }, pinMap)
                    selection.clear()
                },
                modifier = Modifier.align(Alignment.TopCenter),
            )
        }
    }
}

@Composable
private fun ArtistInfoSection(
    info: ArtistInfoResult,
    showArtistImages: Boolean,
    onArtist: (String) -> Unit,
) {
    val context = LocalContext.current
    var bioExpanded by remember(info.biography) { mutableStateOf(false) }
    var bioTruncated by remember(info.biography) { mutableStateOf(false) }

    Column(modifier = Modifier.fillMaxWidth().padding(top = 12.dp, bottom = 8.dp)) {
        Text(
            text = stringResource(R.string.artist_info_title),
            style = MaterialTheme.typography.titleLarge,
            color = MaterialTheme.colorScheme.onSurface,
            modifier = Modifier.padding(horizontal = ScreenMargin),
        )
        if (info.biography.isNotEmpty()) {
            Spacer(Modifier.height(8.dp))
            Text(
                text = info.biography,
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = if (bioExpanded) Int.MAX_VALUE else BIOGRAPHY_COLLAPSED_LINES,
                overflow = TextOverflow.Ellipsis,
                onTextLayout = { result ->
                    if (!bioExpanded) {
                        bioTruncated = result.hasVisualOverflow
                    }
                },
                modifier = Modifier.padding(horizontal = ScreenMargin),
            )
            if (bioTruncated || bioExpanded) {
                TextButton(
                    onClick = { bioExpanded = !bioExpanded },
                    shapes = ButtonDefaults.shapes(),
                    modifier = Modifier.padding(horizontal = 8.dp),
                ) {
                    Text(
                        stringResource(
                            if (bioExpanded) R.string.artist_info_show_less else R.string.artist_info_show_more,
                        ),
                    )
                }
            }
        }
        if (info.lastFmUrl.isNotEmpty() || info.musicbrainzId.isNotEmpty()) {
            Spacer(Modifier.height(8.dp))
            Row(
                modifier = Modifier.fillMaxWidth().padding(horizontal = ScreenMargin),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                if (info.lastFmUrl.isNotEmpty()) {
                    OutlinedButton(
                        onClick = {
                            runCatching {
                                context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(info.lastFmUrl)))
                            }
                        },
                        shapes = ButtonDefaults.shapes(),
                    ) {
                        Text(stringResource(R.string.artist_info_last_fm))
                    }
                }
                if (info.musicbrainzId.isNotEmpty()) {
                    OutlinedButton(
                        onClick = {
                            val url = "https://musicbrainz.org/artist/${info.musicbrainzId}"
                            runCatching {
                                context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)))
                            }
                        },
                        shapes = ButtonDefaults.shapes(),
                    ) {
                        Text(stringResource(R.string.artist_info_musicbrainz))
                    }
                }
            }
        }
        if (info.similarArtists.isNotEmpty()) {
            Spacer(Modifier.height(16.dp))
            Text(
                text = stringResource(R.string.artist_info_similar_artists),
                style = MaterialTheme.typography.titleMedium,
                color = MaterialTheme.colorScheme.onSurface,
                modifier = Modifier.padding(horizontal = ScreenMargin),
            )
            Spacer(Modifier.height(8.dp))
            LazyRow(
                contentPadding = PaddingValues(horizontal = ScreenMargin),
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                items(info.similarArtists, key = { it.id }) { similar ->
                    SimilarArtistCard(
                        artist = similar,
                        showArtistImages = showArtistImages,
                        onClick = { onArtist(similar.id) },
                    )
                }
            }
        }
    }
}

@Composable
private fun SimilarArtistCard(
    artist: ArtistRow,
    showArtistImages: Boolean,
    onClick: () -> Unit,
) {
    PressSurface(
        onClick = onClick,
        modifier = Modifier.width(SIMILAR_CARD_WIDTH),
        shapes = PressShapes(20.dp, 14.dp),
    ) {
        Column {
            CoverImage(
                coverArtId = if (showArtistImages) artist.coverArtId else "",
                width = SIMILAR_CARD_WIDTH,
                modifier = Modifier.size(SIMILAR_CARD_WIDTH),
                shape = CircleShape,
            )
            Spacer(Modifier.height(8.dp))
            Text(
                text = artist.name,
                style = MaterialTheme.typography.bodyLarge,
                color = MaterialTheme.colorScheme.onSurface,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                text = countText(R.plurals.count_albums, artist.albumCount),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}
