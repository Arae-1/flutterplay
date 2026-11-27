// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.detail

import androidx.compose.foundation.layout.size
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilledTonalIconToggleButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import local.arae.flutterplay.R
import local.arae.flutterplay.core.PinKindView
import local.arae.flutterplay.data.PinState
import local.arae.flutterplay.data.fraction
import local.arae.flutterplay.data.pinState
import local.arae.flutterplay.ui.common.DIMMED_ALPHA
import local.arae.flutterplay.ui.common.rememberPinControl
import local.arae.flutterplay.ui.common.LocalCore

private val ToggleShape = androidx.compose.foundation.shape.RoundedCornerShape(16.dp)
private val TogglePressedShape = androidx.compose.foundation.shape.RoundedCornerShape(10.dp)

/**
 * The toggle "Available offline" of an album or a playlist (OFFLINE_DESIGN.md, section 4.1). The logic is in [rememberPinControl].
 * The icon shows the state: a download arrow (no pin), a ring with the progress (files wait), a check (all files are on the device),
 * or a warning (a file failed).
 */
@Composable
fun PinToggle(kind: PinKindView, id: String) {
    val core = LocalCore.current
    val downloads by core.downloads.collectAsState()
    val pin = rememberPinControl(kind, id)
    val state = pinState(pin.row, downloads)
    val checked = pin.checked
    val description = when {
        !checked -> R.string.pin_off
        state == PinState.Downloading -> R.string.pin_downloading
        state == PinState.Waiting -> R.string.pin_waiting
        state == PinState.WaitingForWifi -> R.string.pin_waiting_wifi
        state == PinState.Failed -> R.string.pin_failed
        else -> R.string.pin_ready
    }
    val stateText = stringResource(description)
    FilledTonalIconToggleButton(
        checked = checked,
        onCheckedChange = pin::set,
        shapes = IconButtonDefaults.toggleableShapes(shape = ToggleShape, pressedShape = TogglePressedShape, checkedShape = ToggleShape),
        colors = IconButtonDefaults.filledTonalIconToggleButtonColors(
            checkedContainerColor = MaterialTheme.colorScheme.secondaryContainer,
            checkedContentColor = MaterialTheme.colorScheme.onSecondaryContainer,
        ),
        modifier = Modifier.size(56.dp).alpha(if (pin.dimmed) DIMMED_ALPHA else 1f).semantics { stateDescription = stateText },
    ) {
        when {
            checked && pin.row != null && (state == PinState.Downloading || state == PinState.Waiting || state == PinState.WaitingForWifi) ->
                CircularProgressIndicator(progress = { pin.row.fraction() }, modifier = Modifier.size(24.dp), strokeWidth = 3.dp)
            checked && state == PinState.Failed -> Icon(painterResource(R.drawable.ic_warning), contentDescription = stringResource(R.string.pin_action))
            checked && state == PinState.Ready -> Icon(painterResource(R.drawable.ic_check_circle), contentDescription = stringResource(R.string.pin_action))
            else -> Icon(painterResource(R.drawable.ic_download), contentDescription = stringResource(R.string.pin_action))
        }
    }
}
