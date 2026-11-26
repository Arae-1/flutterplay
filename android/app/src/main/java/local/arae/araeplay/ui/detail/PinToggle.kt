// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay.ui.detail

import androidx.compose.foundation.layout.size
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilledTonalIconToggleButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import local.arae.araeplay.R
import local.arae.araeplay.core.NoticeView
import local.arae.araeplay.core.PinKindView
import local.arae.araeplay.data.PinState
import local.arae.araeplay.data.fraction
import local.arae.araeplay.data.pinState
import local.arae.araeplay.ui.common.LocalCore

private val ToggleShape = androidx.compose.foundation.shape.RoundedCornerShape(16.dp)
private val TogglePressedShape = androidx.compose.foundation.shape.RoundedCornerShape(10.dp)

/**
 * The toggle "Available offline" of an album or a playlist (OFFLINE_DESIGN.md, section 4.1). The check mark follows the tap at once.
 * A pin that the core refuses (a notice `PinFailed` of this item, or the notice that the app is offline) puts it back.
 * The icon shows the state: a download arrow (no pin), a ring with the progress (files wait), a check (all files are on the device),
 * or a warning (a file failed).
 */
@Composable
fun PinToggle(kind: PinKindView, id: String) {
    val core = LocalCore.current
    val pins by core.pins.collectAsState()
    val downloads by core.downloads.collectAsState()
    val row = pins.firstOrNull { it.kind == kind && it.id == id }
    val state = pinState(row, downloads)
    // The choice of the user until the pins show it.
    var requested by remember(kind, id) { mutableStateOf<Boolean?>(null) }
    LaunchedEffect(row != null) { if (requested == (row != null)) requested = null }
    LaunchedEffect(kind, id) {
        core.notices.collect { notice ->
            val refused = notice is NoticeView.OfflineNotPossible || notice is NoticeView.PinFailed && notice.kind == kind && notice.id == id
            if (refused) requested = null
        }
    }
    val checked = requested ?: (row != null)
    val description = when {
        !checked -> R.string.pin_off
        state == PinState.Downloading -> R.string.pin_downloading
        state == PinState.Waiting -> R.string.pin_waiting
        state == PinState.Failed -> R.string.pin_failed
        else -> R.string.pin_ready
    }
    val stateText = stringResource(description)
    FilledTonalIconToggleButton(
        checked = checked,
        onCheckedChange = { on ->
            requested = on
            if (on) core.library.pin(kind, id) else core.library.unpin(kind, id)
        },
        shapes = IconButtonDefaults.toggleableShapes(shape = ToggleShape, pressedShape = TogglePressedShape, checkedShape = ToggleShape),
        colors = IconButtonDefaults.filledTonalIconToggleButtonColors(
            checkedContainerColor = MaterialTheme.colorScheme.secondaryContainer,
            checkedContentColor = MaterialTheme.colorScheme.onSecondaryContainer,
        ),
        modifier = Modifier.size(56.dp).semantics { stateDescription = stateText },
    ) {
        when {
            checked && row != null && (state == PinState.Downloading || state == PinState.Waiting) ->
                CircularProgressIndicator(progress = { row.fraction() }, modifier = Modifier.size(24.dp), strokeWidth = 3.dp)
            checked && state == PinState.Failed -> Icon(painterResource(R.drawable.ic_warning), contentDescription = stringResource(R.string.pin_action))
            checked && state == PinState.Ready -> Icon(painterResource(R.drawable.ic_check_circle), contentDescription = stringResource(R.string.pin_action))
            else -> Icon(painterResource(R.drawable.ic_download), contentDescription = stringResource(R.string.pin_action))
        }
    }
}
