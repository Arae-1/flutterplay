// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay.ui.settings

import androidx.annotation.DrawableRes
import androidx.compose.foundation.background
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
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.FilledTonalIconButton
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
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
import local.arae.araeplay.R
import local.arae.araeplay.data.Choice
import local.arae.araeplay.ui.common.ScreenMargin

/** The test tag of the scrolling column of a settings page. */
const val SETTINGS_PAGE_TAG = "settings-page"

/** The frame of a settings page: the round back button and the title in one row, and under it the content. */
@Composable
fun SettingsPage(title: String, onBack: () -> Unit, content: @Composable ColumnScope.() -> Unit) {
    Column(modifier = Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding()) {
        Row(
            modifier = Modifier.fillMaxWidth().height(80.dp).padding(horizontal = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            FilledTonalIconButton(onClick = onBack, modifier = Modifier.size(48.dp)) {
                Icon(painterResource(R.drawable.ic_arrow_back), contentDescription = stringResource(R.string.action_back))
            }
            Spacer(Modifier.width(16.dp))
            Text(
                text = title,
                style = MaterialTheme.typography.headlineMedium,
                color = MaterialTheme.colorScheme.onSurface,
            )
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
fun SwitchRow(label: String, checked: Boolean, onChange: (Boolean) -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true) {
    Row(
        modifier = modifier
            .fillMaxWidth()
            .height(56.dp)
            .toggleable(value = checked, enabled = enabled, role = Role.Switch, onValueChange = onChange)
            .padding(horizontal = ScreenMargin),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = label,
            style = MaterialTheme.typography.bodyLarge,
            color = MaterialTheme.colorScheme.onSurface,
            modifier = Modifier.weight(1f),
        )
        Switch(checked = checked, onCheckedChange = null, enabled = enabled)
    }
}

/** A list of exclusive choices with a radio button for each. */
@Composable
fun <T> RadioChoices(choices: List<T>, selected: T, label: @Composable (T) -> String, onSelect: (T) -> Unit) {
    for (choice in choices) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .height(56.dp)
                .selectable(selected = choice == selected, role = Role.RadioButton, onClick = { onSelect(choice) })
                .padding(horizontal = ScreenMargin),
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

/** A card of the root list of Settings: the round icon, the title, and one line of text. */
@Composable
fun SettingsCard(
    @DrawableRes icon: Int,
    title: String,
    summary: String,
    shape: Shape,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Surface(
        onClick = onClick,
        modifier = modifier.fillMaxWidth(),
        shape = shape,
        color = MaterialTheme.colorScheme.surfaceContainer,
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

/** The height of a row of a list that the user orders. */
private val OrderRowHeight = 56.dp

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
    choices.forEachIndexed { index, choice ->
        key(choice.item.toString()) {
            OrderRow(
                choice = choice,
                icon = icon?.invoke(choice.item),
                label = label(choice.item),
                enabled = canSwitch(choice),
                first = index == 0,
                last = index == choices.lastIndex,
                onDropped = { rows -> onMove(index, (index + rows).coerceIn(0, choices.lastIndex)) },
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
    onDropped: (Int) -> Unit,
    onSwitch: (Boolean) -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    val moveUp = stringResource(R.string.action_move_up)
    val moveDown = stringResource(R.string.action_move_down)
    var offset by remember { mutableFloatStateOf(0f) }
    val dropped by rememberUpdatedState(onDropped)
    var dragging by remember { mutableStateOf(false) }
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .height(OrderRowHeight + 8.dp)
            .zIndex(if (dragging) 1f else 0f)
            .graphicsLayer { translationY = offset }
            .background(if (dragging) colors.surfaceContainerHigh else Color.Transparent)
            .padding(start = 16.dp, end = ScreenMargin),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(
            painterResource(R.drawable.ic_drag_handle),
            contentDescription = stringResource(R.string.settings_move, label),
            tint = colors.onSurfaceVariant,
            modifier = Modifier
                .size(48.dp)
                .semantics {
                    // The drag needs a touch gesture. A screen reader moves the row with these actions.
                    customActions = buildList {
                        if (!first) add(CustomAccessibilityAction(moveUp) { dropped(-1); true })
                        if (!last) add(CustomAccessibilityAction(moveDown) { dropped(1); true })
                    }
                }
                .padding(12.dp)
                .pointerInput(Unit) {
                    detectDragGestures(
                        onDragStart = { dragging = true },
                        onDragEnd = {
                            val rows = (offset / (OrderRowHeight + 8.dp).toPx()).roundToInt()
                            offset = 0f
                            dragging = false
                            if (rows != 0) dropped(rows)
                        },
                        onDragCancel = {
                            offset = 0f
                            dragging = false
                        },
                        onDrag = { change, amount ->
                            change.consume()
                            offset += amount.y
                        },
                    )
                },
        )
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
