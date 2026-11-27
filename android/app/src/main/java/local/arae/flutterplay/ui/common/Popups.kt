// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.common

import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.DropdownMenuGroup
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.DropdownMenuPopup
import androidx.compose.material3.MenuAnchorPosition
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.MenuDefaults
import androidx.compose.material3.SelectableDropdownMenuItem
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import local.arae.flutterplay.R

/**
 * The shape of a bottom sheet: large top corners. The value is the one of the panel of the player (ANDROID_DESIGN.md, section 5),
 * so that a sheet and the panel look the same.
 */
val SheetShape = RoundedCornerShape(topStart = 44.dp, topEnd = 44.dp)

/** One entry of a menu. */
@Immutable
class MenuEntry(
    val text: String,
    val onClick: () -> Unit,
    val enabled: Boolean = true,
    /** The icon at the start of the entry. For a choice, the icon shows only while the entry is selected. */
    val icon: (@Composable () -> Unit)? = null,
    /** Null for an action. For a choice: true when the entry is the current value. */
    val selected: Boolean? = null,
    /**
     * True for an entry that cannot work now but stays active: the entry looks like a disabled one, and a tap shows a message.
     * A disabled menu item takes no tap, so it could not show the message.
     */
    val dimmed: Boolean = false,
)

/**
 * The menu of the app, in the Material 3 Expressive style: a popup with one rounded group, and items with rounded shapes.
 * Each menu of the app uses this function, so all menus look the same. The menu closes before an entry runs.
 */
@Composable
fun AppMenu(
    expanded: Boolean,
    onDismiss: () -> Unit,
    entries: List<MenuEntry>,
    modifier: Modifier = Modifier,
    anchor: MenuAnchorPosition = MenuAnchorPosition.Below,
) {
    AppMenuPopup(expanded, onDismiss, modifier, anchor) {
        entries.forEachIndexed { index, entry ->
            val shapes = MenuDefaults.itemShape(index, entries.size)
            val run = {
                onDismiss()
                entry.onClick()
            }
            if (entry.selected == null) {
                DropdownMenuItem(
                    onClick = run,
                    text = { Text(entry.text) },
                    shape = shapes.shape,
                    enabled = entry.enabled,
                    leadingIcon = entry.icon,
                    colors = if (entry.dimmed) dimmedColors() else MenuDefaults.itemColors(),
                )
            } else {
                SelectableDropdownMenuItem(
                    selected = entry.selected,
                    onClick = run,
                    text = { Text(entry.text) },
                    shapes = shapes,
                    enabled = entry.enabled,
                    selectedLeadingIcon = entry.icon,
                    colors = if (entry.dimmed) dimmedSelectableColors() else MenuDefaults.selectableItemColors(),
                )
            }
        }
    }
}

@Composable
private fun dimmedColors() = MenuDefaults.itemColors(
    textColor = MaterialTheme.colorScheme.onSurface.copy(alpha = DimmedAlpha),
    leadingIconColor = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = DimmedAlpha),
)

@Composable
private fun dimmedSelectableColors() = MenuDefaults.selectableItemColors(
    textColor = MaterialTheme.colorScheme.onSurface.copy(alpha = DimmedAlpha),
    leadingIconColor = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = DimmedAlpha),
    selectedLeadingIconColor = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = DimmedAlpha),
)

private const val DimmedAlpha = DIMMED_ALPHA

/** The popup of a menu with free content, for example a menu that shows information. The content sits in one rounded group. */
@Composable
fun AppMenuPopup(
    expanded: Boolean,
    onDismiss: () -> Unit,
    modifier: Modifier = Modifier,
    anchor: MenuAnchorPosition = MenuAnchorPosition.Below,
    content: @Composable ColumnScope.() -> Unit,
) {
    DropdownMenuPopup(
        expanded = expanded,
        onDismissRequest = onDismiss,
        modifier = modifier,
        popupPositionProvider = MenuDefaults.rememberDropdownMenuPopupPositionProvider(anchor),
    ) {
        DropdownMenuGroup(shapes = MenuDefaults.groupShape(0, 1), content = content)
    }
}

/**
 * The dialog that asks the user to confirm an action that cannot be undone. [onConfirm] runs after the dialog closes.
 * [confirmModifier] is for the test tag of the confirm button.
 */
@Composable
fun ConfirmDialog(
    title: String,
    text: String,
    confirmLabel: String,
    onConfirm: () -> Unit,
    onDismiss: () -> Unit,
    confirmModifier: Modifier = Modifier,
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(title) },
        text = { Text(text) },
        confirmButton = {
            TextButton(
                onClick = {
                    onDismiss()
                    onConfirm()
                },
                shapes = ButtonDefaults.shapes(),
                modifier = confirmModifier,
            ) { Text(confirmLabel) }
        },
        dismissButton = { TextButton(onClick = onDismiss, shapes = ButtonDefaults.shapes()) { Text(stringResource(R.string.action_cancel)) } },
    )
}
