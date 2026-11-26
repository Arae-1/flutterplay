// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay.ui.player

import local.arae.araeplay.ui.common.rememberPressSource
import local.arae.araeplay.ui.common.pressedKeyColor
import local.arae.araeplay.ui.common.pressClickable
import local.arae.araeplay.ui.common.SheetShape
import local.arae.araeplay.ui.common.RowPressedRadius
import local.arae.araeplay.ui.common.RowRadius
import local.arae.araeplay.ui.common.PressToggleSurface
import local.arae.araeplay.ui.common.PressSurface
import local.arae.araeplay.ui.common.PressArea
import local.arae.araeplay.ui.common.PressShapes
import androidx.annotation.DrawableRes
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import local.arae.araeplay.R
import local.arae.araeplay.core.MarkKind
import local.arae.araeplay.core.PinKindView
import local.arae.araeplay.ui.common.rememberPinControl
import local.arae.araeplay.ui.common.DIMMED_ALPHA
import local.arae.araeplay.core.QueueRow
import local.arae.araeplay.core.RepeatView
import local.arae.araeplay.data.CoreSession

object OverflowTags {
    const val Sheet = "overflow-sheet"
}

/** The overflow sheet of the player (ANDROID_DESIGN.md, section 7.10). */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun OverflowSheet(
    core: CoreSession,
    row: QueueRow,
    shuffle: Boolean,
    repeat: RepeatView,
    onDismiss: () -> Unit,
    onPickPlaylist: () -> Unit,
    onAlbum: () -> Unit,
    onArtist: () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        shape = SheetShape,
        containerColor = colors.surfaceContainerLow,
        modifier = Modifier.testTag(OverflowTags.Sheet),
    ) {
        Column(modifier = Modifier.padding(horizontal = 24.dp).padding(bottom = 16.dp)) {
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
            SheetRow(
                icon = R.drawable.ic_shuffle,
                label = stringResource(R.string.overflow_shuffle),
                onClick = { core.library.setShuffle(!shuffle) },
                toggle = Toggle(shuffle, Role.Switch),
            ) {
                Switch(checked = shuffle, onCheckedChange = null)
            }
            SheetRow(
                icon = if (repeat == RepeatView.ONE) R.drawable.ic_repeat_one else R.drawable.ic_repeat,
                label = stringResource(R.string.overflow_repeat),
                onClick = { core.library.setRepeat(repeat.next()) },
            ) {
                Text(
                    text = stringResource(
                        when (repeat) {
                            RepeatView.OFF -> R.string.repeat_off
                            RepeatView.ALL -> R.string.repeat_all
                            RepeatView.ONE -> R.string.repeat_one
                        },
                    ),
                    style = MaterialTheme.typography.bodyLarge,
                    color = colors.onSurfaceVariant,
                )
            }
            SheetRow(icon = R.drawable.ic_add, label = stringResource(R.string.song_add_to_playlist), onClick = onPickPlaylist)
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
            SheetRow(icon = R.drawable.ic_album, label = stringResource(R.string.song_go_to_album), onClick = onAlbum)
            SheetRow(icon = R.drawable.ic_person, label = stringResource(R.string.song_go_to_artist), onClick = onArtist)
        }
    }
}

/** The state of a row that switches: the screen reader says it with the role. */
private class Toggle(val on: Boolean, val role: Role)

@Composable
private fun SheetRow(
    @DrawableRes icon: Int,
    label: String,
    onClick: (() -> Unit)?,
    iconTint: Color = MaterialTheme.colorScheme.onSurface,
    toggle: Toggle? = null,
    dimmed: Boolean = false,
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
        onClick == null -> row()
        toggle != null -> PressToggleSurface(
            checked = toggle.on,
            onCheckedChange = { onClick() },
            role = toggle.role,
            modifier = Modifier.fillMaxWidth(),
            shapes = PressShapes(RowRadius, RowPressedRadius),
            contentAlignment = Alignment.CenterStart,
        ) { row() }
        else -> PressSurface(
            onClick = onClick,
            modifier = Modifier.fillMaxWidth(),
            shapes = PressShapes(RowRadius, RowPressedRadius),
            contentAlignment = Alignment.CenterStart,
        ) { row() }
    }
}
