// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.common

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import local.arae.flutterplay.R
import local.arae.flutterplay.core.NoticeView
import local.arae.flutterplay.core.PinKindView
import local.arae.flutterplay.core.PinRow
import local.arae.flutterplay.data.pinDimmed

/**
 * The control "Available offline" of one item (OFFLINE_DESIGN.md, section 4.1). The check mark follows the tap at once. A pin that the
 * core refuses (a notice `PinFailed` of this item, or the notice that the app is offline) puts it back.
 */
@Stable
class PinControl internal constructor(
    /** The pin row of the item, or `null` while no pin exists. */
    val row: PinRow?,
    val checked: Boolean,
    /** True when a new pin cannot work now. The control stays active: a tap shows the message of the core. */
    val dimmed: Boolean,
    private val change: (Boolean) -> Unit,
) {
    fun set(on: Boolean) = change(on)
}

@Composable
fun rememberPinControl(kind: PinKindView, id: String): PinControl {
    val core = LocalCore.current
    val pins by core.pins.collectAsState()
    val offline by core.offline.collectAsState()
    val row = pins.firstOrNull { it.kind == kind && it.id == id }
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
    return PinControl(
        row = row,
        checked = checked,
        dimmed = pinDimmed(offline.kind, pinned = checked),
        change = { on ->
            requested = on
            if (on) core.library.pin(kind, id) else core.library.unpin(kind, id)
        },
    )
}

/** The dialog that asks before a pin of an album or a playlist goes (OFFLINE_DESIGN.md, section 4.1). */
@Composable
fun RemoveOfflineDialog(name: String, onConfirm: () -> Unit, onDismiss: () -> Unit) {
    ConfirmDialog(
        title = stringResource(R.string.remove_offline_title),
        text = stringResource(R.string.remove_offline_text, name),
        confirmLabel = stringResource(R.string.remove_offline_confirm),
        onConfirm = onConfirm,
        onDismiss = onDismiss,
        confirmModifier = Modifier.testTag(PinTags.RemoveConfirm),
    )
}

object PinTags {
    const val RemoveConfirm = "remove-offline-confirm"
}

/** The opacity of a control that is not available (the Material rule for disabled content). */
const val DIMMED_ALPHA = 0.38f

/**
 * The gate of a control that needs the server (OFFLINE_DESIGN.md, section 4.7). The control stays active in offline mode:
 * a tap shows the message "Not available in offline mode" and does not run the action.
 */
@Composable
fun rememberOfflineGate(): (action: () -> Unit) -> Unit {
    val core = LocalCore.current
    return remember(core) {
        { action ->
            if (core.playableOnly.value) core.postNotice(NoticeView.OfflineNotPossible) else action()
        }
    }
}
