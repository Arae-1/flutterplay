// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay.navigation

import local.arae.araeplay.ui.common.PressShapes
import androidx.compose.material3.MenuAnchorPosition
import local.arae.araeplay.ui.common.MenuEntry
import local.arae.araeplay.ui.common.AppMenu
import androidx.annotation.DrawableRes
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
import local.arae.araeplay.R
import local.arae.araeplay.ui.common.PressFeedback
import local.arae.araeplay.ui.common.pressClickable
import local.arae.araeplay.ui.common.pressSelectable
import local.arae.araeplay.ui.common.pressedKeyColor
import local.arae.araeplay.ui.common.rememberPressSource

/** The height of the bar. The gesture area of the system is below the bar. */
val BottomBarHeight = 56.dp

// The active tab is three times as wide as each other slot.
private const val ACTIVE_WEIGHT = 3f

/**
 * The bottom bar. It shows [tabs] and a More button at the right end. The More button shows when
 * [hidden] has a tab. The active tab shows its icon and its label in a pill. The other tabs show
 * their icons only.
 */
@Composable
fun BottomBar(
    tabs: List<Tab>,
    hidden: List<Tab>,
    selected: Tab,
    onSelect: (Tab) -> Unit,
    modifier: Modifier = Modifier,
) {
    Row(
        modifier = modifier
            .fillMaxWidth()
            .height(BottomBarHeight)
            .background(MaterialTheme.colorScheme.surfaceContainer)
            .padding(horizontal = 12.dp)
            .selectableGroup(),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        tabs.forEach { tab ->
            BarSlot(tab = tab, active = tab == selected, onClick = { onSelect(tab) })
        }
        if (hidden.isNotEmpty()) {
            MoreSlot(hidden = hidden, onSelect = onSelect)
        }
    }
}

@Composable
private fun RowScope.BarSlot(tab: Tab, active: Boolean, onClick: () -> Unit) {
    val label = stringResource(tab.label)
    val colors = MaterialTheme.colorScheme
    val source = rememberPressSource()
    Box(
        modifier = Modifier
            .weight(if (active) ACTIVE_WEIGHT else 1f)
            .fillMaxHeight()
            .pressSelectable(source, selected = active, role = Role.Tab, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        if (active) {
            PressFeedback(
                interactionSource = source,
                shapes = PressShapes(IndicatorRadius, IndicatorPressedRadius),
                modifier = Modifier.fillMaxWidth().height(IndicatorHeight),
                color = colors.secondaryContainer,
            ) {
                Row(
                    horizontalArrangement = Arrangement.Center,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Icon(painterResource(tab.icon), contentDescription = null, tint = colors.onSecondaryContainer)
                    Spacer(Modifier.width(8.dp))
                    Text(
                        text = label,
                        style = MaterialTheme.typography.labelLarge,
                        color = colors.onSecondaryContainer,
                    )
                }
            }
        } else {
            BarIcon(source = source, icon = tab.icon, description = label)
        }
    }
}

/** The icon of a tab that is not active. A press shows a faint container in a shape that morphs. */
@Composable
private fun BarIcon(source: MutableInteractionSource, @DrawableRes icon: Int, description: String) {
    val tint = MaterialTheme.colorScheme.onSurfaceVariant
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
private fun RowScope.MoreSlot(hidden: List<Tab>, onSelect: (Tab) -> Unit) {
    var expanded by remember { mutableStateOf(false) }
    val source = rememberPressSource()
    Box(modifier = Modifier.weight(1f).fillMaxHeight(), contentAlignment = Alignment.Center) {
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .fillMaxHeight()
                .pressClickable(source, onClick = { expanded = true }),
            contentAlignment = Alignment.Center,
        ) {
            BarIcon(source = source, icon = R.drawable.ic_more_vert, description = stringResource(R.string.bar_more))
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

private val IndicatorHeight = 40.dp
private val IndicatorRadius = 20.dp
private val IndicatorPressedRadius = 12.dp
private val InactiveWidth = 56.dp
