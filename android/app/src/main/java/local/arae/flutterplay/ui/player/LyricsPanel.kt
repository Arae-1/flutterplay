// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.player

import android.os.SystemClock
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import local.arae.flutterplay.R
import local.arae.flutterplay.core.LyricWordView
import local.arae.flutterplay.core.SongRow
import local.arae.flutterplay.data.CoreSession
import local.arae.flutterplay.ui.common.ListLoading
import local.arae.flutterplay.ui.common.ListMessage
import local.arae.flutterplay.ui.common.LocalReducedMotion
import local.arae.flutterplay.ui.common.PressShapes
import local.arae.flutterplay.ui.common.PressSurface

/** The test tags of the lyrics view. */
object LyricsTags {
    const val Panel = "lyrics-panel"
    const val List = "lyrics-list"
    const val Follow = "lyrics-follow"
    const val Current = "lyrics-current"
    const val Retry = "lyrics-retry"
    const val None = "lyrics-none"
    fun line(index: Int) = "lyrics-line-$index"
}

private val PanelRadius = 20.dp
private val LineRadius = 16.dp
private val LinePressedRadius = 12.dp
private val SideMargin = 20.dp

/** The space of an empty line (a break between two parts of the song). */
private val BreakHeight = 24.dp

/** The line that follows the song sits this share of the view below its top edge. */
private const val FOLLOW_SHARE = 3

/**
 * The lyrics of the song that plays, in the place of the cover (ANDROID_DESIGN.md, section 7.8.1). The core finds the lyrics.
 * Synced lyrics highlight the current line and follow it. A tap on a line seeks to its start. Plain lyrics scroll by hand.
 */
@Composable
fun LyricsPanel(core: CoreSession, song: SongRow, position: State<Long>, modifier: Modifier = Modifier) {
    var attempt by remember { mutableIntStateOf(0) }
    val state by produceState<LyricsState>(LyricsState.Loading, song.id, attempt) {
        value = LyricsState.Loading
        // The core call runs on the IO dispatcher: UniFFI polls the future from the thread that awaits it.
        value = withContext(Dispatchers.IO) { core.library.lyrics(song) }.toState()
    }
    Surface(
        modifier = modifier.fillMaxWidth().padding(horizontal = SideMargin, vertical = 8.dp).testTag(LyricsTags.Panel),
        shape = RoundedCornerShape(PanelRadius),
        color = MaterialTheme.colorScheme.surfaceContainerLow,
    ) {
        when (val shown = state) {
            LyricsState.Loading -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { ListLoading() }
            LyricsState.None -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                ListMessage(text = stringResource(R.string.lyrics_none), modifier = Modifier.testTag(LyricsTags.None))
            }
            LyricsState.Failed -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                ListMessage(
                    text = stringResource(R.string.lyrics_failed),
                    actionLabel = stringResource(R.string.action_retry),
                    onAction = { attempt++ },
                    modifier = Modifier.testTag(LyricsTags.Retry),
                )
            }
            is LyricsState.Found -> {
                val livePosition = rememberSyncedPositionMs(core, position, active = shown.synced)
                LyricsList(shown, livePosition, onSeek = core::seek)
            }
        }
    }
}

@Composable
private fun LyricsList(found: LyricsState.Found, position: State<Long>, onSeek: (Long) -> Unit) {
    val listState = rememberLazyListState()
    // The view follows the current line until the user scrolls by hand. The button brings it back.
    var follow by remember(found) { mutableStateOf(true) }
    val current by remember(found) { derivedStateOf { if (found.synced) currentLineIndex(found.lines, position.value) else null } }
    val handScroll = remember {
        object : NestedScrollConnection {
            override fun onPreScroll(available: Offset, source: NestedScrollSource): Offset {
                if (source == NestedScrollSource.UserInput) follow = false
                return Offset.Zero
            }
        }
    }
    LaunchedEffect(current, follow) {
        val index = current ?: return@LaunchedEffect
        if (follow) listState.animateScrollToItem(index, -(listState.layoutInfo.viewportSize.height / FOLLOW_SHARE))
    }

    val reducedMotion = LocalReducedMotion.current
    val glideOffset = remember { Animatable(0f) }
    val glideHeight = remember { Animatable(0f) }
    val lastActive = remember(found) { HighlightMemory() }

    LaunchedEffect(current, reducedMotion) {
        val targetIndex = current
        if (targetIndex == null) {
            lastActive.index = null
            return@LaunchedEffect
        }
        val layoutInfo = listState.layoutInfo
        val padTop = layoutInfo.beforeContentPadding.toFloat()
        val newItem = layoutInfo.visibleItemsInfo.firstOrNull { it.index == targetIndex }
        if (newItem == null) {
            glideOffset.snapTo(0f)
            lastActive.index = targetIndex
            return@LaunchedEffect
        }
        val newTop = newItem.offset.toFloat() + padTop
        val newHeight = newItem.size.toFloat()
        val prevIndex = lastActive.index
        val prevItem = if (prevIndex != null) layoutInfo.visibleItemsInfo.firstOrNull { it.index == prevIndex } else null
        val prevTop = if (prevItem != null) prevItem.offset.toFloat() + padTop else lastActive.top
        val prevHeight = if (prevItem != null) prevItem.size.toFloat() else lastActive.height
        if (prevIndex != null && prevIndex != targetIndex && !reducedMotion && prevHeight > 0f) {
            val visualOldTop = prevTop + glideOffset.value
            val visualOldHeight = if (glideHeight.isRunning) glideHeight.value else prevHeight
            glideOffset.snapTo(visualOldTop - newTop)
            glideHeight.snapTo(visualOldHeight)
            lastActive.index = targetIndex
            lastActive.top = newTop
            lastActive.height = newHeight
            val spec = spring<Float>(
                dampingRatio = Spring.DampingRatioNoBouncy,
                stiffness = Spring.StiffnessMediumLow,
            )
            coroutineScope {
                launch { glideOffset.animateTo(0f, spec) }
                launch { glideHeight.animateTo(newHeight, spec) }
            }
        } else {
            glideOffset.snapTo(0f)
            glideHeight.snapTo(newHeight)
            lastActive.index = targetIndex
            lastActive.top = newTop
            lastActive.height = newHeight
        }
    }

    Box(Modifier.fillMaxSize().clipToBounds()) {
        val highlightColor = MaterialTheme.colorScheme.primaryContainer.copy(alpha = ACTIVE_HIGHLIGHT_ALPHA)
        Canvas(Modifier.fillMaxSize()) {
            val activeIndex = current ?: return@Canvas
            val layoutInfo = listState.layoutInfo
            val item = layoutInfo.visibleItemsInfo.firstOrNull { it.index == activeIndex }
            val topPx: Float
            val heightPx: Float
            if (lastActive.index != null && lastActive.index != activeIndex && lastActive.height > 0f) {
                topPx = lastActive.top + glideOffset.value
                heightPx = if (glideHeight.isRunning) glideHeight.value else lastActive.height
            } else if (item != null) {
                topPx = item.offset.toFloat() + layoutInfo.beforeContentPadding.toFloat() + glideOffset.value
                heightPx = if (glideHeight.isRunning) glideHeight.value else item.size.toFloat()
            } else {
                return@Canvas
            }
            val horizontalPadPx = 8.dp.toPx()
            val radiusPx = HighlightRadius.toPx()
            drawRoundRect(
                color = highlightColor,
                topLeft = Offset(horizontalPadPx, topPx),
                size = Size(size.width - horizontalPadPx * 2f, heightPx),
                cornerRadius = CornerRadius(radiusPx, radiusPx),
            )
        }
        LazyColumn(
            state = listState,
            contentPadding = PaddingValues(vertical = 24.dp),
            modifier = Modifier.fillMaxSize().nestedScroll(handScroll).testTag(LyricsTags.List),
        ) {
            itemsIndexed(found.lines, key = { index, _ -> index }) { index, line ->
                val isCurrent = index == current
                when {
                    line.text.isBlank() -> Spacer(Modifier.height(BreakHeight))
                    found.synced -> SyncedLine(
                        text = line.text,
                        words = line.words,
                        lineEndMs = found.lines.getOrNull(index + 1)?.startMs,
                        position = position,
                        current = isCurrent,
                        modifier = Modifier.testTag(if (isCurrent) LyricsTags.Current else LyricsTags.line(index)),
                        onClick = {
                            follow = true
                            onSeek(line.startMs)
                        },
                    )
                    else -> LineText(line.text, current = false, modifier = Modifier.padding(horizontal = 20.dp, vertical = 8.dp))
                }
            }
        }
        AnimatedVisibility(
            visible = !follow && current != null,
            modifier = Modifier.align(Alignment.BottomEnd).padding(16.dp),
            enter = fadeIn(),
            exit = fadeOut(),
        ) {
            FilledTonalButton(
                onClick = { follow = true },
                shapes = ButtonDefaults.shapes(),
                modifier = Modifier.testTag(LyricsTags.Follow),
            ) { Text(stringResource(R.string.lyrics_follow)) }
        }
    }
}

/** A line of synced lyrics. It is a button of 48 dp at least: a tap seeks to the line. */
@Composable
private fun SyncedLine(
    text: String,
    words: List<LyricWordView>,
    lineEndMs: Long?,
    position: State<Long>,
    current: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    PressSurface(
        onClick = onClick,
        onClickLabel = stringResource(R.string.lyrics_seek),
        shapes = PressShapes(HighlightRadius, LinePressedRadius),
        color = Color.Transparent,
        contentAlignment = Alignment.CenterStart,
        modifier = modifier
            .fillMaxWidth()
            .padding(horizontal = 8.dp)
            .heightIn(min = 48.dp)
            .semantics { selected = current },
    ) {
        if (current && words.isNotEmpty()) {
            WordSyncedLineText(
                words = words,
                lineEndMs = lineEndMs,
                positionMs = position.value,
                modifier = Modifier.padding(horizontal = 12.dp, vertical = 12.dp),
            )
        } else {
            LineText(text, current, Modifier.padding(horizontal = 12.dp, vertical = 12.dp))
        }
    }
}

@Composable
private fun WordSyncedLineText(
    words: List<LyricWordView>,
    lineEndMs: Long?,
    positionMs: Long,
    modifier: Modifier = Modifier,
) {
    val activeColor = MaterialTheme.colorScheme.primary
    val inactiveColor = MaterialTheme.colorScheme.onSurface.copy(alpha = 0.65f)
    val reducedMotion = LocalReducedMotion.current
    val annotated = buildAnnotatedString {
        words.forEachIndexed { index, word ->
            val progress = wordFillProgress(
                word = word,
                nextWordStartMs = words.getOrNull(index + 1)?.startMs,
                lineEndMs = lineEndMs,
                positionMs = positionMs,
            )
            val effectiveProgress = if (reducedMotion) (if (progress > 0f) 1f else 0f) else progress
            val color = lerp(inactiveColor, activeColor, effectiveProgress)
            withStyle(SpanStyle(color = color)) {
                append(word.text)
            }
        }
    }
    Text(
        text = annotated,
        style = MaterialTheme.typography.titleLarge,
        fontWeight = FontWeight.Bold,
        modifier = modifier.graphicsLayer {
            scaleX = ACTIVE_LINE_SCALE
            scaleY = ACTIVE_LINE_SCALE
            transformOrigin = TransformOrigin(0f, 0.5f)
        },
    )
}

@Composable
private fun LineText(text: String, current: Boolean, modifier: Modifier = Modifier) {
    val reducedMotion = LocalReducedMotion.current
    val animSpec = if (reducedMotion) snap<Float>() else tween<Float>(durationMillis = LINE_COLOR_MS)
    val color by animateColorAsState(
        targetValue = if (current) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
        animationSpec = if (reducedMotion) snap() else tween(durationMillis = LINE_COLOR_MS),
        label = "lyricLineColor",
    )
    val alpha by animateFloatAsState(
        targetValue = if (current) 1f else INACTIVE_LINE_ALPHA,
        animationSpec = animSpec,
        label = "lyricLineAlpha",
    )
    val scale by animateFloatAsState(
        targetValue = if (current) ACTIVE_LINE_SCALE else INACTIVE_LINE_SCALE,
        animationSpec = animSpec,
        label = "lyricLineScale",
    )
    Text(
        text = text,
        style = MaterialTheme.typography.titleLarge,
        fontWeight = if (current) FontWeight.Bold else FontWeight.Normal,
        color = color.copy(alpha = color.alpha * alpha),
        modifier = modifier.graphicsLayer {
            scaleX = scale
            scaleY = scale
            transformOrigin = TransformOrigin(0f, 0.5f)
        },
    )
}

@Composable
private fun rememberSyncedPositionMs(
    core: CoreSession,
    fallback: State<Long>,
    active: Boolean,
): State<Long> {
    if (!active) return fallback
    val fastPosition = remember(core) { mutableLongStateOf(fallback.value) }
    LaunchedEffect(core, active) {
        while (true) {
            val sample = core.player.value?.positionNow() ?: fallback.value
            fastPosition.longValue = core.seekHold.shown(sample, SystemClock.elapsedRealtimeNanos())
            delay(LYRICS_TICK_MS)
        }
    }
    return fastPosition
}

private class HighlightMemory {
    var index: Int? = null
    var top: Float = 0f
    var height: Float = 0f
}

private const val LYRICS_TICK_MS = 50L
private const val LINE_COLOR_MS = 260
private const val ACTIVE_HIGHLIGHT_ALPHA = 0.28f
private const val INACTIVE_LINE_ALPHA = 0.42f
private const val ACTIVE_LINE_SCALE = 1.0f
private const val INACTIVE_LINE_SCALE = 0.96f
private val HighlightRadius = 14.dp
