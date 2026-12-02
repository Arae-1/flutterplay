// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.downloads

import android.text.format.Formatter
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlinx.coroutines.launch
import local.arae.flutterplay.R
import local.arae.flutterplay.core.DownloadsView
import local.arae.flutterplay.core.ListFilter
import local.arae.flutterplay.core.OfflineKindView
import local.arae.flutterplay.core.PinKindView
import local.arae.flutterplay.core.PinRow
import local.arae.flutterplay.core.StopReasonView
import local.arae.flutterplay.data.DownloadStatus
import local.arae.flutterplay.data.downloadStatuses
import local.arae.flutterplay.data.fraction
import local.arae.flutterplay.data.inScreenOrder
import local.arae.flutterplay.data.pinMark
import local.arae.flutterplay.data.work
import local.arae.flutterplay.FlutterplayApplication
import local.arae.flutterplay.ui.common.AppMenu
import local.arae.flutterplay.ui.common.ConfirmDialog
import local.arae.flutterplay.ui.common.CoverImage
import local.arae.flutterplay.ui.common.ListMessage
import local.arae.flutterplay.ui.common.ListRow
import local.arae.flutterplay.ui.common.ListTag
import local.arae.flutterplay.ui.common.LocalCore
import local.arae.flutterplay.ui.common.MenuEntry
import local.arae.flutterplay.ui.common.OfflineStateIcon
import local.arae.flutterplay.ui.common.RemoveOfflineDialog
import local.arae.flutterplay.ui.common.ScreenMargin
import local.arae.flutterplay.ui.common.ScreenTitle
import local.arae.flutterplay.ui.common.SelectionBackHandler
import local.arae.flutterplay.ui.common.SelectionBar
import local.arae.flutterplay.ui.common.TopRow
import local.arae.flutterplay.ui.common.bottomListPadding
import local.arae.flutterplay.ui.common.rememberOfflineGate
import local.arae.flutterplay.ui.common.rememberSelectionState
import local.arae.flutterplay.ui.player.LocalPlaybackActions

/** The tags of the controls of the screen "Downloads". */
object DownloadsTags {
    const val Screen = "downloads-screen"
    const val Pause = "downloads-pause"
    const val More = "downloads-more"
    const val Footer = "downloads-footer"
    const val Empty = "downloads-empty"
    const val Status = "downloads-status"
    const val StatusAction = "downloads-status-action"
    const val AgainConfirm = "downloads-again-confirm"
    fun row(kind: PinKindView, id: String) = "downloads-row-${kind.name}-$id"
    fun remove(kind: PinKindView, id: String) = "downloads-remove-${kind.name}-$id"
}

private data class PinKey(val kind: PinKindView, val id: String)

/**
 * The screen "Downloads" (OFFLINE_DESIGN.md, section 4.3): the status of the downloads, the list of the pins, and the used space.
 * [onOpenAlbum] and [onOpenPlaylist] open the detail screen of a pin. [onSettings] opens the settings page of the downloads.
 */
@Composable
fun DownloadsScreen(
    onBack: () -> Unit,
    onOpenAlbum: (String) -> Unit,
    onOpenPlaylist: (String) -> Unit,
    onSettings: () -> Unit,
) {
    val app = LocalContext.current.applicationContext as FlutterplayApplication
    val core = LocalCore.current
    val actions = LocalPlaybackActions.current
    val scope = rememberCoroutineScope()
    val pins by core.pins.collectAsStateWithLifecycle()
    val downloads by core.downloads.collectAsStateWithLifecycle()
    val rows = remember(pins) { pins.inScreenOrder() }
    val statuses = downloadStatuses(downloads)
    var removing by remember { mutableStateOf<PinRow?>(null) }
    var confirmBatchRemove by remember { mutableStateOf(false) }
    var askAgain by remember { mutableStateOf(false) }
    val gate = rememberOfflineGate()
    val freeBytes = rememberFreeBytes(downloads)
    val selection = rememberSelectionState<PinKey>()
    SelectionBackHandler(selection)
    val selectedRows = remember(rows, selection.selected) {
        rows.filter { PinKey(it.kind, it.id) in selection.selected }
    }
    val title = stringResource(R.string.tab_downloads)

    suspend fun resolveSongIds(): List<String> = selectedRows.flatMap { row ->
        when (row.kind) {
            PinKindView.ALBUM -> runCatching { core.library.songIds(core.visible(ListFilter(albumId = row.id))) }.getOrDefault(emptyList())
            PinKindView.PLAYLIST -> runCatching { core.library.songIds(core.visible(ListFilter(playlistId = row.id))) }.getOrDefault(emptyList())
            PinKindView.SONG -> listOf(row.id)
        }
    }

    Column(modifier = Modifier.fillMaxSize().testTag(DownloadsTags.Screen)) {
        if (selection.active) {
            SelectionBar(
                count = selection.count,
                onClear = selection::clear,
                onSelectAll = { selection.selectAll(rows.map { PinKey(it.kind, it.id) }) },
                onPlay = {
                    scope.launch {
                        val ids = resolveSongIds()
                        if (ids.isNotEmpty()) actions.playSongs(ids, 0, sourceLabel = title)
                    }
                    selection.clear()
                },
                onPlayNext = {
                    scope.launch {
                        val ids = resolveSongIds()
                        if (ids.isNotEmpty()) actions.playNext(ids)
                    }
                    selection.clear()
                },
                onAddToQueue = {
                    scope.launch {
                        val ids = resolveSongIds()
                        if (ids.isNotEmpty()) actions.addToQueue(ids)
                    }
                    selection.clear()
                },
                onAddToPlaylist = {
                    scope.launch {
                        val ids = resolveSongIds()
                        if (ids.isNotEmpty()) actions.pickPlaylist(ids)
                    }
                    selection.clear()
                },
                removeLabel = stringResource(R.string.selection_unpin),
                onRemove = {
                    if (selectedRows.any { it.kind != PinKindView.SONG }) {
                        confirmBatchRemove = true
                    } else {
                        selectedRows.forEach { core.library.unpin(it.kind, it.id) }
                        selection.clear()
                    }
                },
            )
        } else {
            TopRow(onBack = onBack) {
                val d = downloads
                val paused = d?.stopReason == StopReasonView.USER_PAUSED
                if (d != null && (d.work > 0 || paused)) {
                    IconButton(
                        onClick = { if (paused) core.library.resumeDownloads() else core.library.pauseDownloads() },
                        shapes = IconButtonDefaults.shapes(),
                        modifier = Modifier.testTag(DownloadsTags.Pause),
                    ) {
                        Icon(
                            painterResource(if (paused) R.drawable.ic_play_arrow else R.drawable.ic_pause),
                            contentDescription = stringResource(if (paused) R.string.downloads_resume else R.string.downloads_pause),
                        )
                    }
                }
                DownloadsMenu(
                    hasFailures = (downloads?.failed ?: 0) > 0,
                    canRedownload = rows.isNotEmpty(),
                    onRetry = { gate { core.library.retryFailedDownloads() } },
                    onAgain = { gate { askAgain = true } },
                    onSettings = onSettings,
                )
            }
        }
        LazyColumn(contentPadding = bottomListPadding(), modifier = Modifier.weight(1f).testTag(ListTag)) {
            item(key = "title") { ScreenTitle(title = title) }
            if (statuses.isNotEmpty()) {
                item(key = "status") {
                    Column(
                        modifier = Modifier.padding(horizontal = ScreenMargin).padding(top = 16.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        for (status in statuses) {
                            StatusRow(
                                status = status,
                                onRetry = { gate { core.library.retryFailedDownloads() } },
                                onDownloadNow = app::downloadNow,
                            )
                        }
                    }
                }
            }
            if (rows.isEmpty()) {
                item(key = "empty") { ListMessage(stringResource(R.string.downloads_empty), Modifier.testTag(DownloadsTags.Empty)) }
            } else {
                items(rows, key = { "${it.kind}-${it.id}" }) { row ->
                    val key = PinKey(row.kind, row.id)
                    PinListRow(
                        row = row,
                        downloads = downloads,
                        selected = selection.isSelected(key),
                        onOpen = selection.onClick(key) {
                            when (row.kind) {
                                PinKindView.ALBUM -> onOpenAlbum(row.id)
                                PinKindView.PLAYLIST -> onOpenPlaylist(row.id)
                                PinKindView.SONG -> actions.playSongs(listOf(row.id), 0, sourceLabel = title)
                            }
                        },
                        onLongClick = selection.onLongClick(key),
                        onRemove = {
                            // A song goes at once. An album or a playlist asks first (OFFLINE_DESIGN.md, section 4.1).
                            if (row.kind == PinKindView.SONG) core.library.unpin(row.kind, row.id) else removing = row
                        },
                    )
                }
                item(key = "footer") { Footer(downloads, freeBytes) }
            }
        }
    }
    removing?.let { row ->
        RemoveOfflineDialog(name = row.name, onConfirm = { core.library.unpin(row.kind, row.id) }, onDismiss = { removing = null })
    }
    if (confirmBatchRemove) {
        ConfirmDialog(
            title = stringResource(R.string.remove_offline_title),
            text = stringResource(R.string.selection_remove_offline_text, selectedRows.size),
            confirmLabel = stringResource(R.string.remove_offline_confirm),
            onConfirm = {
                selectedRows.forEach { core.library.unpin(it.kind, it.id) }
                selection.clear()
            },
            onDismiss = { confirmBatchRemove = false },
        )
    }
    if (askAgain) RedownloadDialog(onDismiss = { askAgain = false })
}

/** The free bytes of the disk of the offline files, or `null` when unknown. It reads again when the downloads change. */
@Composable
fun rememberFreeBytes(downloads: DownloadsView?): Long? {
    val core = LocalCore.current
    var free by remember { mutableStateOf<Long?>(null) }
    LaunchedEffect(downloads?.revision, downloads?.ready, downloads?.moving) {
        free = runCatching { core.library.offlineFreeBytes() }.getOrNull()?.takeIf { it >= 0 }
    }
    return free
}

@Composable
private fun DownloadsMenu(
    hasFailures: Boolean,
    canRedownload: Boolean,
    onRetry: () -> Unit,
    onAgain: () -> Unit,
    onSettings: () -> Unit,
) {
    var expanded by remember { mutableStateOf(false) }
    val offline by LocalCore.current.offline.collectAsStateWithLifecycle()
    val dimmed = offline.kind != OfflineKindView.ONLINE
    Box {
        IconButton(onClick = { expanded = true }, shapes = IconButtonDefaults.shapes(), modifier = Modifier.testTag(DownloadsTags.More)) {
            Icon(painterResource(R.drawable.ic_more_vert), contentDescription = stringResource(R.string.action_more_options))
        }
        AppMenu(
            expanded = expanded,
            onDismiss = { expanded = false },
            entries = listOfNotNull(
                if (hasFailures) MenuEntry(text = stringResource(R.string.action_retry), onClick = onRetry, dimmed = dimmed) else null,
                MenuEntry(
                    text = stringResource(R.string.downloads_all_again),
                    onClick = onAgain,
                    enabled = canRedownload,
                    dimmed = dimmed,
                ),
                MenuEntry(text = stringResource(R.string.tab_settings), onClick = onSettings),
            ),
        )
    }
}

/** A row of the status block: 56 dp high, with an optional action. A run shows a progress bar under the text. */
@Composable
private fun StatusRow(status: DownloadStatus, onRetry: () -> Unit, onDownloadNow: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    val problem = status is DownloadStatus.Problem
    val container = if (problem) colors.errorContainer else colors.surfaceContainer
    val content = if (problem) colors.onErrorContainer else colors.onSurface
    val text = when (status) {
        is DownloadStatus.Problem -> stringResource(
            when (status.reason) {
                StopReasonView.DISK_FULL -> R.string.dl_problem_disk_full
                StopReasonView.NO_STORAGE -> R.string.dl_problem_no_storage
                else -> R.string.dl_problem_write
            },
        )
        is DownloadStatus.Running -> stringResource(R.string.downloads_status_running, status.done, status.total)
        DownloadStatus.WaitsForWifi -> stringResource(R.string.downloads_status_wifi)
        DownloadStatus.WaitsForOnline -> stringResource(R.string.downloads_status_online)
        is DownloadStatus.Paused -> pluralStringResource(R.plurals.downloads_status_paused, status.waiting, status.waiting)
        is DownloadStatus.Failures -> pluralStringResource(R.plurals.downloads_status_failed, status.count, status.count)
    }
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 56.dp)
            .background(container, RoundedCornerShape(20.dp))
            .padding(start = 16.dp, end = 8.dp)
            .testTag(DownloadsTags.Status),
        verticalArrangement = Arrangement.Center,
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.heightIn(min = 56.dp)) {
            Text(text, style = MaterialTheme.typography.bodyLarge, color = content, modifier = Modifier.weight(1f))
            val action = when (status) {
                is DownloadStatus.Problem, is DownloadStatus.Failures -> stringResource(R.string.action_retry) to onRetry
                DownloadStatus.WaitsForWifi -> stringResource(R.string.downloads_download_now) to onDownloadNow
                else -> null
            }
            if (action != null) {
                TextButton(onClick = action.second, shapes = ButtonDefaults.shapes(), modifier = Modifier.testTag(DownloadsTags.StatusAction)) {
                    Text(action.first, color = if (problem) colors.onErrorContainer else colors.primary)
                }
            }
        }
        if (status is DownloadStatus.Running) {
            LinearProgressIndicator(
                progress = { if (status.total <= 0) 0f else (status.done.toFloat() / status.total).coerceIn(0f, 1f) },
                modifier = Modifier.fillMaxWidth().height(4.dp).padding(end = 8.dp),
                color = colors.primary,
                trackColor = colors.surfaceContainerHighest,
                gapSize = 0.dp,
                drawStopIndicator = {},
            )
            Spacer(Modifier.height(8.dp))
        }
    }
}

/** A pin: cover, name, the facts, the state icon, and the remove button. A pin with files that wait shows a progress bar. */
@Composable
private fun PinListRow(
    row: PinRow,
    downloads: DownloadsView?,
    selected: Boolean,
    onOpen: () -> Unit,
    onLongClick: () -> Unit,
    onRemove: () -> Unit,
) {
    val mark = pinMark(row, downloads)
    val removeLabel = stringResource(R.string.downloads_remove)
    Column(
        modifier = Modifier.semantics { customActions = listOf(CustomAccessibilityAction(removeLabel) { onRemove(); true }) },
    ) {
        ListRow(
            title = row.name,
            subtitle = pinFacts(row),
            selected = selected,
            onClick = onOpen,
            onLongClick = onLongClick,
            modifier = Modifier.heightIn(min = 72.dp).testTag(DownloadsTags.row(row.kind, row.id)),
            leading = { CoverImage(coverArtId = row.coverArtId, width = 48.dp, modifier = Modifier.size(48.dp)) },
            trailing = {
                if (mark != null) OfflineStateIcon(mark, modifier = Modifier.padding(horizontal = 8.dp))
                IconButton(onClick = onRemove, shapes = IconButtonDefaults.shapes(), modifier = Modifier.testTag(DownloadsTags.remove(row.kind, row.id))) {
                    Icon(painterResource(R.drawable.ic_remove), contentDescription = removeLabel)
                }
            },
        )
        if (row.pendingCount > 0) {
            LinearProgressIndicator(
                progress = { row.fraction() },
                modifier = Modifier.fillMaxWidth().padding(horizontal = ScreenMargin).height(4.dp),
                color = MaterialTheme.colorScheme.primary,
                trackColor = MaterialTheme.colorScheme.surfaceContainerHighest,
                gapSize = 0.dp,
                drawStopIndicator = {},
            )
        }
    }
}

/** The second line of a pin row: the kind, the songs, and the size, joined with " · ". The parts that apply come after them. */
@Composable
private fun pinFacts(row: PinRow): String {
    val context = LocalContext.current
    val kind = stringResource(
        when (row.kind) {
            PinKindView.ALBUM -> R.string.downloads_kind_album
            PinKindView.PLAYLIST -> R.string.downloads_kind_playlist
            PinKindView.SONG -> R.string.downloads_kind_song
        },
    )
    val songs = when {
        row.kind == PinKindView.SONG -> null
        row.playableCount < row.songCount -> stringResource(R.string.downloads_partial, row.playableCount, row.songCount)
        else -> pluralStringResource(R.plurals.count_songs, row.songCount, row.songCount)
    }
    return listOfNotNull(
        kind,
        songs,
        Formatter.formatShortFileSize(context, row.bytes).takeIf { row.bytes > 0 },
        pluralStringResource(R.plurals.downloads_row_failed, row.failedCount, row.failedCount).takeIf { row.failedCount > 0 },
        pluralStringResource(R.plurals.downloads_row_missing, row.missingCount, row.missingCount).takeIf { row.missingCount > 0 },
    ).joinToString(" · ")
}

@Composable
private fun Footer(downloads: DownloadsView?, freeBytes: Long?) {
    val context = LocalContext.current
    val used = Formatter.formatShortFileSize(context, downloads?.readyBytes ?: 0)
    val text = if (freeBytes == null) {
        stringResource(R.string.downloads_footer_no_free, used)
    } else {
        stringResource(R.string.downloads_footer, used, Formatter.formatShortFileSize(context, freeBytes))
    }
    Text(
        text = text,
        style = MaterialTheme.typography.bodyMedium,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier.padding(horizontal = ScreenMargin, vertical = 16.dp).testTag(DownloadsTags.Footer),
    )
}
