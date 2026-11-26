// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay.ui.player

import local.arae.araeplay.ui.common.PressShapes
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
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
import kotlinx.coroutines.launch
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.animation.core.Animatable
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
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlin.math.roundToInt
import local.arae.araeplay.R
import local.arae.araeplay.core.QueueRow
import local.arae.araeplay.data.CoreSession
import local.arae.araeplay.ui.common.ListMessage
import local.arae.araeplay.ui.common.PressFeedback
import local.arae.araeplay.ui.common.PressSurface
import local.arae.araeplay.ui.common.RowPressedRadius
import local.arae.araeplay.ui.common.RowRadius
import local.arae.araeplay.ui.common.pressedKeyColor
import local.arae.araeplay.ui.common.rememberDragPress
import local.arae.araeplay.ui.common.rememberPressSource
import local.arae.araeplay.ui.common.RowCover
import local.arae.araeplay.ui.common.ScreenMargin
import local.arae.araeplay.ui.common.bottomListPadding
import local.arae.araeplay.ui.common.countText
import local.arae.araeplay.ui.common.formatDuration

object QueueTags {
    const val List = "queue-list"
    const val Clear = "queue-clear"
}

private val UpNextRowHeight = 72.dp

/** The Queue screen (ANDROID_DESIGN.md, section 7.7): the song that plays now, and the songs that follow. */
@Composable
fun QueueScreen(core: CoreSession) {
    val queue by core.queue.collectAsStateWithLifecycle()
    val player by core.player.collectAsStateWithLifecycle()
    val upNextIds by core.upNext.collectAsStateWithLifecycle()
    val currentId = player?.currentEntryId ?: 0uL
    val current = queue.firstOrNull { it.entryId == currentId }
    val upNext = remember(queue, upNextIds, currentId) { orderedUpNext(queue, upNextIds, currentId) }
    var saving by remember { mutableStateOf(false) }
    val colors = MaterialTheme.colorScheme
    val motion = MaterialTheme.motionScheme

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
                TextButton(onClick = { core.library.queueClear() }, shapes = ButtonDefaults.shapes(), modifier = Modifier.testTag(QueueTags.Clear)) {
                    Text(stringResource(R.string.queue_clear))
                }
            }
        }
        if (current == null && queue.isEmpty()) {
            item(key = "empty") { ListMessage(stringResource(R.string.queue_empty)) }
            return@LazyColumn
        }
        item(key = "subtitle") {
            Text(
                text = stringResource(R.string.queue_songs_left, countText(R.plurals.count_songs, upNext.size)),
                style = MaterialTheme.typography.bodyLarge,
                color = colors.onSurfaceVariant,
                modifier = Modifier.padding(horizontal = ScreenMargin, vertical = 8.dp),
            )
        }
        item(key = "actions") {
            val shuffleLabel = stringResource(R.string.action_shuffle)
            val saveLabel = stringResource(R.string.queue_save)
            val shuffleSource = remember { MutableInteractionSource() }
            val saveSource = remember { MutableInteractionSource() }
            ButtonGroup(
                overflowIndicator = {},
                modifier = Modifier.padding(horizontal = ScreenMargin, vertical = 8.dp),
            ) {
                customItem(
                    buttonGroupContent = {
                        FilledTonalButton(
                            onClick = { core.library.setShuffle(!(player?.shuffle ?: false)) },
                            shapes = ButtonDefaults.shapes(),
                            modifier = Modifier.animateWidth(shuffleSource),
                            interactionSource = shuffleSource,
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
                            onClick = { saving = true },
                            shapes = ButtonDefaults.shapes(),
                            modifier = Modifier.animateWidth(saveSource),
                            interactionSource = saveSource,
                        ) {
                            Icon(painterResource(R.drawable.ic_playlist_play), contentDescription = null)
                            Spacer(Modifier.width(8.dp))
                            Text(saveLabel)
                        }
                    },
                    menuContent = {},
                )
            }
        }
        if (current != null) {
            item(key = "now-title") { SectionTitle(stringResource(R.string.queue_now_playing)) }
            item(key = "now") { NowPlayingRow(current) }
        }
        if (upNext.isNotEmpty()) {
            item(key = "next-title") { SectionTitle(stringResource(R.string.queue_up_next)) }
            itemsIndexed(upNext, key = { _, row -> row.entryId.toLong() }) { index, row ->
                UpNextRow(
                    modifier = Modifier.animateItem(
                        fadeInSpec = motion.defaultEffectsSpec(),
                        placementSpec = motion.defaultSpatialSpec(),
                        fadeOutSpec = motion.fastEffectsSpec(),
                    ),
                    row = row,
                    index = index,
                    count = upNext.size,
                    onPlay = {
                        val at = queue.indexOfFirst { it.entryId == row.entryId }
                        if (at >= 0) core.library.playIndex(at.toUInt())
                    },
                    onRemove = { core.library.queueRemove(listOf(row.entryId)) },
                    onDropped = { rows ->
                        val target = upNext.getOrNull((index + rows).coerceIn(0, upNext.lastIndex)) ?: return@UpNextRow
                        val to = queue.indexOfFirst { it.entryId == target.entryId }
                        if (to >= 0 && target.entryId != row.entryId) core.library.queueMove(row.entryId, to.toUInt())
                    },
                )
            }
        }
    }
    if (saving) {
        NameDialog(
            onCancel = { saving = false },
            onCreate = { name ->
                core.library.playlistCreateFromQueue(name)
                saving = false
            },
        )
    }
}

/** The songs after the current song, in the order in which they play. */
private fun orderedUpNext(queue: List<QueueRow>, ids: List<ULong>, currentId: ULong): List<QueueRow> {
    val byId = queue.associateBy { it.entryId }
    val ordered = ids.mapNotNull { byId[it] }
    if (ordered.isNotEmpty() || ids.isNotEmpty()) return ordered
    val at = queue.indexOfFirst { it.entryId == currentId }
    return if (at >= 0) queue.drop(at + 1) else queue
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
    onPlay: () -> Unit,
    onRemove: () -> Unit,
    onDropped: (Int) -> Unit,
    modifier: Modifier = Modifier,
) {
    val colors = MaterialTheme.colorScheme
    val moveUp = stringResource(R.string.action_move_up)
    val moveDown = stringResource(R.string.action_move_down)
    // The finger moves the row ([drag]). After the drop the row settles with a spring ([settle]). The placement of the list moves the
    // row to its new place at the same time, so [settle] starts at the distance that the finger moved.
    var drag by remember { mutableFloatStateOf(0f) }
    val settle = remember { Animatable(0f) }
    val scope = rememberCoroutineScope()
    val settleSpec = MaterialTheme.motionScheme.defaultSpatialSpec<Float>()
    val dropped by rememberUpdatedState(onDropped)
    val handleSource = rememberPressSource()
    val handlePress = rememberDragPress(handleSource)
    PressSurface(
        onClick = onPlay,
        modifier = modifier
            .fillMaxWidth()
            .height(UpNextRowHeight)
            .graphicsLayer { translationY = drag + settle.value }
            .semantics {
                // The drag handle needs a touch gesture. A screen reader moves the song with these actions.
                customActions = buildList {
                    if (index > 0) add(CustomAccessibilityAction(moveUp) { dropped(-1); true })
                    if (index < count - 1) add(CustomAccessibilityAction(moveDown) { dropped(1); true })
                }
            },
        shapes = PressShapes(RowRadius, RowPressedRadius),
        contentAlignment = Alignment.CenterStart,
    ) {
        Row(
            modifier = Modifier.fillMaxSize().padding(start = 8.dp, end = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            PressFeedback(
                interactionSource = handleSource,
                shapes = PressShapes(HandleRadius, HandlePressedRadius),
                modifier = Modifier
                    .size(48.dp)
                    .pointerInput(row.entryId) {
                        detectDragGestures(
                            onDragStart = { handlePress.start(it) },
                            onDragEnd = {
                                handlePress.end()
                                val rows = (drag / UpNextRowHeight.toPx()).roundToInt()
                                scope.launch {
                                    settle.snapTo(drag)
                                    drag = 0f
                                    settle.animateTo(0f, settleSpec)
                                }
                                if (rows != 0) dropped(rows)
                            },
                            onDragCancel = {
                                handlePress.cancel()
                                scope.launch {
                                    settle.snapTo(drag)
                                    drag = 0f
                                    settle.animateTo(0f, settleSpec)
                                }
                            },
                            onDrag = { change, amount ->
                                change.consume()
                                drag += amount.y
                            },
                        )
                    },
                color = colors.onSurface.copy(alpha = 0f),
                pressedColor = pressedKeyColor(colors.onSurface),
            ) {
                Icon(
                    painterResource(R.drawable.ic_drag_handle),
                    contentDescription = stringResource(R.string.queue_reorder),
                    tint = colors.onSurfaceVariant,
                )
            }
            RowCover(row.song.coverArtId)
            Spacer(Modifier.width(16.dp))
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = row.song.title,
                    style = MaterialTheme.typography.bodyLarge,
                    color = colors.onSurface,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    text = row.song.artistName,
                    style = MaterialTheme.typography.bodyMedium,
                    color = colors.onSurfaceVariant,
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
            IconButton(onClick = onRemove, shapes = IconButtonDefaults.shapes()) {
                Icon(
                    painterResource(R.drawable.ic_close),
                    contentDescription = stringResource(R.string.queue_remove),
                    tint = colors.onSurfaceVariant,
                )
            }
        }
    }
}

private val HandleRadius = 24.dp
private val HandlePressedRadius = 14.dp
