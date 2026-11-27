// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.common

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FiniteAnimationSpec
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch
import local.arae.flutterplay.R

/**
 * The drag of one row of a list that the user can reorder. The finger moves the row ([offset]). A drop calls [onDropped] with the
 * number of rows that the row moved. With [settleSpec] the row then settles with a spring, from the place of the finger to its place in the
 * list. Use that only when the list moves the row to its new place by itself (a keyed list with `animateItem`). Without it the row jumps.
 */
@Stable
class RowDragState(
    private val scope: CoroutineScope,
    private val rowPx: Float,
    private val settleSpec: FiniteAnimationSpec<Float>?,
    private val onDropped: (rows: Int) -> Unit,
) {
    private var drag by mutableFloatStateOf(0f)
    private val settle = Animatable(0f)

    /** The vertical shift of the row. */
    val offset: Float get() = drag + settle.value

    fun drag(amount: Float) {
        drag += amount
    }

    fun end() {
        val rows = rowsMoved(drag, rowPx)
        release()
        if (rows != 0) onDropped(rows)
    }

    fun cancel() = release()

    private fun release() {
        val dragged = drag
        if (settleSpec == null) {
            drag = 0f
            return
        }
        scope.launch {
            settle.snapTo(dragged)
            drag = 0f
            settle.animateTo(0f, settleSpec)
        }
    }
}

/** The drag state of a row that is [rowHeight] high. [onDropped] gets the rows that the row moved, up or down. */
@Composable
fun rememberRowDrag(rowHeight: Dp, settles: Boolean, onDropped: (rows: Int) -> Unit): RowDragState {
    val scope = rememberCoroutineScope()
    val rowPx = with(LocalDensity.current) { rowHeight.toPx() }
    val spec = MaterialTheme.motionScheme.defaultSpatialSpec<Float>()
    val dropped by rememberUpdatedState(onDropped)
    return remember(scope, rowPx, settles) { RowDragState(scope, rowPx, spec.takeIf { settles }) { dropped(it) } }
}

/** Moves the row with the finger. */
fun Modifier.draggedRow(state: RowDragState): Modifier = graphicsLayer { translationY = state.offset }

/**
 * The handle of a row. The user drags it up or down. A press shows as on every key of the app, and the drag counts as a press.
 * [key] is the identity of the row: a handle that stays in a row for another item restarts its gesture.
 */
@Composable
fun DragHandle(state: RowDragState, key: Any, modifier: Modifier = Modifier) {
    val colors = MaterialTheme.colorScheme
    val source = rememberPressSource()
    val press = rememberDragPress(source)
    PressFeedback(
        interactionSource = source,
        shapes = PressShapes(HandleRadius, HandlePressedRadius),
        modifier = modifier
            .size(48.dp)
            .pointerInput(key) {
                detectDragGestures(
                    onDragStart = { press.start(it) },
                    onDragEnd = {
                        press.end()
                        state.end()
                    },
                    onDragCancel = {
                        press.cancel()
                        state.cancel()
                    },
                    onDrag = { change, amount ->
                        change.consume()
                        state.drag(amount.y)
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
}

/**
 * The actions "Move up" and "Move down" of a row for a screen reader. The drag handle needs a touch gesture, so a screen reader
 * moves the row with these actions. [onMoved] gets -1 or 1.
 */
@Composable
fun Modifier.moveActions(index: Int, count: Int, onMoved: (rows: Int) -> Unit): Modifier {
    val moveUp = stringResource(R.string.action_move_up)
    val moveDown = stringResource(R.string.action_move_down)
    val moved by rememberUpdatedState(onMoved)
    return semantics {
        customActions = buildList {
            if (index > 0) add(CustomAccessibilityAction(moveUp) { moved(-1); true })
            if (index < count - 1) add(CustomAccessibilityAction(moveDown) { moved(1); true })
        }
    }
}

private val HandleRadius = 24.dp
private val HandlePressedRadius = 14.dp
