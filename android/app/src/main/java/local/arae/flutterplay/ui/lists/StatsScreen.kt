// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.lists

import androidx.annotation.StringRes
import androidx.compose.foundation.background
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
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import java.time.Instant
import java.time.ZoneId
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.launch
import local.arae.flutterplay.R
import local.arae.flutterplay.core.ListeningStatsView
import local.arae.flutterplay.core.NoticeView
import local.arae.flutterplay.core.SongOfflineState
import local.arae.flutterplay.data.CoreSession
import local.arae.flutterplay.ui.common.DIMMED_ALPHA
import local.arae.flutterplay.ui.common.ListLoading
import local.arae.flutterplay.ui.common.ListMessage
import local.arae.flutterplay.ui.common.ListRow
import local.arae.flutterplay.ui.common.ListTag
import local.arae.flutterplay.ui.common.LocalCore
import local.arae.flutterplay.ui.common.RowCover
import local.arae.flutterplay.ui.common.RowCoverSize
import local.arae.flutterplay.ui.common.ScreenMargin
import local.arae.flutterplay.ui.common.ScreenTitle
import local.arae.flutterplay.ui.common.SongListRow
import local.arae.flutterplay.ui.common.TopRow
import local.arae.flutterplay.ui.common.bottomListPadding
import local.arae.flutterplay.ui.common.itemMotion
import local.arae.flutterplay.ui.player.LocalPlaybackActions

private const val TOP_STATS_LIMIT = 10

enum class StatsPeriod(@StringRes val label: Int) {
    ALL_TIME(R.string.stats_period_all_time),
    LAST_7_DAYS(R.string.stats_period_7_days),
    LAST_30_DAYS(R.string.stats_period_30_days),
    LAST_90_DAYS(R.string.stats_period_90_days),
    THIS_YEAR(R.string.stats_period_this_year),
}

fun statsPeriodBounds(
    period: StatsPeriod,
    nowMs: Long = System.currentTimeMillis(),
    zone: ZoneId = ZoneId.systemDefault(),
): Pair<Long, Long> {
    if (period == StatsPeriod.ALL_TIME) return 0L to 0L
    val today = Instant.ofEpochMilli(nowMs).atZone(zone).toLocalDate()
    val startDate = when (period) {
        StatsPeriod.ALL_TIME -> today
        StatsPeriod.LAST_7_DAYS -> today.minusDays(6)
        StatsPeriod.LAST_30_DAYS -> today.minusDays(29)
        StatsPeriod.LAST_90_DAYS -> today.minusDays(89)
        StatsPeriod.THIS_YEAR -> today.withDayOfYear(1)
    }
    return startDate.atStartOfDay(zone).toInstant().toEpochMilli() to 0L
}

fun formatListeningDuration(durationMs: Long): String {
    val totalMinutes = (durationMs.coerceAtLeast(0L) / 60_000L)
    val hours = totalMinutes / 60L
    val minutes = totalMinutes % 60L
    return if (hours > 0L) "${hours}h ${minutes}m" else "${minutes}m"
}

class StatsViewModel(private val core: CoreSession) : ViewModel() {
    var period by mutableStateOf(StatsPeriod.ALL_TIME)
        private set
    var stats by mutableStateOf<ListeningStatsView?>(null)
        private set
    var loading by mutableStateOf(true)
        private set
    var refreshing by mutableStateOf(false)
        private set
    var error by mutableStateOf(false)
        private set

    init {
        viewModelScope.launch { load(isRefresh = false) }
        viewModelScope.launch {
            core.libraryRevision.drop(1).collect { load(isRefresh = false) }
        }
    }

    fun selectPeriod(next: StatsPeriod) {
        if (period == next) return
        period = next
        viewModelScope.launch { load(isRefresh = false) }
    }

    fun refresh() {
        if (refreshing) return
        viewModelScope.launch { load(isRefresh = true) }
    }

    fun retry() {
        viewModelScope.launch { load(isRefresh = false) }
    }

    private suspend fun load(isRefresh: Boolean) {
        if (isRefresh) refreshing = true else if (stats == null) loading = true
        val (sinceMs, untilMs) = statsPeriodBounds(period)
        val result = runCatching { core.library.listeningStats(sinceMs, untilMs, TOP_STATS_LIMIT) }
        result.onSuccess { report ->
            stats = report
            error = false
        }.onFailure {
            error = true
        }
        loading = false
        refreshing = false
    }
}

@Composable
fun StatsScreen(
    model: StatsViewModel,
    onBack: () -> Unit,
    onArtist: (String) -> Unit,
    onAlbum: (String) -> Unit,
) {
    val core = LocalCore.current
    val actions = LocalPlaybackActions.current
    val offline by core.playableOnly.collectAsStateWithLifecycle()
    val songStates by core.songStates.collectAsStateWithLifecycle()

    Column(modifier = Modifier.fillMaxSize()) {
        TopRow(onBack = onBack)
        PullToRefreshBox(
            isRefreshing = model.refreshing,
            onRefresh = model::refresh,
            modifier = Modifier.weight(1f),
        ) {
            LazyColumn(
                contentPadding = bottomListPadding(),
                modifier = Modifier.fillMaxSize().testTag(ListTag),
            ) {
            item(key = "title") {
                ScreenTitle(title = stringResource(R.string.title_stats))
            }
            item(key = "periods") {
                LazyRow(
                    contentPadding = PaddingValues(horizontal = ScreenMargin, vertical = 8.dp),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    items(StatsPeriod.entries) { period ->
                        FilterChip(
                            selected = model.period == period,
                            onClick = { model.selectPeriod(period) },
                            label = { Text(stringResource(period.label)) },
                        )
                    }
                }
            }

            val report = model.stats
            when {
                model.loading && report == null -> item(key = "status") { ListLoading() }
                model.error && report == null -> item(key = "status") {
                    ListMessage(
                        text = stringResource(R.string.error_list),
                        actionLabel = stringResource(R.string.action_retry),
                        onAction = model::retry,
                    )
                }
                report == null || report.summary.totalPlays == 0 -> item(key = "status") {
                    ListMessage(stringResource(R.string.empty_stats))
                }
                else -> {
                    item(key = "summary") {
                        Column(
                            modifier = Modifier.padding(horizontal = ScreenMargin, vertical = 8.dp),
                            verticalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                            ) {
                                StatSummaryCard(
                                    label = stringResource(R.string.stats_total_plays),
                                    value = report.summary.totalPlays.toString(),
                                    modifier = Modifier.weight(1f),
                                )
                                StatSummaryCard(
                                    label = stringResource(R.string.stats_listening_time),
                                    value = formatListeningDuration(report.summary.totalDurationMs),
                                    modifier = Modifier.weight(1f),
                                )
                            }
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                            ) {
                                StatSummaryCard(
                                    label = stringResource(R.string.stats_unique_songs),
                                    value = report.summary.uniqueSongs.toString(),
                                    modifier = Modifier.weight(1f),
                                )
                                StatSummaryCard(
                                    label = stringResource(R.string.stats_unique_artists),
                                    value = report.summary.uniqueArtists.toString(),
                                    modifier = Modifier.weight(1f),
                                )
                                StatSummaryCard(
                                    label = stringResource(R.string.stats_unique_albums),
                                    value = report.summary.uniqueAlbums.toString(),
                                    modifier = Modifier.weight(1f),
                                )
                            }
                        }
                    }

                    if (report.topArtists.isNotEmpty()) {
                        item(key = "top-artists-title") {
                            Spacer(Modifier.height(8.dp))
                            StatsSectionHeading(stringResource(R.string.stats_top_artists))
                        }
                        itemsIndexed(
                            items = report.topArtists,
                            key = { index, artist -> "artist-${artist.artistId}-$index" },
                        ) { index, artist ->
                            val plays = pluralStringResource(R.plurals.count_plays, artist.playCount, artist.playCount)
                            val duration = formatListeningDuration(artist.totalDurationMs)
                            ListRow(
                                title = artist.artistName,
                                subtitle = "$plays • $duration",
                                onClick = { if (artist.artistId.isNotEmpty()) onArtist(artist.artistId) },
                                modifier = itemMotion(),
                                leading = {
                                    Box(
                                        modifier = Modifier
                                            .size(RowCoverSize)
                                            .background(MaterialTheme.colorScheme.secondaryContainer, RoundedCornerShape(16.dp)),
                                        contentAlignment = Alignment.Center,
                                    ) {
                                        Text(
                                            text = "${index + 1}",
                                            style = MaterialTheme.typography.titleMedium,
                                            color = MaterialTheme.colorScheme.onSecondaryContainer,
                                        )
                                    }
                                },
                            )
                        }
                    }

                    if (report.topAlbums.isNotEmpty()) {
                        item(key = "top-albums-title") {
                            Spacer(Modifier.height(8.dp))
                            StatsSectionHeading(stringResource(R.string.stats_top_albums))
                        }
                        itemsIndexed(
                            items = report.topAlbums,
                            key = { index, album -> "album-${album.albumId}-$index" },
                        ) { _, album ->
                            val plays = pluralStringResource(R.plurals.count_plays, album.playCount, album.playCount)
                            val subtitle = listOf(album.artistName, plays)
                                .filter { it.isNotBlank() }
                                .joinToString(" • ")
                            ListRow(
                                title = album.albumName,
                                subtitle = subtitle,
                                onClick = { if (album.albumId.isNotEmpty()) onAlbum(album.albumId) },
                                modifier = itemMotion(),
                                leading = { RowCover(album.coverArtId) },
                            )
                        }
                    }

                    if (report.topSongs.isNotEmpty()) {
                        item(key = "top-songs-title") {
                            Spacer(Modifier.height(8.dp))
                            StatsSectionHeading(stringResource(R.string.stats_top_songs))
                        }
                        val songIds = report.topSongs.map { it.song.id }
                        itemsIndexed(
                            items = report.topSongs,
                            key = { index, stat -> "song-${stat.song.id}-$index" },
                        ) { index, stat ->
                            val plays = pluralStringResource(R.plurals.count_plays, stat.playCount, stat.playCount)
                            val subtitle = listOf(stat.song.artistName, plays)
                                .filter { it.isNotBlank() }
                                .joinToString(" • ")
                            val dimmed = offline && songStates[stat.song.id] != SongOfflineState.READY
                            SongListRow(
                                song = stat.song,
                                subtitle = subtitle,
                                onClick = {
                                    if (dimmed) {
                                        core.postNotice(NoticeView.OfflineNotPossible)
                                    } else {
                                        actions.playSongs(songIds, index)
                                    }
                                },
                                onGoToArtist = { onArtist(stat.song.artistId) },
                                modifier = itemMotion().alpha(if (dimmed) DIMMED_ALPHA else 1f),
                            )
                        }
                    }
                }
            }
        }
        }
    }
}

@Composable
private fun StatsSectionHeading(title: String) {
    Text(
        text = title,
        style = MaterialTheme.typography.titleMedium,
        color = MaterialTheme.colorScheme.onSurface,
        modifier = Modifier.padding(horizontal = ScreenMargin, vertical = 8.dp),
    )
}

@Composable
private fun StatSummaryCard(
    label: String,
    value: String,
    modifier: Modifier = Modifier,
) {
    Surface(
        modifier = modifier,
        shape = RoundedCornerShape(20.dp),
        color = MaterialTheme.colorScheme.surfaceContainerHigh,
    ) {
        Column(modifier = Modifier.padding(16.dp)) {
            Text(
                text = value,
                style = MaterialTheme.typography.headlineSmall,
                color = MaterialTheme.colorScheme.onSurface,
            )
            Spacer(Modifier.height(4.dp))
            Text(
                text = label,
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}
