// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.common

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import local.arae.flutterplay.R
import local.arae.flutterplay.core.OfflineKindView
import local.arae.flutterplay.core.OfflineView

/** The tags of the offline bar. */
object OfflineBarTags {
    const val Bar = "offline-bar"
    const val GoOnline = "offline-go-online"
}

/**
 * The bar of the offline mode (OFFLINE_DESIGN.md, section 4.5). It is a state, not a message: it has no close button.
 * A tap on the text opens the screen "Downloads". [onGoOnline] leaves the offline mode.
 */
@Composable
fun OfflineBar(offline: OfflineView, pendingWrites: Int, onOpen: () -> Unit, onGoOnline: () -> Unit, modifier: Modifier = Modifier) {
    val colors = MaterialTheme.colorScheme
    val manual = offline.kind == OfflineKindView.MANUAL
    val container = if (manual) colors.tertiaryContainer else colors.errorContainer
    val content = if (manual) colors.onTertiaryContainer else colors.onErrorContainer
    val first = stringResource(if (manual) R.string.offline_bar_manual else R.string.offline_bar_auto)
    val text = if (pendingWrites > 0) "$first ${pluralStringResource(R.plurals.offline_bar_writes, pendingWrites, pendingWrites)}" else first
    Row(
        modifier = modifier
            .fillMaxWidth()
            .padding(horizontal = 8.dp, vertical = 4.dp)
            .heightIn(min = 40.dp)
            .background(container, RoundedCornerShape(20.dp))
            .semantics { liveRegion = LiveRegionMode.Polite }
            .testTag(OfflineBarTags.Bar),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = text,
            style = MaterialTheme.typography.labelLarge,
            color = content,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f).clickable(onClick = onOpen).padding(start = 16.dp, top = 8.dp, bottom = 8.dp),
        )
        TextButton(
            onClick = onGoOnline,
            enabled = !offline.probing,
            shapes = ButtonDefaults.shapes(),
            modifier = Modifier.testTag(OfflineBarTags.GoOnline),
        ) {
            Text(
                text = stringResource(if (offline.probing) R.string.offline_connecting else R.string.offline_go_online),
                color = if (offline.probing) content.copy(alpha = DIMMED_ALPHA) else content,
            )
        }
    }
}
