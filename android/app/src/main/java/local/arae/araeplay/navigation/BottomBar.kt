// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay.navigation

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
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
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import local.arae.araeplay.R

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
    Box(
        modifier = Modifier
            .weight(if (active) ACTIVE_WEIGHT else 1f)
            .fillMaxHeight()
            .selectable(selected = active, role = Role.Tab, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        if (active) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(IndicatorHeight)
                    .clip(CircleShape)
                    .background(MaterialTheme.colorScheme.secondaryContainer),
                horizontalArrangement = Arrangement.Center,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(painterResource(tab.icon), contentDescription = null, tint = MaterialTheme.colorScheme.onSecondaryContainer)
                Spacer(Modifier.width(8.dp))
                Text(
                    text = label,
                    style = MaterialTheme.typography.labelLarge,
                    color = MaterialTheme.colorScheme.onSecondaryContainer,
                )
            }
        } else {
            Icon(
                painterResource(tab.icon),
                contentDescription = label,
                tint = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

@Composable
private fun RowScope.MoreSlot(hidden: List<Tab>, onSelect: (Tab) -> Unit) {
    var expanded by remember { mutableStateOf(false) }
    Box(modifier = Modifier.weight(1f).fillMaxHeight(), contentAlignment = Alignment.Center) {
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .fillMaxHeight()
                .clickable(role = Role.Button) { expanded = true },
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                painterResource(R.drawable.ic_more_vert),
                contentDescription = stringResource(R.string.bar_more),
                tint = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        DropdownMenu(expanded = expanded, onDismissRequest = { expanded = false }) {
            hidden.forEach { tab ->
                DropdownMenuItem(
                    text = { Text(stringResource(tab.label)) },
                    leadingIcon = { Icon(painterResource(tab.icon), contentDescription = null) },
                    onClick = {
                        expanded = false
                        onSelect(tab)
                    },
                )
            }
        }
    }
}

private val IndicatorHeight = 40.dp
