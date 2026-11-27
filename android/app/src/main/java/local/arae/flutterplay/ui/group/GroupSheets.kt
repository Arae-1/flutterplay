// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.group

import android.Manifest
import android.content.pm.PackageManager
import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Checkbox
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import local.arae.flutterplay.R
import local.arae.flutterplay.core.FoundGroupStatusView
import local.arae.flutterplay.core.FoundGroupView
import local.arae.flutterplay.core.GroupErrorKind
import local.arae.flutterplay.core.GroupEventView
import local.arae.flutterplay.core.GroupModeView
import local.arae.flutterplay.data.CoreSession
import local.arae.flutterplay.ui.common.DIMMED_ALPHA
import local.arae.flutterplay.ui.common.PressShapes
import local.arae.flutterplay.ui.common.PressSurface
import local.arae.flutterplay.ui.common.RowPressedRadius
import local.arae.flutterplay.ui.common.RowRadius
import local.arae.flutterplay.ui.common.SheetShape
import local.arae.flutterplay.ui.common.rememberPressSource

private const val JOIN_KEY_LENGTH = 6

/**
 * Entry sheet shown when tapping "Group" while not in a group (GROUP_LISTENING_DESIGN.md, section 6.7).
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun GroupEntrySheet(
    available: Boolean,
    onDismiss: () -> Unit,
    onStartGroup: () -> Unit,
    onJoinGroup: () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        shape = SheetShape,
        containerColor = colors.surfaceContainerLow,
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 24.dp)
                .padding(bottom = 24.dp),
        ) {
            GroupEntryRow(
                icon = R.drawable.ic_add,
                label = stringResource(R.string.group_start),
                enabled = available,
                onClick = {
                    onDismiss()
                    onStartGroup()
                },
            )
            Spacer(Modifier.height(8.dp))
            GroupEntryRow(
                icon = R.drawable.ic_group,
                label = stringResource(R.string.group_join),
                enabled = available,
                onClick = {
                    onDismiss()
                    onJoinGroup()
                },
            )
            if (!available) {
                Spacer(Modifier.height(12.dp))
                Text(
                    text = stringResource(R.string.group_offline_unavailable),
                    style = MaterialTheme.typography.bodyMedium,
                    color = colors.onSurfaceVariant,
                )
            }
        }
    }
}

@Composable
private fun GroupEntryRow(
    icon: Int,
    label: String,
    enabled: Boolean,
    onClick: () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    PressSurface(
        onClick = onClick,
        shapes = PressShapes(RowRadius, RowPressedRadius),
        color = colors.surfaceContainer,
        enabled = enabled,
        modifier = Modifier.fillMaxWidth(),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .heightIn(min = 56.dp)
                .padding(horizontal = 16.dp, vertical = 12.dp)
                .alpha(if (enabled) 1f else DIMMED_ALPHA),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(
                painter = painterResource(icon),
                contentDescription = null,
                tint = colors.onSurface,
                modifier = Modifier.size(24.dp),
            )
            Spacer(Modifier.width(16.dp))
            Text(
                text = label,
                style = MaterialTheme.typography.bodyLarge,
                color = colors.onSurface,
            )
        }
    }
}

/**
 * Modal bottom sheet for starting/hosting a group (GROUP_LISTENING_DESIGN.md, section 6.1).
 */
@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun StartGroupSheet(
    core: CoreSession,
    defaultUserName: String,
    available: Boolean,
    onDismiss: () -> Unit,
    onStarted: () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    val groupState by core.group.collectAsStateWithLifecycle()
    val defaultGroupName = if (defaultUserName.isNotBlank()) {
        stringResource(R.string.group_default_name, defaultUserName)
    } else {
        stringResource(R.string.group_default_name, stringResource(R.string.group_host_default_name))
    }
    var groupName by remember(defaultGroupName) { mutableStateOf(sanitizeGroupNameInput(defaultGroupName)) }
    var yourName by remember(defaultUserName) { mutableStateOf(defaultUserName) }
    var mode by remember { mutableStateOf(GroupModeView.EQUAL) }
    var starting by remember { mutableStateOf(false) }
    var errorText by remember { mutableStateOf<String?>(null) }

    val startFailedText = stringResource(R.string.group_start_failed)
    val offlineText = stringResource(R.string.group_offline_snackbar)
    val hostFallback = stringResource(R.string.group_host_default_name)

    LaunchedEffect(groupState?.inGroup) {
        if (groupState?.inGroup == true && starting) {
            starting = false
            onDismiss()
            onStarted()
        }
    }

    LaunchedEffect(core) {
        core.groupEvents.collect { event ->
            when (event) {
                GroupEventView.HostFailed -> {
                    starting = false
                    errorText = startFailedText
                }
                GroupEventView.Unavailable -> {
                    starting = false
                    errorText = offlineText
                }
                else -> Unit
            }
        }
    }

    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        shape = SheetShape,
        containerColor = colors.surfaceContainerLow,
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 24.dp)
                .padding(bottom = 24.dp),
        ) {
            Text(
                text = stringResource(R.string.group_start_title),
                style = MaterialTheme.typography.titleLarge,
                color = colors.onSurface,
            )
            Spacer(Modifier.height(16.dp))
            OutlinedTextField(
                value = groupName,
                onValueChange = { groupName = sanitizeGroupNameInput(it) },
                label = { Text(stringResource(R.string.group_name_label)) },
                singleLine = true,
                enabled = !starting,
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Next),
                modifier = Modifier.fillMaxWidth(),
            )
            Spacer(Modifier.height(12.dp))
            OutlinedTextField(
                value = yourName,
                onValueChange = { yourName = it },
                label = { Text(stringResource(R.string.group_your_name_label)) },
                singleLine = true,
                enabled = !starting,
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                keyboardActions = KeyboardActions(
                    onDone = {
                        if (available && groupName.isNotBlank() && !starting) {
                            errorText = null
                            starting = true
                            core.groupHost(
                                groupName = groupName.trim(),
                                displayName = yourName.trim().ifEmpty { hostFallback },
                                mode = mode,
                            )
                        }
                    },
                ),
                modifier = Modifier.fillMaxWidth(),
            )
            Spacer(Modifier.height(16.dp))
            Text(
                text = stringResource(R.string.group_mode_label),
                style = MaterialTheme.typography.labelLarge,
                color = colors.onSurfaceVariant,
            )
            Spacer(Modifier.height(8.dp))
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                ModeOptionButton(
                    label = stringResource(R.string.group_mode_equal),
                    selected = mode == GroupModeView.EQUAL,
                    enabled = !starting,
                    onClick = { mode = GroupModeView.EQUAL },
                )
                ModeOptionButton(
                    label = stringResource(R.string.group_mode_host_controls),
                    selected = mode == GroupModeView.HOST_CONTROL,
                    enabled = !starting,
                    onClick = { mode = GroupModeView.HOST_CONTROL },
                )
            }
            if (errorText != null) {
                Spacer(Modifier.height(12.dp))
                Text(
                    text = errorText!!,
                    style = MaterialTheme.typography.bodyMedium,
                    color = colors.error,
                )
            } else if (!available) {
                Spacer(Modifier.height(12.dp))
                Text(
                    text = stringResource(R.string.group_offline_snackbar),
                    style = MaterialTheme.typography.bodyMedium,
                    color = colors.error,
                )
            }
            Spacer(Modifier.height(20.dp))
            Button(
                onClick = {
                    errorText = null
                    starting = true
                    core.groupHost(
                        groupName = groupName.trim(),
                        displayName = yourName.trim().ifEmpty { hostFallback },
                        mode = mode,
                    )
                },
                enabled = available && groupName.isNotBlank() && !starting,
                modifier = Modifier
                    .fillMaxWidth()
                    .height(56.dp),
            ) {
                if (starting) {
                    LoadingIndicator(modifier = Modifier.size(24.dp))
                } else {
                    Text(stringResource(R.string.action_start))
                }
            }
        }
    }
}

@Composable
private fun ModeOptionButton(
    label: String,
    selected: Boolean,
    enabled: Boolean,
    onClick: () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    FilledTonalButton(
        onClick = onClick,
        enabled = enabled,
        colors = ButtonDefaults.filledTonalButtonColors(
            containerColor = if (selected) colors.primaryContainer else colors.surfaceContainerHigh,
            contentColor = if (selected) colors.onPrimaryContainer else colors.onSurface,
        ),
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 48.dp),
    ) {
        Text(
            text = label,
            style = MaterialTheme.typography.bodyLarge,
            modifier = Modifier.weight(1f),
        )
        if (selected) {
            Icon(
                painter = painterResource(R.drawable.ic_check),
                contentDescription = null,
                modifier = Modifier.size(20.dp),
            )
        }
    }
}

/**
 * Modal bottom sheet for discovering and joining a group (GROUP_LISTENING_DESIGN.md, section 6.2).
 */
@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun JoinGroupSheet(
    core: CoreSession,
    defaultUserName: String,
    initialManualAddress: String = "",
    initialManualPort: String = "",
    initialManualKey: String = "",
    onDismiss: () -> Unit,
    onJoined: () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    val context = LocalContext.current
    val resources = LocalResources.current
    val groupState by core.group.collectAsStateWithLifecycle()
    val foundGroups by core.foundGroups.collectAsStateWithLifecycle()

    var manualMode by remember(initialManualAddress) { mutableStateOf(initialManualAddress.isNotEmpty()) }
    var address by remember(initialManualAddress) { mutableStateOf(initialManualAddress) }
    var portText by remember(initialManualPort) { mutableStateOf(initialManualPort) }
    var joinKey by remember(initialManualKey) { mutableStateOf(initialManualKey) }
    var yourName by remember(defaultUserName) { mutableStateOf(defaultUserName) }
    var errorText by remember { mutableStateOf<String?>(null) }
    var selectedDiscovered by remember { mutableStateOf<FoundGroupView?>(null) }
    var permissionDenied by remember { mutableStateOf(false) }

    val localNetworkPermission = if (Build.VERSION.SDK_INT >= 36) {
        "android.permission.ACCESS_LOCAL_NETWORK"
    } else {
        null
    }

    val permissionLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.RequestPermission(),
    ) { granted ->
        if (granted) {
            permissionDenied = false
            core.groupStartBrowsing()
        } else {
            permissionDenied = true
        }
    }

    DisposableEffect(core) {
        val needsRequest = localNetworkPermission != null &&
            ContextCompat.checkSelfPermission(context, localNetworkPermission) != PackageManager.PERMISSION_GRANTED
        if (needsRequest && localNetworkPermission != null) {
            permissionLauncher.launch(localNetworkPermission)
        } else {
            core.groupStartBrowsing()
        }
        onDispose {
            core.groupStopBrowsing()
        }
    }

    val joining = groupState?.joining == true
    LaunchedEffect(groupState?.inGroup) {
        if (groupState?.inGroup == true) {
            selectedDiscovered = null
            onDismiss()
            onJoined()
        }
    }

    LaunchedEffect(core) {
        core.groupEvents.collect { event ->
            when (event) {
                is GroupEventView.JoinFailed -> {
                    errorText = event.error.joinMessage(resources)
                }
                GroupEventView.Unavailable -> {
                    errorText = resources.getString(R.string.group_offline_snackbar)
                }
                else -> Unit
            }
        }
    }

    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        shape = SheetShape,
        containerColor = colors.surfaceContainerLow,
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 24.dp)
                .padding(bottom = 24.dp),
        ) {
            Text(
                text = stringResource(R.string.group_join_title),
                style = MaterialTheme.typography.titleLarge,
                color = colors.onSurface,
            )
            Spacer(Modifier.height(16.dp))
            Text(
                text = stringResource(R.string.group_network_list),
                style = MaterialTheme.typography.titleMedium,
                color = colors.onSurface,
            )
            Spacer(Modifier.height(8.dp))
            if (permissionDenied) {
                Text(
                    text = stringResource(R.string.group_local_network_denied),
                    style = MaterialTheme.typography.bodyMedium,
                    color = colors.onSurfaceVariant,
                )
            } else if (foundGroups.isEmpty()) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    modifier = Modifier.padding(vertical = 8.dp),
                ) {
                    LoadingIndicator(modifier = Modifier.size(20.dp))
                    Spacer(Modifier.width(12.dp))
                    Text(
                        text = stringResource(R.string.group_no_groups),
                        style = MaterialTheme.typography.bodyMedium,
                        color = colors.onSurfaceVariant,
                    )
                }
            } else {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    for (group in foundGroups) {
                        DiscoveredGroupRow(
                            group = group,
                            enabled = !joining && group.status == FoundGroupStatusView.JOINABLE && group.addresses.isNotEmpty(),
                            onClick = {
                                errorText = null
                                selectedDiscovered = group
                            },
                        )
                    }
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier.padding(top = 4.dp),
                    ) {
                        LoadingIndicator(modifier = Modifier.size(16.dp))
                    }
                }
            }

            Spacer(Modifier.height(16.dp))
            Row(
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Checkbox(
                    checked = manualMode,
                    onCheckedChange = { manualMode = it },
                    enabled = !joining,
                )
                Spacer(Modifier.width(8.dp))
                Text(
                    text = stringResource(R.string.group_enter_manually),
                    style = MaterialTheme.typography.bodyLarge,
                    color = colors.onSurface,
                )
            }

            if (manualMode) {
                val port = portText.toIntOrNull()?.takeIf { it in 1..65535 }
                val portInvalid = portText.isNotEmpty() && port == null
                val canJoinManual = !joining && address.isNotBlank() && port != null && joinKey.length == JOIN_KEY_LENGTH
                val submitManual = {
                    if (canJoinManual) {
                        errorText = null
                        core.groupJoin(
                            address = address.trim(),
                            port = port!!.toUShort(),
                            key = joinKey,
                            name = yourName.trim(),
                        )
                    }
                }
                Spacer(Modifier.height(12.dp))
                OutlinedTextField(
                    value = address,
                    onValueChange = { address = it },
                    label = { Text(stringResource(R.string.group_address_label)) },
                    placeholder = { Text("192.168.1.20") },
                    singleLine = true,
                    enabled = !joining,
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, imeAction = ImeAction.Next),
                    modifier = Modifier.fillMaxWidth(),
                )
                Spacer(Modifier.height(12.dp))
                OutlinedTextField(
                    value = portText,
                    onValueChange = { portText = it.filter(Char::isDigit).take(5) },
                    label = { Text(stringResource(R.string.group_port_label)) },
                    singleLine = true,
                    enabled = !joining,
                    isError = portInvalid,
                    supportingText = if (portInvalid) {
                        { Text(stringResource(R.string.group_invalid_port)) }
                    } else {
                        null
                    },
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number, imeAction = ImeAction.Next),
                    modifier = Modifier.fillMaxWidth(),
                )
                Spacer(Modifier.height(12.dp))
                JoinKeyField(
                    value = joinKey,
                    onValueChange = {
                        joinKey = it.take(JOIN_KEY_LENGTH)
                        errorText = null
                    },
                    enabled = !joining,
                    errorText = errorText,
                    imeAction = ImeAction.Next,
                )
                Spacer(Modifier.height(12.dp))
                OutlinedTextField(
                    value = yourName,
                    onValueChange = { yourName = it },
                    label = { Text(stringResource(R.string.group_your_name_label)) },
                    singleLine = true,
                    enabled = !joining,
                    keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                    keyboardActions = KeyboardActions(onDone = { submitManual() }),
                    modifier = Modifier.fillMaxWidth(),
                )
                Spacer(Modifier.height(20.dp))
                Button(
                    onClick = submitManual,
                    enabled = canJoinManual,
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(56.dp),
                ) {
                    Text(
                        stringResource(
                            if (joining) R.string.group_joining_button else R.string.group_join_button,
                        ),
                    )
                }
            }
        }
    }

    selectedDiscovered?.let { target ->
        JoinKeyDialog(
            group = target,
            initialName = yourName,
            joining = joining,
            errorText = errorText,
            onDismiss = {
                selectedDiscovered = null
                errorText = null
            },
            onJoin = { key, name ->
                errorText = null
                val targetAddress = target.addresses.firstOrNull().orEmpty()
                if (targetAddress.isNotEmpty()) {
                    core.groupJoin(
                        address = targetAddress,
                        port = target.port,
                        key = key,
                        name = name.trim(),
                    )
                }
            },
        )
    }
}

@Composable
private fun DiscoveredGroupRow(
    group: FoundGroupView,
    enabled: Boolean,
    onClick: () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    val subtitle = when (group.status) {
        FoundGroupStatusView.JOINABLE -> pluralStringResource(
            R.plurals.group_host_members,
            group.memberCount,
            group.hostName,
            group.memberCount,
        )
        FoundGroupStatusView.LOCKED -> stringResource(R.string.group_join_closed_row)
        FoundGroupStatusView.VERSION_MISMATCH -> stringResource(R.string.group_version_mismatch_row)
    }
    PressSurface(
        onClick = onClick,
        shapes = PressShapes(RowRadius, RowPressedRadius),
        color = colors.surfaceContainer,
        enabled = enabled,
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .heightIn(min = 56.dp)
                .padding(horizontal = 16.dp, vertical = 10.dp)
                .alpha(if (group.status == FoundGroupStatusView.JOINABLE) 1f else DIMMED_ALPHA),
        ) {
            Text(
                text = group.name.ifBlank { group.hostName },
                style = MaterialTheme.typography.bodyLarge,
                color = colors.onSurface,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                text = subtitle,
                style = MaterialTheme.typography.bodyMedium,
                color = colors.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

@Composable
private fun JoinKeyDialog(
    group: FoundGroupView,
    initialName: String,
    joining: Boolean,
    errorText: String?,
    onDismiss: () -> Unit,
    onJoin: (key: String, name: String) -> Unit,
) {
    var joinKey by remember { mutableStateOf("") }
    var yourName by remember(initialName) { mutableStateOf(initialName) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(group.name.ifBlank { group.hostName }) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                JoinKeyField(
                    value = joinKey,
                    onValueChange = { joinKey = it.take(JOIN_KEY_LENGTH) },
                    enabled = !joining,
                    errorText = errorText,
                    imeAction = ImeAction.Next,
                )
                OutlinedTextField(
                    value = yourName,
                    onValueChange = { yourName = it },
                    label = { Text(stringResource(R.string.group_your_name_label)) },
                    singleLine = true,
                    enabled = !joining,
                    keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                    keyboardActions = KeyboardActions(
                        onDone = {
                            if (!joining && joinKey.length == JOIN_KEY_LENGTH) {
                                onJoin(joinKey, yourName)
                            }
                        },
                    ),
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        },
        confirmButton = {
            Button(
                onClick = { onJoin(joinKey, yourName) },
                enabled = !joining && joinKey.length == JOIN_KEY_LENGTH,
            ) {
                Text(
                    stringResource(
                        if (joining) R.string.group_joining_button else R.string.group_join_button,
                    ),
                )
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) {
                Text(stringResource(R.string.action_cancel))
            }
        },
    )
}

@Composable
private fun JoinKeyField(
    value: String,
    onValueChange: (String) -> Unit,
    enabled: Boolean,
    errorText: String?,
    imeAction: ImeAction = ImeAction.Done,
) {
    val description = stringResource(R.string.group_join_key_desc)
    OutlinedTextField(
        value = value,
        onValueChange = onValueChange,
        label = { Text(stringResource(R.string.group_join_key_label)) },
        singleLine = true,
        enabled = enabled,
        isError = errorText != null,
        supportingText = errorText?.let { err -> { Text(err) } },
        keyboardOptions = KeyboardOptions(
            capitalization = KeyboardCapitalization.None,
            autoCorrectEnabled = false,
            keyboardType = KeyboardType.Password,
            imeAction = imeAction,
        ),
        modifier = Modifier
            .fillMaxWidth()
            .semantics { contentDescription = description },
    )
}

/**
 * Alert dialogs for terminal group session events (ended by host, kicked, connection lost).
 */
@Composable
fun GroupSessionEndedDialog(
    error: GroupErrorKind,
    canJoinAgain: Boolean,
    onDismiss: () -> Unit,
    onJoinAgain: () -> Unit,
) {
    val body = when (error) {
        GroupErrorKind.KICKED -> stringResource(R.string.group_kicked_message)
        GroupErrorKind.CONNECTION_LOST -> stringResource(R.string.group_connection_lost)
        else -> stringResource(R.string.group_ended_by_host)
    }
    AlertDialog(
        onDismissRequest = onDismiss,
        text = {
            Text(
                text = body,
                modifier = Modifier.semantics {
                    role = Role.DropdownList
                    liveRegion = LiveRegionMode.Assertive
                },
            )
        },
        confirmButton = {
            if (error == GroupErrorKind.CONNECTION_LOST && canJoinAgain) {
                Button(onClick = onJoinAgain) {
                    Text(stringResource(R.string.group_join_again))
                }
            } else {
                Button(onClick = onDismiss) {
                    Text(stringResource(R.string.action_ok))
                }
            }
        },
        dismissButton = if (error == GroupErrorKind.CONNECTION_LOST && canJoinAgain) {
            {
                TextButton(onClick = onDismiss) {
                    Text(stringResource(R.string.action_close))
                }
            }
        } else {
            null
        },
    )
}
