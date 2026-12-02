// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.player

import local.arae.flutterplay.ui.common.PressShapes
import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ButtonGroup
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import kotlinx.coroutines.delay
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import java.util.Locale
import local.arae.flutterplay.FlutterplayApplication
import local.arae.flutterplay.R
import local.arae.flutterplay.core.QueueRow
import local.arae.flutterplay.core.ShareCodeException
import local.arae.flutterplay.core.encodeQueueCode
import local.arae.flutterplay.data.CoreSession
import local.arae.flutterplay.ui.common.AppMenu
import local.arae.flutterplay.ui.common.DIMMED_ALPHA
import local.arae.flutterplay.ui.common.DragHandle
import local.arae.flutterplay.ui.common.ListMessage
import local.arae.flutterplay.ui.common.LocalSettings
import local.arae.flutterplay.ui.common.MenuEntry
import local.arae.flutterplay.ui.common.PressSurface
import local.arae.flutterplay.ui.common.RowPressedRadius
import local.arae.flutterplay.ui.common.RowRadius
import local.arae.flutterplay.ui.common.RowCover
import local.arae.flutterplay.ui.common.ScreenMargin
import local.arae.flutterplay.ui.common.ShareCodeDialog
import local.arae.flutterplay.ui.common.ShareImportDialog
import local.arae.flutterplay.ui.common.bottomListPadding
import local.arae.flutterplay.ui.common.countText
import local.arae.flutterplay.ui.common.draggedRow
import local.arae.flutterplay.ui.common.formatDuration
import local.arae.flutterplay.ui.common.moveActions
import local.arae.flutterplay.ui.common.rememberRowDrag
import local.arae.flutterplay.ui.common.targetRow
import local.arae.flutterplay.ui.group.GroupReconnectBanner
import local.arae.flutterplay.ui.group.label
import androidx.compose.foundation.clickable
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalResources
import local.arae.flutterplay.core.MarkKind
import local.arae.flutterplay.core.PinKindView
import local.arae.flutterplay.ui.common.SelectionBackHandler
import local.arae.flutterplay.ui.common.SelectionBar
import local.arae.flutterplay.ui.common.SelectionCheckBadge
import local.arae.flutterplay.ui.common.allIdsPinned
import local.arae.flutterplay.ui.common.allItemsStarred
import local.arae.flutterplay.ui.common.batchFavourite
import local.arae.flutterplay.ui.common.batchPin
import local.arae.flutterplay.ui.common.rememberSelectionState

object QueueTags {
    const val List = "queue-list"
    const val Clear = "queue-clear"
    const val Menu = "queue-menu"
}

private val UpNextRowHeight = 72.dp

/** The Queue screen (ANDROID_DESIGN.md, section 7.7): the song that plays now, and the songs that follow. */
@Composable
fun QueueScreen(core: CoreSession, onOpenGroup: () -> Unit = {}) {
    val queue by core.queue.collectAsStateWithLifecycle()
    val player by rememberStablePlayer(core)
    val upNextIds by core.upNext.collectAsStateWithLifecycle()
    val playingFrom by core.playingFrom.collectAsStateWithLifecycle()
    val groupState by core.group.collectAsStateWithLifecycle()
    val inGroup = groupState?.inGroup == true
    val canControl = !inGroup || (groupState?.canControl == true)
    val hostControlsText = stringResource(R.string.group_refused_not_allowed)
    val resources = LocalResources.current
    val showClockTimes = LocalSettings.current.queueClockTimes
    val app = LocalContext.current.applicationContext as FlutterplayApplication
    val modes = player
    val currentId = player?.currentEntryId ?: 0uL
    val current = queue.firstOrNull { it.entryId == currentId }
    val shuffle = player?.shuffle == true
    val upNext = remember(queue, upNextIds, currentId, shuffle) { upNextRows(queue, upNextIds, currentId, shuffle) }
    val startTimes by produceState<List<Long>>(emptyList(), showClockTimes, upNext, current) {
        if (!showClockTimes) {
            value = emptyList()
            return@produceState
        }
        val durations = upNext.map { it.song.durationMs }
        while (true) {
            val pos = core.player.value?.positionMs ?: 0L
            val remainingMs = if (current != null) (current.song.durationMs - pos).coerceAtLeast(0L) else 0L
            value = computeQueueStartTimes(
                nowMs = System.currentTimeMillis(),
                remainingMs = remainingMs,
                durationsMs = durations,
            )
            delay(CLOCK_REFRESH_MS)
        }
    }
    var saving by remember { mutableStateOf(false) }
    var savingSelection by remember { mutableStateOf(false) }
    var modesOpen by remember { mutableStateOf(false) }
    var menuOpen by remember { mutableStateOf(false) }
    var sharingCode by remember { mutableStateOf<String?>(null) }
    var importing by remember { mutableStateOf(false) }
    val colors = MaterialTheme.colorScheme
    val motion = MaterialTheme.motionScheme
    val actions = LocalPlaybackActions.current
    val pinMap by core.pinMap.collectAsStateWithLifecycle()
    val selection = rememberSelectionState<ULong>()
    SelectionBackHandler(selection)
    val selectedRows = remember(upNext, selection.selected) { upNext.filter { it.entryId in selection.selected } }
    val selectedSongs = remember(selectedRows) { selectedRows.map { it.song } }
    val selectedSongIds = remember(selectedSongs) { selectedSongs.map { it.id } }
    val pinnedSongIds = remember(pinMap) { pinMap.keys.filter { it.first == PinKindView.SONG }.map { it.second }.toSet() }

    Box(modifier = Modifier.fillMaxSize()) {
    LazyColumn(
        contentPadding = bottomListPadding(),
        modifier = Modifier.fillMaxSize().testTag(QueueTags.List),
    ) {
        item(key = "title") {
            Row(
                modifier = Modifier.fillMaxWidth().statusBarsPadding().padding(start = ScreenMargin, end = 12.dp, top = 16.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = stringResource(R.string.tab_queue),
                    style = MaterialTheme.typography.headlineMedium,
                    color = colors.onSurface,
                    modifier = Modifier.weight(1f),
                )
                IconButton(onClick = onOpenGroup, shapes = IconButtonDefaults.shapes()) {
                    Icon(
                        painterResource(R.drawable.ic_group),
                        contentDescription = stringResource(R.string.group_title),
                    )
                }
                TextButton(
                    onClick = {
                        if (!canControl) {
                            core.postMessage(hostControlsText)
                        } else if (inGroup) {
                            core.groupClear()
                        } else {
                            core.library.queueClear()
                        }
                    },
                    shapes = ButtonDefaults.shapes(),
                    modifier = Modifier.testTag(QueueTags.Clear).alpha(if (canControl) 1f else DIMMED_ALPHA),
                ) {
                    Text(stringResource(R.string.queue_clear))
                }
                Box {
                    IconButton(onClick = { menuOpen = true }, shapes = IconButtonDefaults.shapes(), modifier = Modifier.testTag(QueueTags.Menu)) {
                        Icon(painterResource(R.drawable.ic_more_vert), contentDescription = stringResource(R.string.action_more_options))
                    }
                    AppMenu(
                        expanded = menuOpen,
                        onDismiss = { menuOpen = false },
                        entries = buildList {
                            add(
                                MenuEntry(
                                    text = stringResource(R.string.queue_show_clock_times),
                                    selected = showClockTimes,
                                    icon = { Icon(painterResource(R.drawable.ic_check), contentDescription = null) },
                                    onClick = { app.settings.update { it.copy(queueClockTimes = !showClockTimes) } },
                                ),
                            )
                            if (queue.isNotEmpty()) {
                                add(
                                    MenuEntry(
                                        stringResource(R.string.share_queue),
                                        onClick = {
                                            val encoded = runCatching { encodeQueueCode(queue.map { it.song.id }) }.getOrNull()
                                            if (encoded != null) sharingCode = encoded
                                        },
                                    ),
                                )
                            }
                            add(MenuEntry(stringResource(R.string.share_import_queue_or_file), onClick = { importing = true }))
                        },
                    )
                }
            }
        }
        if (inGroup && groupState?.reconnecting == true) {
            item(key = "group-reconnect") {
                GroupReconnectBanner(visible = true)
            }
        }
        if (current == null && queue.isEmpty()) {
            val activeGroup = groupState
            if (inGroup && activeGroup != null) {
                item(key = "empty-group-banner") {
                    Text(
                        text = stringResource(
                            R.string.group_queue_banner,
                            activeGroup.groupName,
                            activeGroup.mode.label(resources),
                        ),
                        style = MaterialTheme.typography.bodyMedium,
                        color = colors.primary,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier
                            .fillMaxWidth()
                            .clickable(onClick = onOpenGroup)
                            .padding(horizontal = ScreenMargin, vertical = 8.dp),
                    )
                }
            }
            item(key = "empty") { ListMessage(stringResource(R.string.queue_empty)) }
            if (!inGroup) {
                item(key = "empty-group-action") {
                    Box(
                        modifier = Modifier.fillMaxWidth().padding(top = 8.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        FilledTonalButton(
                            onClick = onOpenGroup,
                            shapes = ButtonDefaults.shapes(),
                        ) {
                            Icon(painterResource(R.drawable.ic_group), contentDescription = null)
                            Spacer(Modifier.width(8.dp))
                            Text(stringResource(R.string.group_title))
                        }
                    }
                }
            }
            return@LazyColumn
        }
        item(key = "subtitle") {
            Column(modifier = Modifier.padding(horizontal = ScreenMargin, vertical = 8.dp)) {
                val activeGroup = groupState
                if (inGroup && activeGroup != null) {
                    Text(
                        text = stringResource(
                            R.string.group_queue_banner,
                            activeGroup.groupName,
                            activeGroup.mode.label(resources),
                        ),
                        style = MaterialTheme.typography.bodyMedium,
                        color = colors.primary,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier
                            .fillMaxWidth()
                            .clickable(onClick = onOpenGroup)
                            .padding(vertical = 4.dp),
                    )
                } else {
                    playingFrom?.let { source ->
                        Text(
                            text = stringResource(R.string.queue_playing_from, source),
                            style = MaterialTheme.typography.bodyMedium,
                            color = colors.primary,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
                Text(
                    text = stringResource(R.string.queue_songs_left, countText(R.plurals.count_songs, upNext.size)),
                    style = MaterialTheme.typography.bodyLarge,
                    color = colors.onSurfaceVariant,
                )
            }
        }
        item(key = "actions") {
            val shuffleLabel = stringResource(R.string.action_shuffle)
            val saveLabel = stringResource(R.string.queue_save)
            val modesLabel = stringResource(R.string.mode_queue_button)
            val groupLabel = stringResource(R.string.group_title)
            ButtonGroup(
                expandedRatio = 0f,
                overflowIndicator = {},
                modifier = Modifier.padding(horizontal = ScreenMargin, vertical = 8.dp),
            ) {
                customItem(
                    buttonGroupContent = {
                        FilledTonalButton(
                            onClick = {
                                if (!canControl) {
                                    core.postMessage(hostControlsText)
                                } else {
                                    core.library.setShuffle(!shuffle)
                                }
                            },
                            shapes = ButtonDefaults.shapes(),
                            modifier = Modifier.alpha(if (canControl) 1f else DIMMED_ALPHA),
                            // The button shows the mode: the primary colour means that the shuffle is on.
                            colors = if (shuffle) {
                                ButtonDefaults.buttonColors()
                            } else {
                                ButtonDefaults.filledTonalButtonColors()
                            },
                        ) {
                            Icon(painterResource(R.drawable.ic_shuffle), contentDescription = null)
                            Spacer(Modifier.width(8.dp))
                            Text(shuffleLabel)
                        }
                    },
                    menuContent = {},
                )
                customItem(
                    buttonGroupContent = {
                        FilledTonalButton(
                            onClick = { modesOpen = true },
                            shapes = ButtonDefaults.shapes(),
                            modifier = Modifier.testTag(PlayModeTags.QueueButton),
                        ) {
                            Icon(painterResource(R.drawable.ic_tune), contentDescription = null)
                            Spacer(Modifier.width(8.dp))
                            Text(modesLabel)
                        }
                    },
                    menuContent = {},
                )
                customItem(
                    buttonGroupContent = {
                        FilledTonalButton(
                            onClick = { saving = true },
                            shapes = ButtonDefaults.shapes(),
                        ) {
                            Icon(painterResource(R.drawable.ic_playlist_play), contentDescription = null)
                            Spacer(Modifier.width(8.dp))
                            Text(saveLabel)
                        }
                    },
                    menuContent = {},
                )
                if (!inGroup) {
                    customItem(
                        buttonGroupContent = {
                            FilledTonalButton(
                                onClick = onOpenGroup,
                                shapes = ButtonDefaults.shapes(),
                            ) {
                                Icon(painterResource(R.drawable.ic_group), contentDescription = null)
                                Spacer(Modifier.width(8.dp))
                                Text(groupLabel)
                            }
                        },
                        menuContent = {},
                    )
                }
            }
        }
        if (modes != null && modes.hasModeChip()) {
            item(key = "mode-chips") {
                Row(
                    modifier = Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = ScreenMargin, vertical = 8.dp),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    PlayModeChips(core, modes)
                }
            }
        }
        if (current != null) {
            item(key = "now-title") { SectionTitle(stringResource(R.string.queue_now_playing)) }
            item(key = "now") { NowPlayingRow(current) }
        }
        if (upNext.isNotEmpty()) {
            item(key = "next-title") { SectionTitle(stringResource(R.string.queue_up_next)) }
            itemsIndexed(upNext, key = { _, row -> row.entryId.toLong() }) { index, row ->
                val addedBy = if (inGroup) {
                    groupState?.queue?.firstOrNull { it.itemId == row.entryId }?.addedBy?.takeIf { it.isNotBlank() }
                } else {
                    null
                }
                UpNextRow(
                    modifier = Modifier.animateItem(
                        fadeInSpec = motion.defaultEffectsSpec(),
                        placementSpec = motion.defaultSpatialSpec(),
                        fadeOutSpec = motion.fastEffectsSpec(),
                    ),
                    row = row,
                    index = index,
                    count = upNext.size,
                    clockTime = startTimes.getOrNull(index)?.let { formatClockTime(it) },
                    addedBy = addedBy,
                    canControl = canControl,
                    selected = selection.isSelected(row.entryId),
                    onPlay = selection.onClick(row.entryId) {
                        if (!canControl) {
                            core.postMessage(hostControlsText)
                        } else if (inGroup) {
                            core.groupPlayItem(row.entryId)
                        } else {
                            val at = queue.indexOfFirst { it.entryId == row.entryId }
                            if (at >= 0) core.library.playIndex(at.toUInt())
                        }
                    },
                    onLongClick = selection.onLongClick(row.entryId),
                    onRemove = {
                        if (!canControl) {
                            core.postMessage(hostControlsText)
                        } else if (inGroup) {
                            core.groupRemove(row.entryId)
                        } else {
                            core.library.queueRemove(listOf(row.entryId))
                        }
                    },
                    onDropped = { rows ->
                        if (!canControl) {
                            core.postMessage(hostControlsText)
                            return@UpNextRow
                        }
                        val targetIdx = targetRow(index, rows, upNext.size)
                        val target = upNext.getOrNull(targetIdx) ?: return@UpNextRow
                        if (target.entryId == row.entryId) return@UpNextRow
                        if (inGroup) {
                            val afterItemId = if (rows < 0) {
                                upNext.getOrNull(targetIdx - 1)?.entryId ?: currentId
                            } else {
                                target.entryId
                            }
                            core.groupMove(row.entryId, afterItemId)
                        } else {
                            val to = queue.indexOfFirst { it.entryId == target.entryId }
                            if (to >= 0) core.library.queueMove(row.entryId, to.toUInt())
                        }
                    },
                )
            }
        }
    }
    if (selection.active) {
        SelectionBar(
            count = selection.count,
            onClear = selection::clear,
            onSelectAll = { selection.selectAll(upNext.map { it.entryId }) },
            onPlayNext = {
                actions.playNext(selectedSongIds)
                selection.clear()
            },
            onAddToPlaylist = {
                actions.pickPlaylist(selectedSongIds)
                selection.clear()
            },
            onSaveAsPlaylist = { savingSelection = true },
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
            removeLabel = stringResource(R.string.queue_remove),
            removeEnabled = canControl,
            onRemove = {
                if (!canControl) {
                    core.postMessage(hostControlsText)
                } else {
                    if (inGroup) {
                        selectedRows.forEach { core.groupRemove(it.entryId) }
                    } else {
                        core.library.queueRemove(selectedRows.map { it.entryId })
                    }
                    selection.clear()
                }
            },
            modifier = Modifier.align(Alignment.TopCenter),
        )
    }
    }
    if (modesOpen && modes != null) PlayModesSheet(core, modes, onDismiss = { modesOpen = false })
    if (savingSelection) {
        NameDialog(
            title = stringResource(R.string.picker_new),
            confirmLabel = stringResource(R.string.action_create),
            onCancel = { savingSelection = false },
            onConfirm = { name ->
                core.library.playlistCreate(name, selectedSongIds)
                savingSelection = false
                selection.clear()
            },
        )
    }
    if (saving) {
        NameDialog(
            title = stringResource(R.string.picker_new),
            confirmLabel = stringResource(R.string.action_create),
            onCancel = { saving = false },
            onConfirm = { name ->
                core.library.playlistCreateFromQueue(name)
                saving = false
            },
        )
    }
    sharingCode?.let { code ->
        ShareCodeDialog(
            title = stringResource(R.string.share_queue_title),
            code = code,
            defaultFileName = "flutterplay-queue.txt",
            onDismiss = { sharingCode = null },
        )
    }
    if (importing) {
        ShareImportDialog(
            core = core,
            title = stringResource(R.string.share_import_title),
            onDismiss = { importing = false },
        )
    }
}

@Composable
private fun SectionTitle(text: String) {
    Text(
        text = text,
        style = MaterialTheme.typography.titleLarge,
        color = MaterialTheme.colorScheme.onSurface,
        modifier = Modifier.padding(start = ScreenMargin, end = ScreenMargin, top = 16.dp, bottom = 8.dp),
    )
}

@Composable
private fun NowPlayingRow(row: QueueRow) {
    val colors = MaterialTheme.colorScheme
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 12.dp)
            .clip28()
            .background(colors.primaryContainer)
            .padding(horizontal = 24.dp, vertical = 16.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(painterResource(R.drawable.ic_equalizer), contentDescription = null, tint = colors.onPrimaryContainer)
        Spacer(Modifier.width(24.dp))
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = row.song.title,
                style = MaterialTheme.typography.bodyLarge,
                color = colors.onPrimaryContainer,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                text = row.song.artistName,
                style = MaterialTheme.typography.bodyMedium,
                color = colors.onPrimaryContainer,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        Text(
            text = formatDuration(row.song.durationMs),
            style = MaterialTheme.typography.bodyMedium,
            color = colors.onPrimaryContainer,
        )
    }
}

private fun Modifier.clip28(): Modifier = this.then(Modifier.clip(RoundedCornerShape(28.dp)))

/** A song of "Up next": the handle, the cover, the text, the length, and the remove button. [onDropped] gets the rows that the handle moved. */
@Composable
private fun UpNextRow(
    row: QueueRow,
    index: Int,
    count: Int,
    clockTime: String?,
    addedBy: String?,
    canControl: Boolean,
    selected: Boolean,
    onPlay: () -> Unit,
    onLongClick: () -> Unit,
    onRemove: () -> Unit,
    onDropped: (Int) -> Unit,
    modifier: Modifier = Modifier,
) {
    val colors = MaterialTheme.colorScheme
    // The list moves the row to its new place with `animateItem`, so the row settles from the place of the finger.
    val drag = rememberRowDrag(UpNextRowHeight, settles = true, onDropped = onDropped)
    PressSurface(
        onClick = onPlay,
        onLongClick = onLongClick,
        color = if (selected) colors.secondaryContainer else Color.Unspecified,
        modifier = modifier
            .fillMaxWidth()
            .height(UpNextRowHeight)
            .then(if (canControl) Modifier.draggedRow(drag).moveActions(index, count, onDropped) else Modifier),
        shapes = PressShapes(RowRadius, RowPressedRadius),
        contentAlignment = Alignment.CenterStart,
    ) {
        Row(
            modifier = Modifier.fillMaxSize().padding(start = 8.dp, end = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(modifier = Modifier.alpha(if (canControl) 1f else DIMMED_ALPHA)) {
                DragHandle(drag, key = row.entryId)
            }
            Box {
                RowCover(row.song.coverArtId)
                if (selected) {
                    SelectionCheckBadge(modifier = Modifier.align(Alignment.BottomEnd))
                }
            }
            Spacer(Modifier.width(16.dp))
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = row.song.title,
                    style = MaterialTheme.typography.bodyLarge,
                    color = if (selected) colors.onSecondaryContainer else colors.onSurface,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                val addedByText = addedBy?.let { stringResource(R.string.group_queue_added_by, it) }
                Text(
                    text = listOfNotNull(clockTime, row.song.artistName.ifEmpty { null }, addedByText).joinToString(" · "),
                    style = MaterialTheme.typography.bodyMedium,
                    color = if (selected) colors.onSecondaryContainer else colors.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            Text(
                text = formatDuration(row.song.durationMs),
                style = MaterialTheme.typography.bodyMedium,
                color = colors.onSurfaceVariant,
                modifier = Modifier.padding(horizontal = 8.dp),
            )
            IconButton(
                onClick = onRemove,
                shapes = IconButtonDefaults.shapes(),
                modifier = Modifier.alpha(if (canControl) 1f else DIMMED_ALPHA),
            ) {
                Icon(
                    painterResource(R.drawable.ic_close),
                    contentDescription = stringResource(R.string.queue_remove),
                    tint = colors.onSurfaceVariant,
                )
            }
        }
    }
}

private const val CLOCK_REFRESH_MS = 15_000L

/** Compute estimated epoch millisecond start times for each upcoming queue item. */
internal fun computeQueueStartTimes(nowMs: Long, remainingMs: Long, durationsMs: List<Long>): List<Long> {
    var cursor = nowMs + remainingMs.coerceAtLeast(0L)
    return durationsMs.map { duration ->
        val start = cursor
        cursor += duration.coerceAtLeast(0L)
        start
    }
}

private fun formatClockTime(
    epochMs: Long,
    zone: ZoneId = ZoneId.systemDefault(),
    locale: Locale = Locale.getDefault(),
): String = Instant.ofEpochMilli(epochMs)
    .atZone(zone)
    .toLocalTime()
    .format(DateTimeFormatter.ofLocalizedTime(FormatStyle.SHORT).withLocale(locale))
