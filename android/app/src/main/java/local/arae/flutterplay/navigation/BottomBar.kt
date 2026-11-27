// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.navigation

import local.arae.flutterplay.ui.common.PressShapes
import androidx.compose.material3.MenuAnchorPosition
import local.arae.flutterplay.ui.common.MenuEntry
import local.arae.flutterplay.ui.common.AppMenu
import androidx.annotation.DrawableRes
import androidx.compose.runtime.State
import androidx.compose.animation.core.Animatable
import kotlin.math.roundToInt
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.Color
import androidx.compose.runtime.key
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import local.arae.flutterplay.R
import local.arae.flutterplay.ui.common.PressFeedback
import local.arae.flutterplay.ui.common.pressClickable
import local.arae.flutterplay.ui.common.pressSelectable
import local.arae.flutterplay.ui.common.pressedKeyColor
import local.arae.flutterplay.ui.common.rememberPressSource

/** The height of the bar. The gesture area of the system is below the bar. */
val BottomBarHeight = 56.dp

// The active tab is three times as wide as each other slot: its weight grows by two.
private const val ACTIVE_EXTRA_WEIGHT = 2f

/**
 * The bottom bar. It shows [tabs] and a More button at the right end. The More button shows when [hidden] has a tab.
 * The active tab shows its icon and its label in a pill, the other tabs show their icons only.
 *
 * One indicator sits behind the slots. When the active tab changes, the widths of the slots and the indicator move with a spatial
 * spring: the indicator slides to the new tab and changes its width on the way. The label grows and fades in at the new tab and
 * leaves the old tab, with the same spring. A slot that the bar gets later (a tab that Settings turns on) grows from nothing.
 */
@Composable
fun BottomBar(
    tabs: List<Tab>,
    hidden: List<Tab>,
    selected: Tab,
    onSelect: (Tab) -> Unit,
    modifier: Modifier = Modifier,
) {
    val motion = MaterialTheme.motionScheme
    val colors = MaterialTheme.colorScheme
    // The first composition shows the bar as it is. A slot that comes later grows in.
    val firstComposition = remember { mutableStateOf(true) }
    LaunchedEffect(Unit) { firstComposition.value = false }
    val shownAtStart = firstComposition.value
    // `key` ties each animation to its tab, so a change of the list does not move an animation to another tab.
    val active = tabs.map { tab -> key(tab) { animateFloatAsState(if (tab == selected) 1f else 0f, motion.defaultSpatialSpec(), label = "barActive") } }
    val presence = tabs.map { tab -> key(tab) { rememberPresence(initial = if (shownAtStart) 1f else 0f) } }
    val moreShown = hidden.isNotEmpty()
    val morePresence = animateFloatAsState(if (moreShown) 1f else 0f, motion.defaultSpatialSpec(), label = "barMore")
    val sources = tabs.map { key(it) { rememberPressSource() } }
    val moreSource = rememberPressSource()
    val indicatorSource = sources.getOrNull(tabs.indexOf(selected)) ?: moreSource

    Layout(
        modifier = modifier
            .fillMaxWidth()
            .height(BottomBarHeight)
            .background(colors.surfaceContainer)
            .selectableGroup(),
        content = {
            // The indicator is the first child.
            val total = active.sumOf { it.value.toDouble() }.toFloat()
            PressFeedback(
                interactionSource = indicatorSource,
                shapes = PressShapes(IndicatorRadius, IndicatorPressedRadius),
                modifier = Modifier.graphicsLayer { alpha = total.coerceIn(0f, 1f) },
                color = colors.secondaryContainer,
            ) {}
            tabs.forEachIndexed { index, tab ->
                BarSlot(tab = tab, active = active[index].value, selected = tab == selected, source = sources[index]) { onSelect(tab) }
            }
            if (morePresence.value > 0.001f) MoreSlot(hidden = hidden, onSelect = onSelect, source = moreSource, presence = morePresence.value)
        },
    ) { measurables, constraints ->
        val padding = BarPadding.roundToPx()
        val inner = constraints.maxWidth - 2 * padding
        val slots = measurables.drop(1)
        val weights = slots.mapIndexed { index, _ ->
            if (index < tabs.size) (1f + ACTIVE_EXTRA_WEIGHT * active[index].value) * presence[index].value
            else morePresence.value
        }.map { it.coerceAtLeast(MIN_WEIGHT) }
        val totalWeight = weights.sum()
        val widths = weights.map { (inner * it / totalWeight).roundToInt().coerceAtLeast(0) }
        val height = constraints.maxHeight
        val placeables = slots.mapIndexed { index, slot -> slot.measure(Constraints.fixed(widths[index], height)) }
        val lefts = widths.runningFold(padding) { left, width -> left + width }
        // The indicator is the mean of the slot rectangles, weighted by how active each slot is.
        val activeSum = tabs.indices.sumOf { active[it].value.toDouble() }.toFloat()
        val indicatorLeft: Float
        val indicatorWidth: Float
        if (activeSum > INDICATOR_EPSILON) {
            indicatorLeft = tabs.indices.sumOf { (active[it].value * lefts[it]).toDouble() }.toFloat() / activeSum
            indicatorWidth = tabs.indices.sumOf { (active[it].value * widths[it]).toDouble() }.toFloat() / activeSum
        } else {
            indicatorLeft = padding.toFloat()
            indicatorWidth = 0f
        }
        val indicator = measurables[0].measure(Constraints.fixed(indicatorWidth.roundToInt().coerceAtLeast(0), IndicatorHeight.roundToPx()))
        layout(constraints.maxWidth, height) {
            indicator.place(indicatorLeft.roundToInt(), (height - indicator.height) / 2)
            placeables.forEachIndexed { index, placeable -> placeable.place(lefts[index], 0) }
        }
    }
}

/** A value that grows from [initial] to 1 with a spatial spring when the slot enters the composition. */
@Composable
private fun rememberPresence(initial: Float): State<Float> {
    val spec = MaterialTheme.motionScheme.defaultSpatialSpec<Float>()
    val value = remember { Animatable(initial) }
    LaunchedEffect(Unit) { value.animateTo(1f, spec) }
    return value.asState()
}

/**
 * One tab. [active] (a spring value, 0 to 1) sets the width of the label and the colour of the icon. [selected] is the state of the
 * tab for a screen reader. The tab has one name: the text of the label, or the description of the icon while the label is not there.
 */
@Composable
private fun BarSlot(tab: Tab, active: Float, selected: Boolean, source: MutableInteractionSource, onClick: () -> Unit) {
    val label = stringResource(tab.label)
    val colors = MaterialTheme.colorScheme
    val tint = lerp(colors.onSurfaceVariant, colors.onSecondaryContainer, active.coerceIn(0f, 1f))
    Box(
        modifier = Modifier
            .fillMaxHeight()
            .pressSelectable(source, selected = selected, role = Role.Tab, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        if (selected || active > LABEL_THRESHOLD) {
            BarContent(icon = tab.icon, label = label, labelShare = active, tint = tint, describeIcon = !selected)
        } else {
            BarIcon(source = source, icon = tab.icon, description = label, tint = colors.onSurfaceVariant)
        }
    }
}

/**
 * The icon with the label. The label has the width of its text times [labelShare], and its alpha follows the share, so it grows
 * out of the icon. The label is hidden from a screen reader unless the tab is selected.
 */
@Composable
private fun BarContent(@DrawableRes icon: Int, label: String, labelShare: Float, tint: Color, describeIcon: Boolean) {
    val share = labelShare.coerceIn(0f, 1f)
    Row(verticalAlignment = Alignment.CenterVertically) {
        Icon(painterResource(icon), contentDescription = if (describeIcon) label else null, tint = tint)
        Text(
            text = label,
            style = MaterialTheme.typography.labelLarge,
            color = tint,
            maxLines = 1,
            softWrap = false,
            modifier = Modifier
                .layout { measurable, constraints ->
                    val placeable = measurable.measure(constraints.copy(minWidth = 0, maxWidth = Constraints.Infinity))
                    val gap = (LabelGap.toPx() * share).roundToInt()
                    val width = (placeable.width * share).roundToInt() + gap
                    layout(width, placeable.height) { placeable.place(gap, 0) }
                }
                .graphicsLayer { alpha = share }
                .then(if (describeIcon) Modifier.clearAndSetSemantics {} else Modifier),
        )
    }
}

/** The icon of a tab that is not active. A press shows a faint container in a shape that morphs. */
@Composable
private fun BarIcon(source: MutableInteractionSource, @DrawableRes icon: Int, description: String, tint: Color) {
    PressFeedback(
        interactionSource = source,
        shapes = PressShapes(IndicatorRadius, IndicatorPressedRadius),
        modifier = Modifier.fillMaxWidth().widthIn(max = InactiveWidth).height(IndicatorHeight),
        color = tint.copy(alpha = 0f),
        pressedColor = pressedKeyColor(tint),
    ) {
        Icon(painterResource(icon), contentDescription = description, tint = tint)
    }
}

@Composable
private fun MoreSlot(hidden: List<Tab>, onSelect: (Tab) -> Unit, source: MutableInteractionSource, presence: Float) {
    var expanded by remember { mutableStateOf(false) }
    Box(modifier = Modifier.fillMaxHeight().graphicsLayer { alpha = presence.coerceIn(0f, 1f) }, contentAlignment = Alignment.Center) {
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .fillMaxHeight()
                .pressClickable(source, onClick = { expanded = true }),
            contentAlignment = Alignment.Center,
        ) {
            BarIcon(source = source, icon = R.drawable.ic_more_vert, description = stringResource(R.string.bar_more), tint = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        AppMenu(
            expanded = expanded,
            onDismiss = { expanded = false },
            entries = hidden.map { tab ->
                MenuEntry(
                    text = stringResource(tab.label),
                    icon = { Icon(painterResource(tab.icon), contentDescription = null) },
                    onClick = { onSelect(tab) },
                )
            },
            anchor = MenuAnchorPosition.Above,
        )
    }
}

private val BarPadding = 12.dp
private val IndicatorHeight = 40.dp
private val IndicatorRadius = 20.dp
private val IndicatorPressedRadius = 12.dp
private val InactiveWidth = 56.dp
private val LabelGap = 8.dp

/** The label shows while the tab is a little active, so it can leave with a spring. */
private const val LABEL_THRESHOLD = 0.02f
private const val MIN_WEIGHT = 0.01f
private const val INDICATOR_EPSILON = 0.001f
