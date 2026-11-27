// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.settings

import local.arae.flutterplay.ui.common.rememberPressSource
import local.arae.flutterplay.ui.common.AppMenu
import local.arae.flutterplay.ui.common.MenuEntry
import local.arae.flutterplay.ui.common.rememberDragPress
import local.arae.flutterplay.ui.common.pressedKeyColor
import local.arae.flutterplay.ui.common.RowPressedRadius
import local.arae.flutterplay.ui.common.RowRadius
import local.arae.flutterplay.ui.common.PressFeedback
import local.arae.flutterplay.ui.common.PressSelectSurface
import local.arae.flutterplay.ui.common.PressToggleSurface
import local.arae.flutterplay.ui.common.PressSurface
import local.arae.flutterplay.ui.common.PressShapes
import androidx.compose.foundation.shape.CornerBasedShape
import androidx.compose.material3.IconButtonDefaults
import androidx.annotation.DrawableRes
import androidx.compose.foundation.background
import kotlinx.coroutines.launch
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.animation.core.Animatable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.FilledTonalIconButton
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex
import kotlin.math.roundToInt
import local.arae.flutterplay.R
import local.arae.flutterplay.data.Choice
import local.arae.flutterplay.ui.common.ConfirmDialog
import local.arae.flutterplay.ui.common.ScreenMargin

/** The test tag of the scrolling column of a settings page. */
const val SETTINGS_PAGE_TAG = "settings-page"

/** The frame of a settings page: the round back button, the title, optional reset button, and under it the content. */
@Composable
fun SettingsPage(
    title: String,
    onBack: () -> Unit,
    onReset: (() -> Unit)? = null,
    content: @Composable ColumnScope.() -> Unit,
) {
    var confirmReset by remember { mutableStateOf(false) }
    Column(modifier = Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding()) {
        Row(
            modifier = Modifier.fillMaxWidth().height(80.dp).padding(horizontal = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            FilledTonalIconButton(onClick = onBack, shapes = IconButtonDefaults.shapes(), modifier = Modifier.size(48.dp)) {
                Icon(painterResource(R.drawable.ic_arrow_back), contentDescription = stringResource(R.string.action_back))
            }
            Spacer(Modifier.width(16.dp))
            Text(
                text = title,
                style = MaterialTheme.typography.headlineMedium,
                color = MaterialTheme.colorScheme.onSurface,
                modifier = Modifier.weight(1f),
            )
            if (onReset != null) {
                TextButton(
                    onClick = { confirmReset = true },
                    modifier = Modifier.testTag("settings-reset"),
                ) {
                    Text(stringResource(R.string.settings_reset))
                }
            }
        }
        Column(
            modifier = Modifier
                .weight(1f)
                .fillMaxWidth()
                .testTag(SETTINGS_PAGE_TAG)
                .verticalScroll(rememberScrollState()),
            content = {
                content()
                Spacer(Modifier.height(24.dp))
            },
        )
    }
    if (confirmReset && onReset != null) {
        ConfirmDialog(
            title = stringResource(R.string.settings_reset_title),
            text = stringResource(R.string.settings_reset_text),
            confirmLabel = stringResource(R.string.settings_reset),
            onConfirm = {
                confirmReset = false
                onReset()
            },
            onDismiss = { confirmReset = false },
            confirmModifier = Modifier.testTag("settings-reset-confirm"),
        )
    }
}

/** The label of a group of settings. */
@Composable
fun SectionLabel(text: String, modifier: Modifier = Modifier) {
    Text(
        text = text,
        style = MaterialTheme.typography.titleSmall,
        color = MaterialTheme.colorScheme.primary,
        modifier = modifier.padding(start = ScreenMargin, end = ScreenMargin, top = 24.dp, bottom = 12.dp),
    )
}

/** A row with a label and a switch. The whole row switches. */
@Composable
fun SwitchRow(
    label: String,
    checked: Boolean,
    onChange: (Boolean) -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    summary: String? = null,
) {
    PressToggleSurface(
        checked = checked,
        onCheckedChange = onChange,
        role = Role.Switch,
        modifier = modifier.fillMaxWidth().heightIn(min = 56.dp),
        shapes = SettingsRowShapes,
        enabled = enabled,
        contentAlignment = Alignment.CenterStart,
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = ScreenMargin, vertical = if (summary != null) 10.dp else 0.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(modifier = Modifier.weight(1f).padding(end = 16.dp)) {
                Text(
                    text = label,
                    style = MaterialTheme.typography.bodyLarge,
                    color = MaterialTheme.colorScheme.onSurface,
                )
                if (summary != null) {
                    Text(
                        text = summary,
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
            Switch(checked = checked, onCheckedChange = null, enabled = enabled)
        }
    }
}

/**
 * A row with a label and the chosen value. A tap opens a menu of the [choices]. [tag] is the test tag of the row.
 */
@Composable
fun <T> ChoiceRow(label: String, choices: List<T>, selected: T, text: @Composable (T) -> String, onSelect: (T) -> Unit, tag: String) {
    var open by remember { mutableStateOf(false) }
    Box(Modifier.fillMaxWidth()) {
        PressSurface(
            onClick = { open = true },
            modifier = Modifier.fillMaxWidth().height(56.dp).testTag(tag),
            shapes = SettingsRowShapes,
            role = Role.DropdownList,
            contentAlignment = Alignment.CenterStart,
        ) {
            Row(
                modifier = Modifier.fillMaxWidth().padding(horizontal = ScreenMargin),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = label,
                    style = MaterialTheme.typography.bodyLarge,
                    color = MaterialTheme.colorScheme.onSurface,
                    modifier = Modifier.weight(1f),
                )
                Text(
                    text = text(selected),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        AppMenu(
            expanded = open,
            onDismiss = { open = false },
            entries = choices.map { choice ->
                MenuEntry(text = text(choice), selected = choice == selected, onClick = { onSelect(choice) })
            },
        )
    }
}

/** A list of exclusive choices with a radio button for each. */
@Composable
fun <T> RadioChoices(choices: List<T>, selected: T, label: @Composable (T) -> String, onSelect: (T) -> Unit) {
    for (choice in choices) {
        PressSelectSurface(
            selected = choice == selected,
            onClick = { onSelect(choice) },
            role = Role.RadioButton,
            modifier = Modifier.fillMaxWidth().height(56.dp),
            shapes = SettingsRowShapes,
            contentAlignment = Alignment.CenterStart,
        ) {
            Row(
                modifier = Modifier.fillMaxWidth().padding(horizontal = ScreenMargin),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                RadioButton(selected = choice == selected, onClick = null)
                Spacer(Modifier.width(16.dp))
                Text(
                    text = label(choice),
                    style = MaterialTheme.typography.bodyLarge,
                    color = MaterialTheme.colorScheme.onSurface,
                )
            }
        }
    }
}

/** A card of the root list of Settings: the round icon, the title, and one line of text. */
@Composable
fun SettingsCard(
    @DrawableRes icon: Int,
    title: String,
    summary: String,
    shape: CornerBasedShape,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    PressSurface(
        onClick = onClick,
        modifier = modifier.fillMaxWidth(),
        shapes = PressShapes(shape, RoundedCornerShape(CardPressedRadius)),
        color = MaterialTheme.colorScheme.surfaceContainer,
        contentAlignment = Alignment.CenterStart,
    ) {
        Row(
            modifier = Modifier.padding(horizontal = 16.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(
                modifier = Modifier.size(56.dp).clip(RoundedCornerShape(50)).background(MaterialTheme.colorScheme.primaryContainer),
                contentAlignment = Alignment.Center,
            ) {
                Icon(painterResource(icon), contentDescription = null, tint = MaterialTheme.colorScheme.onPrimaryContainer)
            }
            Spacer(Modifier.width(16.dp))
            Column(modifier = Modifier.weight(1f)) {
                Text(title, style = MaterialTheme.typography.titleMedium, color = MaterialTheme.colorScheme.onSurface)
                Text(
                    text = summary,
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                )
            }
        }
    }
}

/** The shapes of a row of a settings page: a pill at rest, a smaller radius while pressed. */
private val SettingsRowShapes = PressShapes(RowRadius, RowPressedRadius)
private val CardPressedRadius = 6.dp

/** The height of a row of a list that the user orders. */
private val OrderRowHeight = 56.dp
private val HandleRadius = 24.dp
private val HandlePressedRadius = 14.dp

/**
 * A list that the user orders with a drag handle and switches on and off. A row has the handle, the icon, the label, and a switch.
 * [onMove] gets the index of the row that moved and the index where it lands. [canSwitch] tells whether a row may change its switch.
 */
@Composable
fun <T> OrderedChoices(
    choices: List<Choice<T>>,
    icon: ((T) -> Int)?,
    label: @Composable (T) -> String,
    onMove: (from: Int, to: Int) -> Unit,
    onSwitch: (T, Boolean) -> Unit,
    canSwitch: (Choice<T>) -> Boolean = { true },
) {
    val rowPx = with(LocalDensity.current) { (OrderRowHeight + 8.dp).toPx() }
    var draggingItem by remember { mutableStateOf<T?>(null) }
    var dragOffsetY by remember { mutableFloatStateOf(0f) }
    val currentChoices by rememberUpdatedState(choices)
    val currentOnMove by rememberUpdatedState(onMove)

    val startIndex = draggingItem?.let { item -> choices.indexOfFirst { it.item == item } }?.takeIf { it >= 0 }
    val targetIndex = if (startIndex != null) {
        (startIndex + (dragOffsetY / rowPx).roundToInt()).coerceIn(0, choices.lastIndex)
    } else {
        null
    }

    choices.forEachIndexed { index, choice ->
        val isDragging = draggingItem == choice.item
        val targetShift = if (!isDragging && startIndex != null && targetIndex != null) {
            when {
                startIndex < targetIndex && index in (startIndex + 1)..targetIndex -> -rowPx
                startIndex > targetIndex && index in targetIndex until startIndex -> rowPx
                else -> 0f
            }
        } else {
            0f
        }
        key(choice.item.toString()) {
            OrderRow(
                choice = choice,
                icon = icon?.invoke(choice.item),
                label = label(choice.item),
                enabled = canSwitch(choice),
                first = index == 0,
                last = index == choices.lastIndex,
                dragging = isDragging,
                dragOffsetY = if (isDragging) dragOffsetY else 0f,
                targetShift = targetShift,
                orderSnapshot = choices.map { it.item },
                onDragStart = {
                    draggingItem = choice.item
                    dragOffsetY = 0f
                },
                onDragDelta = { delta ->
                    val list = currentChoices
                    val from = list.indexOfFirst { it.item == choice.item }
                    if (from >= 0) {
                        val minOffset = -from * rowPx
                        val maxOffset = (list.lastIndex - from) * rowPx
                        dragOffsetY = (dragOffsetY + delta).coerceIn(minOffset, maxOffset)
                    }
                },
                onDragEnd = {
                    val list = currentChoices
                    val from = list.indexOfFirst { it.item == choice.item }
                    val to = if (from >= 0) (from + (dragOffsetY / rowPx).roundToInt()).coerceIn(0, list.lastIndex) else from
                    val rest = if (from >= 0 && to >= 0) dragOffsetY - (to - from) * rowPx else 0f
                    draggingItem = null
                    dragOffsetY = 0f
                    if (from >= 0 && to >= 0 && from != to) currentOnMove(from, to)
                    rest
                },
                onDragCancel = {
                    val rest = dragOffsetY
                    draggingItem = null
                    dragOffsetY = 0f
                    rest
                },
                onAccessibleMove = { rows ->
                    val list = currentChoices
                    val from = list.indexOfFirst { it.item == choice.item }
                    if (from >= 0) {
                        val to = (from + rows).coerceIn(0, list.lastIndex)
                        if (from != to) currentOnMove(from, to)
                    }
                },
                onSwitch = { onSwitch(choice.item, it) },
            )
        }
    }
}

@Composable
private fun <T> OrderRow(
    choice: Choice<T>,
    icon: Int?,
    label: String,
    enabled: Boolean,
    first: Boolean,
    last: Boolean,
    dragging: Boolean,
    dragOffsetY: Float,
    targetShift: Float,
    orderSnapshot: List<T>,
    onDragStart: () -> Unit,
    onDragDelta: (Float) -> Unit,
    onDragEnd: () -> Float,
    onDragCancel: () -> Float,
    onAccessibleMove: (Int) -> Unit,
    onSwitch: (Boolean) -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    val moveUp = stringResource(R.string.action_move_up)
    val moveDown = stringResource(R.string.action_move_down)
    val settle = remember { Animatable(0f) }
    val shift = remember { Animatable(0f) }
    var lastOrder by remember { mutableStateOf(orderSnapshot) }
    val scope = rememberCoroutineScope()
    val settleSpec = MaterialTheme.motionScheme.defaultSpatialSpec<Float>()
    val accessibleMove by rememberUpdatedState(onAccessibleMove)
    val dragStart by rememberUpdatedState(onDragStart)
    val dragDelta by rememberUpdatedState(onDragDelta)
    val dragEnd by rememberUpdatedState(onDragEnd)
    val dragCancel by rememberUpdatedState(onDragCancel)
    val handleSource = rememberPressSource()
    val handlePress = rememberDragPress(handleSource)

    LaunchedEffect(orderSnapshot, targetShift, dragging) {
        if (dragging) {
            shift.snapTo(0f)
            return@LaunchedEffect
        }
        if (orderSnapshot != lastOrder) {
            lastOrder = orderSnapshot
            shift.snapTo(0f)
        } else if (shift.targetValue != targetShift) {
            shift.animateTo(targetShift, settleSpec)
        }
    }

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .height(OrderRowHeight + 8.dp)
            .zIndex(if (dragging) 1f else 0f)
            .graphicsLayer {
                translationY = if (dragging) dragOffsetY else shift.value + settle.value
            }
            .background(if (dragging) colors.surfaceContainerHigh else Color.Transparent)
            .padding(start = 16.dp, end = ScreenMargin),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        PressFeedback(
            interactionSource = handleSource,
            shapes = PressShapes(HandleRadius, HandlePressedRadius),
            modifier = Modifier
                .size(48.dp)
                .semantics {
                    // The drag needs a touch gesture. A screen reader moves the row with these actions.
                    customActions = buildList {
                        if (!first) add(CustomAccessibilityAction(moveUp) { accessibleMove(-1); true })
                        if (!last) add(CustomAccessibilityAction(moveDown) { accessibleMove(1); true })
                    }
                }
                .pointerInput(choice.item) {
                    detectDragGestures(
                        onDragStart = {
                            dragStart()
                            handlePress.start(it)
                        },
                        onDragEnd = {
                            handlePress.end()
                            val rest = dragEnd()
                            scope.launch {
                                settle.snapTo(rest)
                                settle.animateTo(0f, settleSpec)
                            }
                        },
                        onDragCancel = {
                            handlePress.cancel()
                            val rest = dragCancel()
                            scope.launch {
                                settle.snapTo(rest)
                                settle.animateTo(0f, settleSpec)
                            }
                        },
                        onDrag = { change, amount ->
                            change.consume()
                            dragDelta(amount.y)
                        },
                    )
                },
            color = colors.onSurface.copy(alpha = 0f),
            pressedColor = pressedKeyColor(colors.onSurface),
        ) {
            Icon(
                painterResource(R.drawable.ic_drag_handle),
                contentDescription = stringResource(R.string.settings_move, label),
                tint = colors.onSurfaceVariant,
            )
        }
        if (icon != null) {
            Box(
                modifier = Modifier.size(40.dp).clip(RoundedCornerShape(12.dp)).background(colors.surfaceContainerHighest),
                contentAlignment = Alignment.Center,
            ) {
                Icon(painterResource(icon), contentDescription = null, tint = colors.onSurfaceVariant, modifier = Modifier.size(24.dp))
            }
            Spacer(Modifier.width(16.dp))
        } else {
            Spacer(Modifier.width(8.dp))
        }
        Text(
            text = label,
            style = MaterialTheme.typography.bodyLarge,
            color = colors.onSurface,
            modifier = Modifier.weight(1f),
        )
        Switch(
            checked = choice.on,
            onCheckedChange = onSwitch,
            enabled = enabled,
            modifier = Modifier.testTag("switch-$label").semantics { contentDescription = label },
        )
    }
}

/** The list after the row at [from] moved to [to]. */
fun <T> List<T>.moved(from: Int, to: Int): List<T> =
    if (from == to) this else toMutableList().also { it.add(to, it.removeAt(from)) }
