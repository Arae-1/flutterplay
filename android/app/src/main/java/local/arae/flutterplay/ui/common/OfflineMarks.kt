// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.common

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.runtime.collectAsState
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import local.arae.flutterplay.R
import local.arae.flutterplay.core.PinKindView
import local.arae.flutterplay.data.OfflineMark
import local.arae.flutterplay.data.PinState
import local.arae.flutterplay.data.pinMark
import local.arae.flutterplay.data.songMark

/** The size of a state icon in a row (OFFLINE_DESIGN.md, section 6). */
val OfflineIconSize = 16.dp

/** The size of the badge on an album cover, and its distance from the edges of the cover. */
val OfflineBadgeSize = 24.dp
val OfflineBadgeInset = 8.dp

/** The text for a screen reader (OFFLINE_DESIGN.md, section 4.2). */
@Composable
fun offlineStateText(state: PinState): String = stringResource(
    when (state) {
        PinState.None -> R.string.pin_off
        PinState.Waiting -> R.string.pin_waiting
        PinState.WaitingForWifi -> R.string.pin_waiting_wifi
        PinState.Downloading -> R.string.pin_downloading
        PinState.Ready -> R.string.pin_ready
        PinState.Failed -> R.string.pin_failed
    },
)

/**
 * The state icon of an item (OFFLINE_DESIGN.md, section 4.2). The shape tells the state, so the colour is not the only sign.
 * A ring that loads shows its progress, and a ring with no known progress shows an empty track: the icon never animates by itself.
 */
@Composable
fun OfflineStateIcon(mark: OfflineMark, modifier: Modifier = Modifier, size: Dp = OfflineIconSize) {
    val colors = MaterialTheme.colorScheme
    val description = offlineStateText(mark.state)
    val described = modifier.size(size).semantics { contentDescription = description }
    when (mark.state) {
        PinState.Downloading -> CircularProgressIndicator(
            progress = { mark.progress ?: 0f },
            modifier = described,
            color = colors.primary,
            trackColor = colors.surfaceContainerHighest,
            strokeWidth = 2.dp,
        )
        PinState.Ready -> Icon(painterResource(R.drawable.ic_check_circle), contentDescription = null, tint = colors.primary, modifier = described)
        PinState.Failed -> Icon(painterResource(R.drawable.ic_error_circle), contentDescription = null, tint = colors.error, modifier = described)
        PinState.WaitingForWifi ->
            Icon(painterResource(R.drawable.ic_download_wifi), contentDescription = null, tint = LocalContentColor.current, modifier = described)
        PinState.Waiting, PinState.None ->
            Icon(painterResource(R.drawable.ic_download), contentDescription = null, tint = LocalContentColor.current, modifier = described)
    }
}

/** The mark of a song, or `null` when no pin needs it. A row recomposes only when its own mark changes. */
@Composable
fun rememberSongMark(songId: String): OfflineMark? {
    val core = LocalCore.current
    val states = core.songStates.collectAsState()
    val downloads = core.downloads.collectAsState()
    return remember(songId) { derivedStateOf { songMark(states.value[songId], songId, downloads.value) } }.value
}

/** The mark of the pin of an album or a playlist, or `null` when the item has no pin. */
@Composable
fun rememberPinMark(kind: PinKindView, id: String): OfflineMark? {
    val core = LocalCore.current
    val pins = core.pinMap.collectAsState()
    val downloads = core.downloads.collectAsState()
    return remember(kind, id) { derivedStateOf { pinMark(pins.value[kind to id], downloads.value) } }.value
}

/** The badge in the corner of an album cover: a circle with the state icon. */
@Composable
fun OfflineBadge(mark: OfflineMark, modifier: Modifier = Modifier) {
    Box(
        modifier = modifier
            .size(OfflineBadgeSize)
            .background(MaterialTheme.colorScheme.surfaceContainerHighest.copy(alpha = BADGE_ALPHA), CircleShape),
        contentAlignment = Alignment.Center,
    ) {
        OfflineStateIcon(mark)
    }
}

private const val BADGE_ALPHA = 0.9f

/** True while the pin of the song exists. A menu reads it when it draws its check mark. */
@Composable
fun rememberSongPinned(songId: String): Boolean {
    val pins = LocalCore.current.pinMap.collectAsState()
    return remember(songId) { derivedStateOf { (PinKindView.SONG to songId) in pins.value } }.value
}

/** The colour of a badge circle, for the contrast test. */
fun badgeColor(surfaceContainerHighest: Color, surface: Color): Color =
    surfaceContainerHighest.copy(alpha = BADGE_ALPHA).compositeOver(surface)
