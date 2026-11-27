// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.common

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.drag
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBars
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.grid.LazyGridState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.testTag
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.lerp
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import local.arae.flutterplay.R

/** The test tag of the thumb of the fast scroller. */
const val FastScrollThumbTag = "fast-scroll-thumb"

/** The test tag of the bubble with the letter. */
const val FastScrollBubbleTag = "fast-scroll-bubble"

/** What the fast scroller needs from a lazy list or a lazy grid. */
@Stable
interface FastScrollTarget {
    /** The number of all items of the list. */
    val itemCount: Int
    val firstVisibleItem: Int

    /** The part of the first visible item that is scrolled away, from 0 to 1. */
    val firstVisibleShare: Float
    val visibleItemCount: Int
    val canScrollForward: Boolean
    val scrolling: Boolean
    suspend fun scrollToItem(index: Int)
}

private class ListTarget(private val state: LazyListState) : FastScrollTarget {
    override val itemCount get() = state.layoutInfo.totalItemsCount
    override val firstVisibleItem get() = state.firstVisibleItemIndex
    override val firstVisibleShare get() = share(state.firstVisibleItemScrollOffset, state.layoutInfo.visibleItemsInfo.firstOrNull()?.size ?: 0)
    override val visibleItemCount get() = state.layoutInfo.visibleItemsInfo.size
    override val canScrollForward get() = state.canScrollForward
    override val scrolling get() = state.isScrollInProgress
    override suspend fun scrollToItem(index: Int) = state.scrollToItem(index)
}

private class GridTarget(private val state: LazyGridState) : FastScrollTarget {
    override val itemCount get() = state.layoutInfo.totalItemsCount
    override val firstVisibleItem get() = state.firstVisibleItemIndex
    override val firstVisibleShare get() = share(state.firstVisibleItemScrollOffset, state.layoutInfo.visibleItemsInfo.firstOrNull()?.size?.height ?: 0)
    override val visibleItemCount get() = state.layoutInfo.visibleItemsInfo.size
    override val canScrollForward get() = state.canScrollForward
    override val scrolling get() = state.isScrollInProgress
    override suspend fun scrollToItem(index: Int) = state.scrollToItem(index)
}

private fun share(offset: Int, size: Int): Float = if (size <= 0) 0f else (offset.toFloat() / size).coerceIn(0f, 1f)

/**
 * The fast scroller of a list: a thin thumb at the right edge. It shows while the list scrolls and fades out when the list is idle.
 * The user drags the thumb to go to any place of the list. While the thumb is dragged, a bubble at the thumb shows the letter of the
 * section at that place. [label] gives the letter for the index of an item of the list, or `null` for a list that has no sections.
 *
 * Put it in a [Box] over the list. It draws and takes touches only inside the thumb, so it never covers a button of a row.
 * [contentPadding] leaves room for the bar and the pill below the list (and for the top row above it).
 */
@Composable
fun FastScrollbar(
    state: LazyListState,
    modifier: Modifier = Modifier,
    contentPadding: PaddingValues = bottomListPadding(),
    label: (item: Int) -> String? = { null },
) = FastScrollbar(remember(state) { ListTarget(state) }, modifier, contentPadding, label)

/** The fast scroller of a lazy grid. See the version for a lazy list. */
@Composable
fun FastScrollbar(
    state: LazyGridState,
    modifier: Modifier = Modifier,
    contentPadding: PaddingValues = bottomListPadding(),
    label: (item: Int) -> String? = { null },
) = FastScrollbar(remember(state) { GridTarget(state) }, modifier, contentPadding, label)

@Composable
fun FastScrollbar(
    target: FastScrollTarget,
    modifier: Modifier = Modifier,
    contentPadding: PaddingValues = bottomListPadding(),
    label: (item: Int) -> String? = { null },
) {
    val motion = MaterialTheme.motionScheme
    val density = LocalDensity.current
    val scope = rememberCoroutineScope()
    val currentLabel by rememberUpdatedState(label)
    var dragging by remember { mutableStateOf(false) }
    var showing by remember { mutableStateOf(false) }
    val busy = target.scrolling || dragging
    LaunchedEffect(busy) {
        if (busy) {
            showing = true
        } else {
            delay(IdleMs)
            showing = false
        }
    }
    val alpha by animateFloatAsState(if (showing) 1f else 0f, motion.defaultEffectsSpec(), label = "fast-scroll-alpha")
    if (alpha <= 0f && !showing) return

    var trackPx by remember { mutableIntStateOf(0) }
    var dragTop by remember { mutableFloatStateOf(0f) }
    val minLength = with(density) { MinThumbLength.toPx() }
    val thumbLength by remember(target) {
        derivedStateOf { FastScrollMath.thumbLength(trackPx.toFloat(), target.visibleItemCount, target.itemCount, minLength) }
    }
    val listFraction = {
        if (!target.canScrollForward) 1f
        else FastScrollMath.scrollFraction(target.firstVisibleItem, target.firstVisibleShare, target.visibleItemCount, target.itemCount)
    }
    val thumbTop = {
        if (dragging) dragTop else FastScrollMath.thumbTop(trackPx.toFloat(), thumbLength, listFraction())
    }
    val grow by animateFloatAsState(if (dragging) 1f else 0f, motion.fastSpatialSpec(), label = "fast-scroll-grow")
    val restColor = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = RestAlpha)
    val color by animateColorAsState(if (dragging) MaterialTheme.colorScheme.primary else restColor, motion.fastEffectsSpec(), label = "fast-scroll-color")
    val name = stringResource(R.string.fast_scroll)
    val touchWidth = with(density) { TouchWidth.roundToPx() }
    val bubbleSize = with(density) { BubbleSize.roundToPx() }
    val gap = with(density) { BubbleGap.roundToPx() }
    var thumbCoordinates by remember { mutableStateOf<LayoutCoordinates?>(null) }

    Box(
        modifier = modifier
            .fillMaxSize()
            .padding(contentPadding)
            .windowInsetsPadding(WindowInsets.systemBars.only(WindowInsetsSides.End))
            .onSizeChanged { trackPx = it.height },
    ) {
        Box(
            modifier = Modifier
                .align(Alignment.TopEnd)
                .offset { IntOffset(0, thumbTop().toInt()) }
                .width(TouchWidth)
                .height(with(density) { thumbLength.toDp() })
                .graphicsLayer { this.alpha = alpha }
                .testTag(FastScrollThumbTag)
                .semantics {
                    contentDescription = name
                    currentLabel(target.firstVisibleItem)?.let { stateDescription = it }
                    progressBarRangeInfo = ProgressBarRangeInfo(listFraction(), 0f..1f)
                    setProgress { fraction ->
                        scope.launch { target.scrollToItem(FastScrollMath.targetItem(fraction, target.visibleItemCount, target.itemCount)) }
                        true
                    }
                }
                .onGloballyPositioned { thumbCoordinates = it }
                .pointerInput(target) {
                    awaitEachGesture {
                        val down = awaitFirstDown(requireUnconsumed = false)
                        down.consume()
                        // The thumb moves while the list scrolls, so the finger is measured in the coordinates of the window.
                        fun rootY(local: Offset) = thumbCoordinates?.localToRoot(local)?.y ?: local.y
                        var last = rootY(down.position)
                        dragTop = thumbTop()
                        dragging = true
                        var lastItem = -1
                        drag(down.id) { change ->
                            change.consume()
                            val y = rootY(change.position)
                            dragTop = (dragTop + y - last).coerceIn(0f, (trackPx - thumbLength).coerceAtLeast(0f))
                            last = y
                            val item = FastScrollMath.targetItem(
                                FastScrollMath.fractionAt(dragTop, trackPx.toFloat(), thumbLength),
                                target.visibleItemCount,
                                target.itemCount,
                            )
                            if (item != lastItem) {
                                lastItem = item
                                scope.launch { target.scrollToItem(item) }
                            }
                        }
                        dragging = false
                    }
                }
                .drawBehind {
                    val width = lerp(RestWidth, PressedWidth, grow).toPx()
                    val radius = lerp(RestWidth / 2, PressedRadius, grow).toPx()
                    drawRoundRect(
                        color = color,
                        topLeft = Offset(size.width - width - EdgeGap.toPx(), 0f),
                        size = Size(width, size.height),
                        cornerRadius = CornerRadius(radius),
                    )
                },
        )
        AnimatedVisibility(
            visible = dragging,
            enter = scaleIn(motion.fastSpatialSpec(), initialScale = 0.6f) + fadeIn(motion.fastEffectsSpec()),
            exit = scaleOut(motion.fastSpatialSpec(), targetScale = 0.6f) + fadeOut(motion.fastEffectsSpec()),
            modifier = Modifier
                .align(Alignment.TopEnd)
                .offset { IntOffset(-(touchWidth + gap), (thumbTop() + thumbLength / 2 - bubbleSize / 2).toInt().coerceAtLeast(0)) },
        ) {
            val letter = currentLabel(target.firstVisibleItem)
            if (letter != null) {
                Box(
                    modifier = Modifier
                        .size(BubbleSize)
                        .clearAndSetSemantics {
                            testTag = FastScrollBubbleTag
                            contentDescription = letter
                        }
                        .background(MaterialTheme.colorScheme.primaryContainer, RoundedCornerShape(BubbleSize / 3)),
                    contentAlignment = Alignment.Center,
                ) {
                    Text(
                        text = letter,
                        style = MaterialTheme.typography.displaySmall,
                        color = MaterialTheme.colorScheme.onPrimaryContainer,
                    )
                }
            }
        }
    }
}

/** A list that has this many rows or fewer has no fast scroller. */
const val FastScrollMinRows = 30

/** The padding of the track for a detail screen: it starts under the status bar, because the cover goes behind the bar. */
@Composable
fun detailScrollPadding(): PaddingValues =
    PaddingValues(top = WindowInsets.statusBars.asPaddingValues().calculateTopPadding() + 8.dp, bottom = LocalBottomInset.current)

/** The thumb fades out when the list was idle for this time. */
private const val IdleMs = 1500L
private const val RestAlpha = 0.7f
private val TouchWidth = 48.dp
private val MinThumbLength = 48.dp
private val RestWidth = 4.dp
private val PressedWidth = 12.dp
private val PressedRadius = 5.dp
private val EdgeGap = 4.dp
private val BubbleSize = 64.dp
private val BubbleGap = 8.dp
