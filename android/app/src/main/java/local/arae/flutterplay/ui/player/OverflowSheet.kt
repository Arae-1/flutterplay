// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.player

import local.arae.flutterplay.ui.common.rememberPressSource
import local.arae.flutterplay.ui.common.pressedKeyColor
import local.arae.flutterplay.ui.common.pressClickable
import local.arae.flutterplay.ui.common.SheetShape
import local.arae.flutterplay.ui.common.RowPressedRadius
import local.arae.flutterplay.ui.common.RowRadius
import local.arae.flutterplay.ui.common.PressToggleSurface
import local.arae.flutterplay.ui.common.PressSurface
import local.arae.flutterplay.ui.common.PressArea
import local.arae.flutterplay.ui.common.PressShapes
import androidx.annotation.DrawableRes
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import local.arae.flutterplay.ui.common.rememberOfflineGate
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import local.arae.flutterplay.FlutterplayApplication
import local.arae.flutterplay.R
import local.arae.flutterplay.core.MarkKind
import local.arae.flutterplay.core.PinKindView
import local.arae.flutterplay.ui.common.LocalSettings
import local.arae.flutterplay.ui.common.SongDetailsDialog
import local.arae.flutterplay.ui.common.rememberPinControl
import local.arae.flutterplay.ui.common.DIMMED_ALPHA
import local.arae.flutterplay.core.QueueRow
import local.arae.flutterplay.core.PlayerView
import local.arae.flutterplay.data.CoreSession

object OverflowTags {
    const val Sheet = "overflow-sheet"
    const val PrivateMode = "overflow-private-mode"
}

/** The overflow sheet of the player (ANDROID_DESIGN.md, section 7.10). */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun OverflowSheet(
    core: CoreSession,
    row: QueueRow,
    player: PlayerView,
    onDismiss: () -> Unit,
    onPickPlaylist: () -> Unit,
    onAlbum: () -> Unit,
    onArtist: () -> Unit,
    onEqualizer: () -> Unit = {},
    onBookmark: () -> Unit = {},
    onGroup: () -> Unit = {},
) {
    val colors = MaterialTheme.colorScheme
    var detailsOpen by remember { mutableStateOf(false) }
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        shape = SheetShape,
        containerColor = colors.surfaceContainerLow,
        modifier = Modifier.testTag(OverflowTags.Sheet),
    ) {
        // The rows are more than a small screen shows, so the content scrolls.
        Column(modifier = Modifier.verticalScroll(rememberScrollState()).padding(horizontal = 24.dp).padding(bottom = 16.dp)) {
            Row(modifier = Modifier.fillMaxWidth().padding(bottom = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(
                    text = row.song.title,
                    style = MaterialTheme.typography.titleMedium,
                    color = colors.onSurface,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
                Spacer(Modifier.width(16.dp))
                Text(
                    text = row.song.artistName,
                    style = MaterialTheme.typography.bodyLarge,
                    color = colors.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            SheetRow(
                icon = if (row.song.starred) R.drawable.ic_favorite else R.drawable.ic_favorite_outline,
                iconTint = if (row.song.starred) colors.primary else colors.onSurface,
                label = stringResource(R.string.overflow_favourite),
                onClick = { core.library.setFavourite(MarkKind.SONG, row.song.id, !row.song.starred) },
                toggle = Toggle(row.song.starred, Role.Checkbox),
            )
            SheetRow(icon = R.drawable.ic_star, label = stringResource(R.string.overflow_rating), onClick = null) {
                Row {
                    for (star in 1..5) {
                        val source = rememberPressSource()
                        val tint = if (star <= row.rating) colors.primary else colors.outlineVariant
                        PressArea(
                            source = source,
                            hit = Modifier.size(48.dp).pressClickable(source) {
                                // A tap on the active star takes the rating away.
                                core.library.setRating(row.song.id, if (star == row.rating) 0 else star)
                            },
                            visual = Modifier.size(48.dp),
                            shapes = PressShapes(24.dp, 14.dp),
                            color = tint.copy(alpha = 0f),
                            pressedColor = pressedKeyColor(tint),
                        ) {
                            Icon(
                                painterResource(R.drawable.ic_star),
                                contentDescription = stringResource(R.string.overflow_rating_star, star),
                                tint = tint,
                            )
                        }
                    }
                }
            }
            PlayModeRows(core, player)
            val app = LocalContext.current.applicationContext as FlutterplayApplication
            val privateMode = LocalSettings.current.privateMode
            SheetRow(
                icon = if (privateMode) R.drawable.ic_visibility_off else R.drawable.ic_visibility,
                label = stringResource(R.string.mode_private),
                onClick = { app.settings.update { it.copy(privateMode = !privateMode) } },
                toggle = Toggle(privateMode, Role.Switch),
                modifier = Modifier.testTag(OverflowTags.PrivateMode),
            ) {
                Switch(checked = privateMode, onCheckedChange = null)
            }
            SheetRow(
                icon = R.drawable.ic_queue_play_next,
                label = stringResource(R.string.mode_play_similar),
                onClick = { onDismiss(); core.playSimilar(row.song.id) },
                modifier = Modifier.testTag(PlayModeTags.PlaySimilar),
            )
            SheetRow(icon = R.drawable.ic_add, label = stringResource(R.string.song_add_to_playlist), onClick = onPickPlaylist)
            val offline by core.playableOnly.collectAsStateWithLifecycle()
            val offlineGate = rememberOfflineGate()
            SheetRow(
                icon = R.drawable.ic_bookmark,
                label = stringResource(R.string.overflow_bookmark_current),
                onClick = { offlineGate { onBookmark() } },
                dimmed = offline,
            )
            val pin = rememberPinControl(PinKindView.SONG, row.song.id)
            SheetRow(
                icon = R.drawable.ic_download,
                label = stringResource(R.string.pin_action),
                onClick = { pin.set(!pin.checked) },
                toggle = Toggle(pin.checked, Role.Switch),
                dimmed = pin.dimmed,
            ) {
                Switch(checked = pin.checked, onCheckedChange = null)
            }
            if (row.song.albumId.isNotEmpty()) {
                SheetRow(icon = R.drawable.ic_album, label = stringResource(R.string.song_go_to_album), onClick = onAlbum)
            }
            if (row.song.artistId.isNotEmpty()) {
                SheetRow(icon = R.drawable.ic_person, label = stringResource(R.string.song_go_to_artist), onClick = onArtist)
            }
            SheetRow(
                icon = R.drawable.ic_equalizer,
                label = stringResource(R.string.settings_equalizer),
                onClick = { onDismiss(); onEqualizer() },
            )
            SheetRow(
                icon = R.drawable.ic_group,
                label = stringResource(R.string.group_title),
                onClick = { onDismiss(); onGroup() },
            )
            SheetRow(
                icon = R.drawable.ic_info,
                label = stringResource(R.string.song_details),
                onClick = { detailsOpen = true },
            )
        }
    }
    if (detailsOpen) {
        SongDetailsDialog(core = core, songId = row.song.id, onDismiss = { detailsOpen = false })
    }
}

/** The state of a row that switches: the screen reader says it with the role. */
internal class Toggle(val on: Boolean, val role: Role)

@Composable
internal fun SheetRow(
    @DrawableRes icon: Int,
    label: String,
    onClick: (() -> Unit)?,
    iconTint: Color = MaterialTheme.colorScheme.onSurface,
    toggle: Toggle? = null,
    dimmed: Boolean = false,
    modifier: Modifier = Modifier,
    trailing: (@Composable () -> Unit)? = null,
) {
    val row = @Composable {
        Row(
            modifier = Modifier.fillMaxWidth().heightIn(min = 56.dp).alpha(if (dimmed) DIMMED_ALPHA else 1f),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(24.dp),
        ) {
            Icon(painterResource(icon), contentDescription = null, tint = iconTint)
            Text(
                text = label,
                style = MaterialTheme.typography.bodyLarge,
                color = MaterialTheme.colorScheme.onSurface,
                modifier = Modifier.weight(1f),
            )
            trailing?.invoke()
        }
    }
    when {
        onClick == null -> Box(modifier) { row() }
        toggle != null -> PressToggleSurface(
            checked = toggle.on,
            onCheckedChange = { onClick() },
            role = toggle.role,
            modifier = modifier.fillMaxWidth(),
            shapes = PressShapes(RowRadius, RowPressedRadius),
            contentAlignment = Alignment.CenterStart,
        ) { row() }
        else -> PressSurface(
            onClick = onClick,
            modifier = modifier.fillMaxWidth(),
            shapes = PressShapes(RowRadius, RowPressedRadius),
            contentAlignment = Alignment.CenterStart,
        ) { row() }
    }
}

/** Small dialog to enter an optional comment when bookmarking the current playback position. */
@Composable
fun BookmarkDialog(
    onDismiss: () -> Unit,
    onSave: (String) -> Unit,
) {
    var comment by remember { mutableStateOf("") }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.bookmark_dialog_title)) },
        text = {
            OutlinedTextField(
                value = comment,
                onValueChange = { comment = it },
                label = { Text(stringResource(R.string.bookmark_comment_hint)) },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
        },
        confirmButton = {
            TextButton(onClick = { onSave(comment.trim()) }) {
                Text(stringResource(R.string.action_save))
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) {
                Text(stringResource(R.string.action_cancel))
            }
        },
    )
}
