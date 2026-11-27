// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.common

import androidx.compose.ui.graphics.drawOutline
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.foundation.interaction.InteractionSource
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.PressInteraction
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CornerBasedShape
import androidx.compose.foundation.shape.CornerSize
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.Stable
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Outline
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch

/** The defaults of the press feedback. */
object PressDefaults {
    /** The scale of a pressed element. */
    const val Scale = 0.94f
}

private val FocusRingWidth = 2.dp

/** An interaction source for [PressFeedback] and for the press modifiers. */
@Composable
fun rememberPressSource(): MutableInteractionSource = remember { MutableInteractionSource() }

/**
 * The two shapes of a pressed element: the shape at rest and the shape while pressed. The element morphs between them.
 * Each corner moves on its own, so a shape with unequal corners (the first card of a list) morphs correctly.
 */
@Immutable
class PressShapes(val rest: CornerBasedShape, val pressed: CornerBasedShape) {
    /** Round corners with one radius at rest and one radius while pressed. */
    constructor(restRadius: Dp, pressedRadius: Dp) : this(RoundedCornerShape(restRadius), RoundedCornerShape(pressedRadius))
}

private fun Outline.toPath(): Path = Path().also {
    when (this) {
        is Outline.Rectangle -> it.addRect(rect)
        is Outline.Rounded -> it.addRoundRect(roundRect)
        is Outline.Generic -> it.addPath(path)
    }
}

/** The shape between the rest shape and the pressed shape. [fraction] is 0 at rest and 1 while pressed. A spring can pass both ends. */
private class MorphShape(private val shapes: PressShapes, private val fraction: Float) : Shape {
    override fun createOutline(size: Size, layoutDirection: LayoutDirection, density: Density): Outline {
        fun corner(rest: CornerSize, pressed: CornerSize): CornerSize {
            val from = rest.toPx(size, density)
            val to = pressed.toPx(size, density)
            return CornerSize((from + (to - from) * fraction).coerceAtLeast(0f))
        }
        val rest = shapes.rest
        val pressed = shapes.pressed
        return RoundedCornerShape(
            topStart = corner(rest.topStart, pressed.topStart),
            topEnd = corner(rest.topEnd, pressed.topEnd),
            bottomEnd = corner(rest.bottomEnd, pressed.bottomEnd),
            bottomStart = corner(rest.bottomStart, pressed.bottomStart),
        ).createOutline(size, layoutDirection, density)
    }

    override fun equals(other: Any?) = other is MorphShape && other.shapes === shapes && other.fraction == fraction

    override fun hashCode() = 31 * System.identityHashCode(shapes) + fraction.hashCode()
}

/**
 * The press feedback of custom elements in the Material 3 Expressive style. The shape morphs from [PressShapes.rest] to
 * [PressShapes.pressed], the element scales to [scale], and the container takes [pressedColor]. [shadowElevation] gives the element
 * a shadow in its shape. Springs from the motion scheme of the theme drive the change.
 * Nothing draws outside the shape: no ripple, no state layer in a square.
 *
 * The caller owns the hit area. Put one of [pressClickable], [pressToggleable], or [pressSelectable] on the outer element and
 * pass the same [interactionSource] here. The hit area stays at its size while the visual part scales.
 * A focused element (keyboard) shows a ring inside the shape.
 *
 * The animated values are read while the element draws, so a press does not recompose the screen.
 */
@Composable
fun PressFeedback(
    interactionSource: InteractionSource,
    shapes: PressShapes,
    modifier: Modifier = Modifier,
    color: Color = Color.Transparent,
    pressedColor: Color = color,
    scale: Float = PressDefaults.Scale,
    shadowElevation: Dp = 0.dp,
    contentAlignment: Alignment = Alignment.Center,
    clipContent: Boolean = true,
    content: @Composable BoxScope.() -> Unit,
) {
    val pressed by interactionSource.collectIsPressedAsState()
    val focused by interactionSource.collectIsFocusedAsState()
    val motion = MaterialTheme.motionScheme
    val morph = animateFloatAsState(if (pressed) 1f else 0f, motion.fastSpatialSpec(), label = "pressShape")
    val pressScale = animateFloatAsState(if (pressed) scale else 1f, motion.fastSpatialSpec(), label = "pressScale")
    val container = animateColorAsState(if (pressed) pressedColor else color, motion.fastEffectsSpec(), label = "pressColor")
    val ring = MaterialTheme.colorScheme.primary
    val atRest = !pressed && !focused && morph.value == 0f && pressScale.value == 1f && shadowElevation == 0.dp
    val layerModifier = if (atRest) {
        if (clipContent) Modifier.clip(shapes.rest) else Modifier
    } else {
        Modifier.graphicsLayer {
            scaleX = pressScale.value
            scaleY = pressScale.value
            this.shadowElevation = shadowElevation.toPx()
            shape = if (morph.value == 0f) shapes.rest else MorphShape(shapes, morph.value)
            clip = clipContent
        }
    }
    Box(
        modifier = modifier
            .then(layerModifier)
            .drawBehind {
                val bg = container.value
                if (bg != Color.Unspecified && bg.alpha != 0f) {
                    if (clipContent) {
                        drawRect(bg)
                    } else {
                        // The layer does not clip, so the content can reach the corners. Only the container follows the shape.
                        val shape = if (morph.value == 0f) shapes.rest else MorphShape(shapes, morph.value)
                        drawOutline(shape.createOutline(size, layoutDirection, this), bg)
                    }
                }
            }
            .then(
                if (focused) {
                    Modifier.drawWithContent {
                        drawContent()
                        // The stroke is centred on the edge. The clip keeps the inner half: a ring of the line width inside the shape.
                        val shape = if (morph.value == 0f) shapes.rest else MorphShape(shapes, morph.value)
                        val outline = shape.createOutline(size, layoutDirection, this)
                        clipPath(outline.toPath()) {
                            drawOutline(outline, ring, style = Stroke(FocusRingWidth.toPx() * 2))
                        }
                    }
                } else {
                    Modifier
                },
            ),
        contentAlignment = contentAlignment,
        content = content,
    )
}

/**
 * An element with a [hit] area (the interaction modifier and the size) and a [visual] part inside it, for example a key with a
 * 48 dp hit area and a 40 dp shape. The caller sets the interaction on [hit] with [source].
 * A key with no container passes a transparent [color]. It then shows a faint container in the morphing shape while it is pressed.
 */
@Composable
fun PressArea(
    source: MutableInteractionSource,
    hit: Modifier,
    visual: Modifier,
    shapes: PressShapes,
    color: Color,
    pressedColor: Color,
    scale: Float = PressDefaults.Scale,
    content: @Composable BoxScope.() -> Unit,
) {
    Box(modifier = hit, contentAlignment = Alignment.Center) {
        PressFeedback(
            interactionSource = source,
            shapes = shapes,
            modifier = visual,
            color = color,
            pressedColor = pressedColor,
            scale = scale,
            content = content,
        )
    }
}

/** The container of a pressed key that has no container at rest: [content] at a low alpha. */
@Composable
fun pressedKeyColor(content: Color): Color = content.copy(alpha = PressedKeyAlpha)

private const val PressedKeyAlpha = 0.12f

/** The press feedback of text, for example a link: the text scales while it is pressed. The hit area keeps its size. */
@Composable
fun Modifier.pressScale(interactionSource: InteractionSource, scale: Float = PressDefaults.Scale): Modifier {
    val pressed by interactionSource.collectIsPressedAsState()
    val size = animateFloatAsState(if (pressed) scale else 1f, MaterialTheme.motionScheme.fastSpatialSpec(), label = "pressScale")
    return graphicsLayer {
        scaleX = size.value
        scaleY = size.value
    }
}

/**
 * A clickable surface that is the whole element: a row, a tile, or a card. The surface has its own container [color].
 * With [Color.Unspecified] the container is transparent at rest. A press fades a faint container of the text colour into the
 * morphing shape, over [color] if it is set. The hit area keeps its size while the shape and the scale change.
 */
@Composable
fun PressSurface(
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    onLongClick: (() -> Unit)? = null,
    shapes: PressShapes = PressSurfaceDefaults.shapes,
    color: Color = Color.Unspecified,
    scale: Float = 1f,
    role: Role = Role.Button,
    onClickLabel: String? = null,
    onLongClickLabel: String? = null,
    enabled: Boolean = true,
    contentAlignment: Alignment = Alignment.TopStart,
    content: @Composable BoxScope.() -> Unit,
) {
    val source = rememberPressSource()
    val haptics = LocalHapticFeedback.current
    val hit = if (onLongClick != null) {
        modifier.pressCombinedClickable(
            interactionSource = source,
            role = role,
            onClickLabel = onClickLabel,
            onLongClickLabel = onLongClickLabel,
            enabled = enabled,
            onLongClick = {
                haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                onLongClick()
            },
            onClick = onClick,
        )
    } else {
        modifier.pressClickable(source, role, onClickLabel, enabled, onClick)
    }
    PressSurfaceBox(
        source, hit,
        shapes, color, scale, contentAlignment, content,
    )
}

/** A [PressSurface] that toggles. The [role] tells a screen reader what the state means. */
@Composable
fun PressToggleSurface(
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit,
    role: Role,
    modifier: Modifier = Modifier,
    shapes: PressShapes = PressSurfaceDefaults.shapes,
    color: Color = Color.Unspecified,
    scale: Float = 1f,
    enabled: Boolean = true,
    contentAlignment: Alignment = Alignment.TopStart,
    content: @Composable BoxScope.() -> Unit,
) {
    val source = rememberPressSource()
    PressSurfaceBox(
        source, modifier.pressToggleable(source, checked, onCheckedChange, role, enabled),
        shapes, color, scale, contentAlignment, content,
    )
}

/** A [PressSurface] that selects, for example a choice in a group. The [role] tells a screen reader what the state means. */
@Composable
fun PressSelectSurface(
    selected: Boolean,
    onClick: () -> Unit,
    role: Role,
    modifier: Modifier = Modifier,
    shapes: PressShapes = PressSurfaceDefaults.shapes,
    color: Color = Color.Unspecified,
    scale: Float = 1f,
    enabled: Boolean = true,
    contentAlignment: Alignment = Alignment.TopStart,
    content: @Composable BoxScope.() -> Unit,
) {
    val source = rememberPressSource()
    PressSurfaceBox(
        source, modifier.pressSelectable(source, selected, onClick, role, enabled),
        shapes, color, scale, contentAlignment, content,
    )
}

@Composable
private fun PressSurfaceBox(
    source: MutableInteractionSource,
    hit: Modifier,
    shapes: PressShapes,
    color: Color,
    scale: Float,
    contentAlignment: Alignment,
    content: @Composable BoxScope.() -> Unit,
) {
    val tint = MaterialTheme.colorScheme.onSurface.copy(alpha = PressedTintAlpha)
    val rest = if (color == Color.Unspecified) tint.copy(alpha = 0f) else color
    Box(modifier = hit, propagateMinConstraints = true) {
        PressFeedback(
            interactionSource = source,
            shapes = shapes,
            color = rest,
            pressedColor = tint.compositeOver(rest),
            scale = scale,
            contentAlignment = contentAlignment,
            clipContent = false,
            content = content,
        )
    }
}

private const val PressedTintAlpha = 0.10f

/** The defaults of the press surfaces. */
object PressSurfaceDefaults {
    /** A square at rest. A press rounds the corners. */
    val shapes = PressShapes(0.dp, 16.dp)
}

/** Reports a drag gesture as a press on an [InteractionSource], so that [PressFeedback] shows the drag. */
@Stable
class DragPress internal constructor(private val source: MutableInteractionSource, private val scope: CoroutineScope) {
    private var press: PressInteraction.Press? = null

    fun start(position: Offset) {
        val started = PressInteraction.Press(position)
        press = started
        scope.launch { source.emit(started) }
    }

    fun end() = finish(::Release)

    fun cancel() = finish(::Cancel)

    private fun finish(interaction: (PressInteraction.Press) -> PressInteraction) {
        val started = press ?: return
        press = null
        scope.launch { source.emit(interaction(started)) }
    }

    private fun Release(press: PressInteraction.Press) = PressInteraction.Release(press)

    private fun Cancel(press: PressInteraction.Press) = PressInteraction.Cancel(press)
}

@Composable
fun rememberDragPress(source: MutableInteractionSource): DragPress {
    val scope = rememberCoroutineScope()
    return remember(source, scope) { DragPress(source, scope) }
}

/** A click on the element. The element shows its feedback with [PressFeedback] and not with an indication. */
fun Modifier.pressClickable(
    interactionSource: MutableInteractionSource,
    role: Role = Role.Button,
    onClickLabel: String? = null,
    enabled: Boolean = true,
    onClick: () -> Unit,
): Modifier = clickable(
    interactionSource = interactionSource,
    indication = null,
    enabled = enabled,
    onClickLabel = onClickLabel,
    role = role,
    onClick = onClick,
)

/** A click and long-click on the element. The element shows its feedback with [PressFeedback] and not with an indication. */
@OptIn(ExperimentalFoundationApi::class)
fun Modifier.pressCombinedClickable(
    interactionSource: MutableInteractionSource,
    role: Role = Role.Button,
    onClickLabel: String? = null,
    onLongClickLabel: String? = null,
    enabled: Boolean = true,
    onLongClick: (() -> Unit)? = null,
    onClick: () -> Unit,
): Modifier = combinedClickable(
    interactionSource = interactionSource,
    indication = null,
    enabled = enabled,
    onClickLabel = onClickLabel,
    onLongClickLabel = onLongClickLabel,
    role = role,
    onLongClick = onLongClick,
    onClick = onClick,
)

/** A toggle on the element. The element shows its feedback with [PressFeedback] and not with an indication. */
fun Modifier.pressToggleable(
    interactionSource: MutableInteractionSource,
    value: Boolean,
    onValueChange: (Boolean) -> Unit,
    role: Role,
    enabled: Boolean = true,
): Modifier = toggleable(
    value = value,
    interactionSource = interactionSource,
    indication = null,
    enabled = enabled,
    role = role,
    onValueChange = onValueChange,
)

/** A selection of the element. The element shows its feedback with [PressFeedback] and not with an indication. */
fun Modifier.pressSelectable(
    interactionSource: MutableInteractionSource,
    selected: Boolean,
    onClick: () -> Unit,
    role: Role,
    enabled: Boolean = true,
): Modifier = selectable(
    selected = selected,
    interactionSource = interactionSource,
    indication = null,
    enabled = enabled,
    role = role,
    onClick = onClick,
)
