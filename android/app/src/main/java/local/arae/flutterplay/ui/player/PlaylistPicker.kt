// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.player

import local.arae.flutterplay.ui.common.itemMotion
import local.arae.flutterplay.ui.common.SheetShape
import local.arae.flutterplay.ui.common.RowPressedRadius
import local.arae.flutterplay.ui.common.RowRadius
import local.arae.flutterplay.ui.common.PressShapes
import local.arae.flutterplay.ui.common.PressSurface
import androidx.compose.material3.ButtonDefaults
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import local.arae.flutterplay.R
import local.arae.flutterplay.core.ListFilter
import local.arae.flutterplay.core.PlaylistRow
import local.arae.flutterplay.data.CoreSession
import local.arae.flutterplay.ui.common.ScreenMargin

/** The playlists of the user, for the picker. A playlist of another user is read only, so the list leaves it out. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun PlaylistPicker(core: CoreSession, songIds: List<String>, onDismiss: () -> Unit) {
    var playlists by remember { mutableStateOf<List<PlaylistRow>>(emptyList()) }
    var naming by remember { mutableStateOf(false) }
    LaunchedEffect(core) {
        playlists = runCatching {
            core.library.playlists(ListFilter(ownPlaylistsOnly = true), 0, PLAYLIST_LIMIT).rows
                .filter { !it.isSmart && it.isTracksEditable }
        }.getOrDefault(emptyList())
    }
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        shape = SheetShape,
    ) {
        Text(
            text = stringResource(R.string.picker_title),
            style = MaterialTheme.typography.titleLarge,
            modifier = Modifier.padding(horizontal = ScreenMargin, vertical = 8.dp),
        )
        LazyColumn {
            item(key = "new") {
                PressSurface(
                    onClick = { naming = true },
                    modifier = Modifier.fillMaxWidth().heightIn(min = 56.dp),
                    shapes = PickerRowShapes,
                    contentAlignment = Alignment.CenterStart,
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth().padding(horizontal = ScreenMargin),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Icon(painterResource(R.drawable.ic_add), contentDescription = null, modifier = Modifier.size(24.dp))
                        Text(
                            text = stringResource(R.string.picker_new),
                            style = MaterialTheme.typography.bodyLarge,
                            modifier = Modifier.padding(start = 16.dp),
                        )
                    }
                }
            }
            items(playlists, key = { it.id }) { playlist ->
                PressSurface(
                    onClick = {
                        core.library.playlistAddSongs(playlist.id, songIds)
                        onDismiss()
                    },
                    modifier = itemMotion().fillMaxWidth().heightIn(min = 56.dp),
                    shapes = PickerRowShapes,
                    contentAlignment = Alignment.CenterStart,
                ) {
                    Text(
                        text = playlist.name,
                        style = MaterialTheme.typography.bodyLarge,
                        modifier = Modifier.padding(horizontal = ScreenMargin),
                    )
                }
            }
        }
    }
    if (naming) {
        NameDialog(
            title = stringResource(R.string.picker_new),
            confirmLabel = stringResource(R.string.action_create),
            onCancel = { naming = false },
            onConfirm = { name ->
                core.library.playlistCreate(name, songIds)
                naming = false
                onDismiss()
            },
        )
    }
}

/** The dialog that asks for the name of a playlist. [initial] is the name that the field shows first. */
@Composable
fun NameDialog(
    title: String,
    confirmLabel: String,
    onCancel: () -> Unit,
    onConfirm: (String) -> Unit,
    initial: String = "",
) {
    var name by remember { mutableStateOf(initial) }
    AlertDialog(
        onDismissRequest = onCancel,
        title = { Text(title) },
        text = {
            OutlinedTextField(
                value = name,
                onValueChange = { name = it },
                label = { Text(stringResource(R.string.picker_name)) },
                singleLine = true,
                keyboardOptions = KeyboardOptions.Default,
                modifier = Modifier.testTag(NameFieldTag),
            )
        },
        confirmButton = {
            TextButton(
                onClick = { onConfirm(name.trim()) },
                enabled = name.isNotBlank(),
                shapes = ButtonDefaults.shapes(),
                modifier = Modifier.testTag(NameConfirmTag),
            ) { Text(confirmLabel) }
        },
        dismissButton = { TextButton(onClick = onCancel, shapes = ButtonDefaults.shapes()) { Text(stringResource(R.string.action_cancel)) } },
    )
}

/** The test tags of the field and of the confirm button of [NameDialog]. */
const val NameFieldTag = "name-field"
const val NameConfirmTag = "name-confirm"

private const val PLAYLIST_LIMIT = 500

private val PickerRowShapes = PressShapes(RowRadius, RowPressedRadius)
