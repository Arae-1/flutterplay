// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.group

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import local.arae.flutterplay.R
import local.arae.flutterplay.core.GroupRoleView
import local.arae.flutterplay.core.GroupStateView

/** Test tags for [GroupBar]. */
object GroupBarTags {
    const val Bar = "group-bar"
}

/**
 * Persistent in-group status bar shown in the global app chrome whenever the device is in a group
 * and not currently viewing the Group screen.
 */
@Composable
fun GroupBar(
    state: GroupStateView,
    onOpen: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val colors = MaterialTheme.colorScheme
    val container = if (state.reconnecting) colors.tertiaryContainer else colors.secondaryContainer
    val content = if (state.reconnecting) colors.onTertiaryContainer else colors.onSecondaryContainer
    val roleLabel = stringResource(
        if (state.role == GroupRoleView.HOST) R.string.group_role_host else R.string.group_role_member,
    )
    val statusText = if (state.reconnecting) {
        stringResource(R.string.group_reconnecting)
    } else {
        pluralStringResource(R.plurals.group_host_members, state.members.size, roleLabel, state.members.size)
    }
    val shape = RoundedCornerShape(20.dp)
    Row(
        modifier = modifier
            .fillMaxWidth()
            .padding(horizontal = 8.dp, vertical = 4.dp)
            .heightIn(min = 40.dp)
            .clip(shape)
            .background(container, shape)
            .clickable(onClick = onOpen)
            .padding(horizontal = 16.dp, vertical = 8.dp)
            .semantics { liveRegion = LiveRegionMode.Polite }
            .testTag(GroupBarTags.Bar),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(
            painter = painterResource(R.drawable.ic_group),
            contentDescription = null,
            tint = content,
            modifier = Modifier.size(18.dp),
        )
        Spacer(Modifier.width(8.dp))
        Text(
            text = state.groupName,
            style = MaterialTheme.typography.labelLarge,
            color = content,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
        )
        Spacer(Modifier.width(8.dp))
        Text(
            text = statusText,
            style = MaterialTheme.typography.labelMedium,
            color = content,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}
