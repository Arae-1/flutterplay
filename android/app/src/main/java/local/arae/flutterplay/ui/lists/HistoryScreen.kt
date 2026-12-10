// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.lists

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import java.util.Locale
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.launch
import local.arae.flutterplay.R
import local.arae.flutterplay.core.MarkKind
import local.arae.flutterplay.core.NoticeView
import local.arae.flutterplay.core.PinKindView
import local.arae.flutterplay.core.PlayHistoryEntryView
import local.arae.flutterplay.core.SongOfflineState
import local.arae.flutterplay.core.SortOrder
import local.arae.flutterplay.core.SortScope
import local.arae.flutterplay.core.defaultSortOrder
import local.arae.flutterplay.data.CoreSession
import local.arae.flutterplay.ui.common.DIMMED_ALPHA
import local.arae.flutterplay.ui.common.ListLoading
import local.arae.flutterplay.ui.common.ListMessage
import local.arae.flutterplay.ui.common.ListTag
import local.arae.flutterplay.ui.common.LocalCore
import local.arae.flutterplay.ui.common.ScreenMargin
import local.arae.flutterplay.ui.common.ScreenTitle
import local.arae.flutterplay.ui.common.SelectionBackHandler
import local.arae.flutterplay.ui.common.SelectionBar
import local.arae.flutterplay.ui.common.SongListRow
import local.arae.flutterplay.ui.common.TopRow
import local.arae.flutterplay.ui.common.allIdsPinned
import local.arae.flutterplay.ui.common.allItemsStarred
import local.arae.flutterplay.ui.common.batchFavourite
import local.arae.flutterplay.ui.common.batchPin
import local.arae.flutterplay.ui.common.bottomListPadding
import local.arae.flutterplay.ui.common.itemMotion
import local.arae.flutterplay.ui.common.rememberSelectionState
import local.arae.flutterplay.ui.player.LocalPlaybackActions

enum class HistoryDayBucket { TODAY, YESTERDAY, OTHER }

fun historyDayBucket(
    playedAtMs: Long,
    nowMs: Long = System.currentTimeMillis(),
    zone: ZoneId = ZoneId.systemDefault(),
): Pair<LocalDate, HistoryDayBucket> {
    val date = Instant.ofEpochMilli(playedAtMs).atZone(zone).toLocalDate()
    val today = Instant.ofEpochMilli(nowMs).atZone(zone).toLocalDate()
    val bucket = when (date) {
        today -> HistoryDayBucket.TODAY
        today.minusDays(1) -> HistoryDayBucket.YESTERDAY
        else -> HistoryDayBucket.OTHER
    }
    return date to bucket
}

fun formatHistoryDate(date: LocalDate, locale: Locale = Locale.getDefault()): String =
    date.format(DateTimeFormatter.ofLocalizedDate(FormatStyle.MEDIUM).withLocale(locale))

fun formatHistoryTime(
    playedAtMs: Long,
    zone: ZoneId = ZoneId.systemDefault(),
    locale: Locale = Locale.getDefault(),
): String = Instant.ofEpochMilli(playedAtMs)
    .atZone(zone)
    .toLocalTime()
    .format(DateTimeFormatter.ofLocalizedTime(FormatStyle.SHORT).withLocale(locale))

class HistoryViewModel(private val core: CoreSession) : ViewModel() {
    var entries by mutableStateOf<List<PlayHistoryEntryView>>(emptyList())
        private set
    var sort by mutableStateOf(defaultSortOrder(SortScope.HISTORY))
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

    fun chooseSort(next: SortOrder) {
        sort = next
        viewModelScope.launch { load(isRefresh = false) }
    }

    fun refresh() {
        if (refreshing) return
        viewModelScope.launch { load(isRefresh = true) }
    }

    fun retry() {
        viewModelScope.launch { load(isRefresh = false) }
    }

    fun clearPlays() {
        core.library.clearPlays()
    }

    private suspend fun load(isRefresh: Boolean) {
        if (isRefresh) refreshing = true else if (entries.isEmpty()) loading = true
        val result = runCatching { core.library.playHistory(sort) }
        result.onSuccess { list ->
            entries = list
            error = false
        }.onFailure {
            error = true
        }
        loading = false
        refreshing = false
    }
}

@Composable
fun HistoryScreen(
    model: HistoryViewModel,
    onBack: () -> Unit,
    onArtist: (String) -> Unit,
) {
    val core = LocalCore.current
    val actions = LocalPlaybackActions.current
    val offline by core.playableOnly.collectAsStateWithLifecycle()
    val songStates by core.songStates.collectAsStateWithLifecycle()
    val pinMap by core.pinMap.collectAsStateWithLifecycle()
    var confirmClear by remember { mutableStateOf(false) }

    val showDayHeadings = model.sort.field == "time"
    val songIds = remember(model.entries) { model.entries.map { it.song.id } }
    val selection = rememberSelectionState<Int>()
    SelectionBackHandler(selection)
    val selectedSongs = remember(model.entries, selection.selected) {
        model.entries.filterIndexed { index, _ -> index in selection.selected }.map { it.song }
    }
    val selectedSongIds = remember(selectedSongs) { selectedSongs.map { it.id } }
    val pinnedSongIds = remember(pinMap) { pinMap.keys.filter { it.first == PinKindView.SONG }.map { it.second }.toSet() }
    val title = stringResource(R.string.title_history)

    Column(modifier = Modifier.fillMaxSize()) {
        if (selection.active) {
            SelectionBar(
                count = selection.count,
                onClear = selection::clear,
                onSelectAll = { selection.selectAll(model.entries.indices) },
                onPlay = {
                    actions.playSongs(selectedSongIds, 0, sourceLabel = title)
                    selection.clear()
                },
                onPlayNext = {
                    actions.playNext(selectedSongIds)
                    selection.clear()
                },
                onAddToQueue = {
                    actions.addToQueue(selectedSongIds)
                    selection.clear()
                },
                onAddToPlaylist = {
                    actions.pickPlaylist(selectedSongIds)
                    selection.clear()
                },
                favouriteState = allItemsStarred(selectedSongs) { it.starred },
                onToggleFavourite = {
                    val target = !allItemsStarred(selectedSongs) { it.starred }
                    batchFavourite(actions, MarkKind.SONG, selectedSongIds, target)
                    selection.clear()
                },
                pinState = allIdsPinned(selectedSongIds, pinnedSongIds),
                onTogglePin = {
                    batchPin(core, selectedSongIds.map { PinKindView.SONG to it }, pinMap)
                    selection.clear()
                },
            )
        } else {
            TopRow(onBack = onBack) {
                TextButton(
                    onClick = { confirmClear = true },
                    enabled = model.entries.isNotEmpty(),
                ) {
                    Text(stringResource(R.string.history_clear))
                }
                SortButton(
                    scope = SortScope.HISTORY,
                    sort = model.sort,
                    onChoose = model::chooseSort,
                )
            }
        }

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
                ScreenTitle(title = stringResource(R.string.title_history))
            }
            when {
                model.loading -> item(key = "status") { ListLoading() }
                model.error && model.entries.isEmpty() -> item(key = "status") {
                    ListMessage(
                        text = stringResource(R.string.error_list),
                        actionLabel = stringResource(R.string.action_retry),
                        onAction = model::retry,
                    )
                }
                model.entries.isEmpty() -> item(key = "status") {
                    ListMessage(stringResource(R.string.empty_history))
                }
                else -> {
                    itemsIndexed(
                        items = model.entries,
                        key = { index, entry -> "${entry.playedAtMs}-${entry.song.id}-$index" },
                    ) { index, entry ->
                        if (showDayHeadings) {
                            val (date, bucket) = historyDayBucket(entry.playedAtMs)
                            val prevDate = if (index > 0) {
                                historyDayBucket(model.entries[index - 1].playedAtMs).first
                            } else {
                                null
                            }
                            if (date != prevDate) {
                                val heading = when (bucket) {
                                    HistoryDayBucket.TODAY -> stringResource(R.string.history_today)
                                    HistoryDayBucket.YESTERDAY -> stringResource(R.string.history_yesterday)
                                    HistoryDayBucket.OTHER -> formatHistoryDate(date)
                                }
                                Text(
                                    text = heading,
                                    style = MaterialTheme.typography.titleSmall,
                                    color = MaterialTheme.colorScheme.primary,
                                    modifier = Modifier.padding(
                                        start = ScreenMargin,
                                        end = ScreenMargin,
                                        top = 16.dp,
                                        bottom = 4.dp,
                                    ),
                                )
                            }
                        }
                        val dimmed = offline && songStates[entry.song.id] != SongOfflineState.READY
                        val timeText = formatHistoryTime(entry.playedAtMs)
                        val subtitle = listOf(entry.song.artistName, timeText)
                            .filter { it.isNotBlank() }
                            .joinToString(" • ")
                        SongListRow(
                            song = entry.song,
                            subtitle = subtitle,
                            selected = selection.isSelected(index),
                            onClick = selection.onClick(index) {
                                if (dimmed) {
                                    core.postNotice(NoticeView.OfflineNotPossible)
                                } else {
                                    actions.playSongs(songIds, index)
                                }
                            },
                            onLongClick = selection.onLongClick(index),
                            onGoToArtist = { onArtist(entry.song.artistId) },
                            modifier = itemMotion().alpha(if (dimmed) DIMMED_ALPHA else 1f),
                        )
                    }
                }
            }
        }
        }
    }

    if (confirmClear) {
        AlertDialog(
            onDismissRequest = { confirmClear = false },
            title = { Text(stringResource(R.string.history_clear_title)) },
            text = { Text(stringResource(R.string.history_clear_message)) },
            confirmButton = {
                TextButton(
                    onClick = {
                        model.clearPlays()
                        confirmClear = false
                    },
                ) {
                    Text(stringResource(R.string.action_clear))
                }
            },
            dismissButton = {
                TextButton(onClick = { confirmClear = false }) {
                    Text(stringResource(R.string.action_cancel))
                }
            },
        )
    }
}
