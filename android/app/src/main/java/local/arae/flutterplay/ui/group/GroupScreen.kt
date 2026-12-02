// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.group

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.net.ConnectivityManager
import android.provider.Settings
import java.net.Inet4Address
import java.net.NetworkInterface
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.expandVertically
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import local.arae.flutterplay.R
import local.arae.flutterplay.core.GroupMemberView
import local.arae.flutterplay.core.GroupModeView
import local.arae.flutterplay.core.GroupRoleView
import local.arae.flutterplay.core.GroupStateView
import local.arae.flutterplay.core.GroupSuggestionView
import local.arae.flutterplay.core.OfflineKindView
import local.arae.flutterplay.data.CoreSession

private const val OFFSET_STEP_MS = 5
private const val OFFSET_MIN_MS = -500
private const val OFFSET_MAX_MS = 500
private const val HOST_MEMBER_ID = 0u

/**
 * Full-screen group session screen (GROUP_LISTENING_DESIGN.md, section 6.3 - 6.6).
 */
@Composable
fun GroupScreen(
    core: CoreSession,
    onBack: () -> Unit,
) {
    val groupState by core.group.collectAsStateWithLifecycle()
    val offline by core.offline.collectAsStateWithLifecycle()
    val session by core.session.collectAsStateWithLifecycle()
    val state = groupState
    val resources = LocalResources.current
    val context = LocalContext.current
    val colors = MaterialTheme.colorScheme

    var modeMenuOpen by remember { mutableStateOf(false) }
    var confirmEndOpen by remember { mutableStateOf(false) }
    var memberToRemove by remember { mutableStateOf<GroupMemberView?>(null) }
    var startGroupOpen by rememberSaveable { mutableStateOf(false) }
    var joinGroupOpen by rememberSaveable { mutableStateOf(false) }
    var wasInGroup by rememberSaveable { mutableStateOf(state?.inGroup == true) }

    LaunchedEffect(state?.inGroup) {
        if (state?.inGroup == true) {
            wasInGroup = true
        } else if (wasInGroup && state != null && !state.inGroup) {
            wasInGroup = false
            onBack()
        }
    }

    if (state == null || !state.inGroup) {
        val available = state?.available ?: (offline.kind == OfflineKindView.ONLINE)
        val defaultUserName = session?.userName.orEmpty()
        GroupEmptyScreen(
            available = available,
            onBack = onBack,
            onStartGroup = { startGroupOpen = true },
            onJoinGroup = { joinGroupOpen = true },
        )
        if (startGroupOpen) {
            StartGroupSheet(
                core = core,
                defaultUserName = defaultUserName,
                available = available,
                onDismiss = { startGroupOpen = false },
                onStarted = {},
            )
        }
        if (joinGroupOpen) {
            JoinGroupSheet(
                core = core,
                defaultUserName = defaultUserName,
                onDismiss = { joinGroupOpen = false },
                onJoined = {},
            )
        }
        return
    }

    val isHost = state.role == GroupRoleView.HOST
    val roleLabel = stringResource(if (isHost) R.string.group_role_host else R.string.group_role_member)
    val metaLine = if (state.reconnecting) {
        stringResource(R.string.group_reconnecting)
    } else {
        pluralStringResource(R.plurals.group_host_members, state.members.size, roleLabel, state.members.size)
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(colors.surface)
            .statusBarsPadding()
            .navigationBarsPadding(),
    ) {
        // 48 dp top bar (GROUP_LISTENING_DESIGN.md, section 10).
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .height(48.dp)
                .padding(horizontal = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            IconButton(onClick = onBack) {
                Icon(
                    painter = painterResource(R.drawable.ic_arrow_back),
                    contentDescription = stringResource(R.string.action_back),
                    tint = colors.onSurface,
                )
            }
        }

        GroupReconnectBanner(visible = state.reconnecting)

        LazyColumn(
            modifier = Modifier
                .weight(1f)
                .fillMaxWidth()
                .padding(horizontal = 24.dp),
        ) {
            item {
                Text(
                    text = state.groupName,
                    style = MaterialTheme.typography.headlineMedium,
                    color = colors.onSurface,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
                Spacer(Modifier.height(4.dp))
                Text(
                    text = metaLine,
                    style = MaterialTheme.typography.bodyMedium,
                    color = colors.onSurfaceVariant,
                )
                if (state.otherServerSuspected) {
                    Spacer(Modifier.height(8.dp))
                    Text(
                        text = stringResource(R.string.group_other_server),
                        style = MaterialTheme.typography.bodyMedium,
                        color = colors.error,
                    )
                }
                Spacer(Modifier.height(12.dp))
                Box {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .heightIn(min = 48.dp)
                            .then(
                                if (isHost) {
                                    Modifier.clickable { modeMenuOpen = true }
                                } else {
                                    Modifier
                                },
                            )
                            .padding(vertical = 8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        Text(
                            text = stringResource(R.string.group_mode_label),
                            style = MaterialTheme.typography.bodyLarge,
                            color = colors.onSurface,
                        )
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Text(
                                text = state.mode.label(resources),
                                style = MaterialTheme.typography.bodyMedium,
                                color = colors.onSurfaceVariant,
                            )
                            if (isHost) {
                                Spacer(Modifier.width(4.dp))
                                Icon(
                                    painter = painterResource(R.drawable.ic_keyboard_arrow_down),
                                    contentDescription = null,
                                    tint = colors.onSurfaceVariant,
                                    modifier = Modifier.size(20.dp),
                                )
                            }
                        }
                    }
                    if (isHost) {
                        DropdownMenu(
                            expanded = modeMenuOpen,
                            onDismissRequest = { modeMenuOpen = false },
                        ) {
                            DropdownMenuItem(
                                text = { Text(stringResource(R.string.group_mode_equal)) },
                                onClick = {
                                    modeMenuOpen = false
                                    core.groupSetMode(GroupModeView.EQUAL)
                                },
                            )
                            DropdownMenuItem(
                                text = { Text(stringResource(R.string.group_mode_host_controls)) },
                                onClick = {
                                    modeMenuOpen = false
                                    core.groupSetMode(GroupModeView.HOST_CONTROL)
                                },
                            )
                        }
                    }
                }
            }

            item {
                Spacer(Modifier.height(24.dp))
                Text(
                    text = stringResource(R.string.group_section_members),
                    style = MaterialTheme.typography.titleLarge,
                    color = colors.onSurface,
                )
                Spacer(Modifier.height(8.dp))
            }

            if (isHost && state.joinKey.isNotEmpty()) {
                item {
                    JoinKeyRow(
                        joinKey = state.joinKey,
                        onCopy = {
                            val clipboard = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
                            clipboard?.setPrimaryClip(ClipData.newPlainText("Join key", state.joinKey))
                            core.postMessage(resources.getString(R.string.group_join_key_copied))
                        },
                    )
                }
            }

            if (isHost && state.port > 0u) {
                item {
                    val localIp = remember(state.port) { resolveLocalIpv4Address(context) }
                    val displayAddress = if (localIp != null) "$localIp:${state.port}" else ":${state.port}"
                    AddressRow(
                        address = displayAddress,
                        onCopy = {
                            val clipboard = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
                            clipboard?.setPrimaryClip(ClipData.newPlainText("Group address", displayAddress))
                            core.postMessage(resources.getString(R.string.group_host_address_copied))
                        },
                    )
                }
            } else if (!isHost && !state.hostAddress.isNullOrBlank() && state.port > 0u) {
                item {
                    AddressRow(
                        address = "${state.hostAddress}:${state.port}",
                        onCopy = null,
                    )
                }
            }

            items(state.members, key = { it.memberId.toLong() }) { member ->
                MemberRow(
                    member = member,
                    isSelf = member.memberId == state.selfId,
                    canRemove = isHost && member.memberId != HOST_MEMBER_ID,
                    onRemove = { memberToRemove = member },
                    modifier = Modifier.animateItem(),
                )
            }

            if (state.mode == GroupModeView.HOST_CONTROL && state.suggestions.isNotEmpty()) {
                item {
                    Spacer(Modifier.height(24.dp))
                    Text(
                        text = stringResource(R.string.group_section_suggestions),
                        style = MaterialTheme.typography.titleLarge,
                        color = colors.onSurface,
                    )
                    Spacer(Modifier.height(8.dp))
                }
                items(state.suggestions, key = { it.suggestionId.toLong() }) { suggestion ->
                    SuggestionRow(
                        suggestion = suggestion,
                        isHost = isHost,
                        isOwn = suggestion.memberId == state.selfId,
                        onAccept = { core.groupAccept(suggestion.suggestionId, atEnd = true) },
                        onReject = { core.groupReject(suggestion.suggestionId) },
                        onWithdraw = { core.groupWithdraw(suggestion.suggestionId) },
                    )
                }
            }

            item {
                Spacer(Modifier.height(24.dp))
                Text(
                    text = stringResource(R.string.group_section_this_device),
                    style = MaterialTheme.typography.titleLarge,
                    color = colors.onSurface,
                )
                Spacer(Modifier.height(8.dp))
                ThisDeviceSection(
                    state = state,
                    onMuteChange = { core.groupSetMute(it) },
                    onOffsetChange = { core.groupSetLatencyOffset(it) },
                )
                Spacer(Modifier.height(24.dp))
            }
        }

        Box(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 24.dp, vertical = 16.dp),
        ) {
            if (isHost) {
                Button(
                    onClick = { confirmEndOpen = true },
                    colors = ButtonDefaults.buttonColors(
                        containerColor = colors.error,
                        contentColor = colors.onError,
                    ),
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(56.dp),
                ) {
                    Text(stringResource(R.string.group_end_button))
                }
            } else {
                OutlinedButton(
                    onClick = {
                        wasInGroup = false
                        core.groupLeave()
                        core.postMessage(resources.getString(R.string.group_you_left))
                        onBack()
                    },
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(56.dp),
                ) {
                    Text(stringResource(R.string.group_leave_button))
                }
            }
        }
    }

    if (confirmEndOpen) {
        AlertDialog(
            onDismissRequest = { confirmEndOpen = false },
            title = { Text(stringResource(R.string.group_end_dialog_title)) },
            text = { Text(stringResource(R.string.group_end_dialog_body)) },
            confirmButton = {
                Button(
                    onClick = {
                        confirmEndOpen = false
                        wasInGroup = false
                        core.groupLeave()
                        onBack()
                    },
                    colors = ButtonDefaults.buttonColors(
                        containerColor = colors.error,
                        contentColor = colors.onError,
                    ),
                ) {
                    Text(stringResource(R.string.group_end_button))
                }
            },
            dismissButton = {
                TextButton(onClick = { confirmEndOpen = false }) {
                    Text(stringResource(R.string.action_cancel))
                }
            },
        )
    }

    memberToRemove?.let { target ->
        AlertDialog(
            onDismissRequest = { memberToRemove = null },
            title = { Text(stringResource(R.string.group_remove_title, target.name)) },
            text = { Text(stringResource(R.string.group_remove_body)) },
            confirmButton = {
                Button(
                    onClick = {
                        val name = target.name
                        memberToRemove = null
                        core.groupKick(target.memberId)
                        core.postMessage(resources.getString(R.string.group_member_removed, name))
                    },
                    colors = ButtonDefaults.buttonColors(
                        containerColor = colors.error,
                        contentColor = colors.onError,
                    ),
                ) {
                    Text(stringResource(R.string.group_remove_action))
                }
            },
            dismissButton = {
                TextButton(onClick = { memberToRemove = null }) {
                    Text(stringResource(R.string.action_cancel))
                }
            },
        )
    }
}

@Composable
private fun GroupEmptyScreen(
    available: Boolean,
    onBack: () -> Unit,
    onStartGroup: () -> Unit,
    onJoinGroup: () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(colors.surface)
            .statusBarsPadding()
            .navigationBarsPadding(),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .height(48.dp)
                .padding(horizontal = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            IconButton(onClick = onBack) {
                Icon(
                    painter = painterResource(R.drawable.ic_arrow_back),
                    contentDescription = stringResource(R.string.action_back),
                    tint = colors.onSurface,
                )
            }
        }
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 24.dp),
        ) {
            Text(
                text = stringResource(R.string.group_title),
                style = MaterialTheme.typography.headlineMedium,
                color = colors.onSurface,
            )
            Spacer(Modifier.height(24.dp))
            Button(
                onClick = onStartGroup,
                enabled = available,
                modifier = Modifier
                    .fillMaxWidth()
                    .height(56.dp),
            ) {
                Icon(
                    painter = painterResource(R.drawable.ic_add),
                    contentDescription = null,
                    modifier = Modifier.size(20.dp),
                )
                Spacer(Modifier.width(8.dp))
                Text(stringResource(R.string.group_start))
            }
            Spacer(Modifier.height(12.dp))
            FilledTonalButton(
                onClick = onJoinGroup,
                enabled = available,
                modifier = Modifier
                    .fillMaxWidth()
                    .height(56.dp),
            ) {
                Icon(
                    painter = painterResource(R.drawable.ic_group),
                    contentDescription = null,
                    modifier = Modifier.size(20.dp),
                )
                Spacer(Modifier.width(8.dp))
                Text(stringResource(R.string.group_join))
            }
            if (!available) {
                Spacer(Modifier.height(16.dp))
                Text(
                    text = stringResource(R.string.group_offline_unavailable),
                    style = MaterialTheme.typography.bodyMedium,
                    color = colors.onSurfaceVariant,
                )
            }
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun GroupReconnectBanner(visible: Boolean, modifier: Modifier = Modifier) {
    val colors = MaterialTheme.colorScheme
    val context = LocalContext.current
    val reducedMotion = remember(context) {
        Settings.Global.getFloat(context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f
    }
    AnimatedVisibility(
        visible = visible,
        enter = if (reducedMotion) EnterTransition.None else expandVertically(expandFrom = Alignment.Top),
        exit = if (reducedMotion) ExitTransition.None else shrinkVertically(shrinkTowards = Alignment.Top),
        modifier = modifier,
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .height(40.dp)
                .background(colors.tertiaryContainer)
                .padding(horizontal = 24.dp)
                .semantics { liveRegion = LiveRegionMode.Polite },
            verticalAlignment = Alignment.CenterVertically,
        ) {
            LoadingIndicator(
                color = colors.onTertiaryContainer,
                modifier = Modifier.size(18.dp),
            )
            Spacer(Modifier.width(12.dp))
            Text(
                text = stringResource(R.string.group_reconnecting),
                style = MaterialTheme.typography.bodyMedium,
                color = colors.onTertiaryContainer,
            )
        }
    }
}

@Composable
private fun JoinKeyRow(joinKey: String, onCopy: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 56.dp)
            .padding(vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        Column {
            Text(
                text = stringResource(R.string.group_join_key_label),
                style = MaterialTheme.typography.bodyMedium,
                color = colors.onSurfaceVariant,
            )
            Text(
                text = joinKey,
                style = MaterialTheme.typography.titleMedium.copy(fontFamily = FontFamily.Monospace),
                color = colors.onSurface,
            )
        }
        TextButton(onClick = onCopy) {
            Text(stringResource(R.string.group_copy))
        }
    }
}

@Composable
private fun AddressRow(address: String, onCopy: (() -> Unit)?) {
    val colors = MaterialTheme.colorScheme
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 56.dp)
            .padding(vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = stringResource(R.string.group_address_label),
                style = MaterialTheme.typography.bodyMedium,
                color = colors.onSurfaceVariant,
            )
            Text(
                text = address,
                style = MaterialTheme.typography.titleMedium.copy(fontFamily = FontFamily.Monospace),
                color = colors.onSurface,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        if (onCopy != null) {
            TextButton(onClick = onCopy) {
                Text(stringResource(R.string.group_copy))
            }
        }
    }
}

private fun resolveLocalIpv4Address(context: Context): String? {
    val cm = context.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager
    val linkProps = cm?.activeNetwork?.let(cm::getLinkProperties)
    val linkIpv4 = linkProps?.linkAddresses
        ?.map { it.address }
        ?.firstOrNull { it is Inet4Address && !it.isLoopbackAddress && it.isSiteLocalAddress }
        ?: linkProps?.linkAddresses
            ?.map { it.address }
            ?.firstOrNull { it is Inet4Address && !it.isLoopbackAddress }
    if (linkIpv4 != null) return linkIpv4.hostAddress

    return runCatching {
        val addrs = NetworkInterface.getNetworkInterfaces()
            ?.toList()
            .orEmpty()
            .filter { it.isUp && !it.isLoopback }
            .flatMap { it.inetAddresses.toList() }
            .filterIsInstance<Inet4Address>()
            .filter { !it.isLoopbackAddress }
        (addrs.firstOrNull { it.isSiteLocalAddress } ?: addrs.firstOrNull())?.hostAddress
    }.getOrNull()
}

@Composable
private fun MemberRow(
    member: GroupMemberView,
    isSelf: Boolean,
    canRemove: Boolean,
    onRemove: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val colors = MaterialTheme.colorScheme
    val isHost = member.memberId == HOST_MEMBER_ID
    val roleText = when {
        isHost && isSelf -> stringResource(R.string.group_role_host_you)
        isHost -> stringResource(R.string.group_role_host)
        isSelf -> stringResource(R.string.group_role_you)
        else -> null
    }
    var menuOpen by remember { mutableStateOf(false) }

    Row(
        modifier = modifier
            .fillMaxWidth()
            .heightIn(min = if (roleText != null) 72.dp else 56.dp)
            .padding(vertical = 8.dp)
            .semantics(mergeDescendants = true) {},
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            modifier = Modifier
                .size(40.dp)
                .clip(CircleShape)
                .background(colors.tertiaryContainer),
            contentAlignment = Alignment.Center,
        ) {
            Text(
                text = member.name.trim().firstOrNull()?.uppercaseChar()?.toString() ?: "?",
                style = MaterialTheme.typography.titleMedium,
                color = colors.onTertiaryContainer,
            )
        }
        Spacer(Modifier.width(16.dp))
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = member.name,
                style = MaterialTheme.typography.bodyLarge,
                color = colors.onSurface,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
            if (roleText != null) {
                Text(
                    text = roleText,
                    style = MaterialTheme.typography.bodyMedium,
                    color = if (isHost) colors.primary else colors.onSurfaceVariant,
                )
            }
        }
        if (canRemove) {
            Box {
                IconButton(onClick = { menuOpen = true }) {
                    Icon(
                        painter = painterResource(R.drawable.ic_more_vert),
                        contentDescription = stringResource(R.string.group_remove_action),
                        tint = colors.onSurfaceVariant,
                    )
                }
                DropdownMenu(
                    expanded = menuOpen,
                    onDismissRequest = { menuOpen = false },
                ) {
                    DropdownMenuItem(
                        text = { Text(stringResource(R.string.group_remove_action)) },
                        onClick = {
                            menuOpen = false
                            onRemove()
                        },
                    )
                }
            }
        }
    }
}

@Composable
private fun SuggestionRow(
    suggestion: GroupSuggestionView,
    isHost: Boolean,
    isOwn: Boolean,
    onAccept: () -> Unit,
    onReject: () -> Unit,
    onWithdraw: () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 56.dp)
            .padding(vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = suggestion.song.title,
                style = MaterialTheme.typography.bodyLarge,
                color = colors.onSurface,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                text = "${suggestion.song.artist} · ${suggestion.memberName}",
                style = MaterialTheme.typography.bodyMedium,
                color = colors.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        if (isHost) {
            IconButton(onClick = onAccept) {
                Icon(
                    painter = painterResource(R.drawable.ic_check),
                    contentDescription = stringResource(R.string.group_accept_action),
                    tint = colors.primary,
                )
            }
            IconButton(onClick = onReject) {
                Icon(
                    painter = painterResource(R.drawable.ic_close),
                    contentDescription = stringResource(R.string.group_reject_action),
                    tint = colors.onSurfaceVariant,
                )
            }
        } else if (isOwn) {
            TextButton(onClick = onWithdraw) {
                Text(stringResource(R.string.group_withdraw_action))
            }
        }
    }
}

@Composable
private fun ThisDeviceSection(
    state: GroupStateView,
    onMuteChange: (Boolean) -> Unit,
    onOffsetChange: (Int) -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 56.dp)
            .padding(vertical = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        Text(
            text = stringResource(R.string.group_mute),
            style = MaterialTheme.typography.bodyLarge,
            color = colors.onSurface,
        )
        Switch(
            checked = state.muted,
            onCheckedChange = onMuteChange,
        )
    }

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 56.dp)
            .padding(vertical = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        Text(
            text = stringResource(R.string.group_audio_offset),
            style = MaterialTheme.typography.bodyLarge,
            color = colors.onSurface,
        )
        Row(verticalAlignment = Alignment.CenterVertically) {
            IconButton(
                onClick = { onOffsetChange((state.latencyOffsetMs - OFFSET_STEP_MS).coerceAtLeast(OFFSET_MIN_MS)) },
                enabled = state.latencyOffsetMs > OFFSET_MIN_MS,
            ) {
                Icon(
                    painter = painterResource(R.drawable.ic_remove),
                    contentDescription = stringResource(R.string.group_audio_offset_decrease),
                    tint = colors.onSurface,
                )
            }
            val offsetLabel = if (state.latencyOffsetMs == 0) {
                stringResource(R.string.group_audio_offset_zero)
            } else {
                stringResource(R.string.group_audio_offset_ms, state.latencyOffsetMs)
            }
            TextButton(onClick = { onOffsetChange(0) }) {
                Text(
                    text = offsetLabel,
                    style = MaterialTheme.typography.bodyMedium,
                    color = colors.onSurface,
                )
            }
            IconButton(
                onClick = { onOffsetChange((state.latencyOffsetMs + OFFSET_STEP_MS).coerceAtMost(OFFSET_MAX_MS)) },
                enabled = state.latencyOffsetMs < OFFSET_MAX_MS,
            ) {
                Icon(
                    painter = painterResource(R.drawable.ic_add),
                    contentDescription = stringResource(R.string.group_audio_offset_increase),
                    tint = colors.onSurface,
                )
            }
        }
    }
}
