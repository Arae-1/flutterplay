// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.radio

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import java.net.URI
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.filterIsInstance
import kotlinx.coroutines.launch
import local.arae.flutterplay.R
import local.arae.flutterplay.core.CoreUpdate
import local.arae.flutterplay.core.RadioStationView
import local.arae.flutterplay.data.CoreSession
import local.arae.flutterplay.ui.common.AppMenu
import local.arae.flutterplay.ui.common.ConfirmDialog
import local.arae.flutterplay.ui.common.DIMMED_ALPHA
import local.arae.flutterplay.ui.common.ListLoading
import local.arae.flutterplay.ui.common.ListMessage
import local.arae.flutterplay.ui.common.ListRow
import local.arae.flutterplay.ui.common.ListTag
import local.arae.flutterplay.ui.common.LocalCore
import local.arae.flutterplay.ui.common.MenuEntry
import local.arae.flutterplay.ui.common.RowCover
import local.arae.flutterplay.ui.common.RowCoverSize
import local.arae.flutterplay.ui.common.ScreenTitle
import local.arae.flutterplay.ui.common.SelectionBackHandler
import local.arae.flutterplay.ui.common.SelectionBar
import local.arae.flutterplay.ui.common.TopRow
import local.arae.flutterplay.ui.common.bottomListPadding
import local.arae.flutterplay.ui.common.itemMotion
import local.arae.flutterplay.ui.common.nowPlayingState
import local.arae.flutterplay.ui.common.rememberOfflineGate
import local.arae.flutterplay.ui.common.rememberSelectionState
import local.arae.flutterplay.ui.player.LocalPlaybackFacts

/** Validation helpers for radio station inputs. */
internal object RadioValidation {
    fun isValidHttpUrl(raw: String): Boolean {
        val trimmed = raw.trim()
        if (trimmed.isEmpty()) return false
        val uri = runCatching { URI(trimmed) }.getOrNull() ?: return false
        val scheme = uri.scheme?.lowercase() ?: return false
        return (scheme == "http" || scheme == "https") && !uri.host.isNullOrBlank()
    }

    fun isValidStation(name: String, streamUrl: String, homePageUrl: String): Boolean =
        name.trim().isNotEmpty() &&
            isValidHttpUrl(streamUrl) &&
            (homePageUrl.trim().isEmpty() || isValidHttpUrl(homePageUrl))
}

/** Internet radio stations on the server, refreshed on [CoreUpdate.RadioStationsChanged] or pull-to-refresh. */
class RadioViewModel(private val core: CoreSession) : ViewModel() {
    var stations by mutableStateOf<List<RadioStationView>>(emptyList())
        private set
    var loading by mutableStateOf(true)
        private set
    var refreshing by mutableStateOf(false)
        private set
    var error by mutableStateOf(false)
        private set

    init {
        viewModelScope.launch { load(isRefresh = false) }
        viewModelScope.launch {
            core.updates.filterIsInstance<CoreUpdate.RadioStationsChanged>().collect {
                load(isRefresh = false)
            }
        }
        viewModelScope.launch {
            core.playableOnly.drop(1).collect { offline ->
                if (!offline) load(isRefresh = false)
            }
        }
    }

    fun refresh() {
        viewModelScope.launch { load(isRefresh = true) }
    }

    fun play(station: RadioStationView) {
        core.setPlayingFrom(null)
        core.library.playRadio(station.id, station.name, station.streamUrl, station.coverArtId)
    }

    fun create(name: String, streamUrl: String, homePageUrl: String) {
        core.library.createRadioStation(name, streamUrl, homePageUrl)
    }

    fun update(id: String, name: String, streamUrl: String, homePageUrl: String) {
        core.library.updateRadioStation(id, name, streamUrl, homePageUrl)
    }

    fun delete(station: RadioStationView) {
        core.library.deleteRadioStation(station.id)
    }

    private suspend fun load(isRefresh: Boolean) {
        if (isRefresh) refreshing = true else if (stations.isEmpty()) loading = true
        val result = runCatching { core.library.radioStations() }
        result.onSuccess { list ->
            stations = list
            error = false
        }.onFailure {
            error = true
        }
        loading = false
        refreshing = false
    }
}

private sealed interface RadioDialogState {
    data object Add : RadioDialogState
    data class Edit(val station: RadioStationView) : RadioDialogState
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun RadioScreen(
    model: RadioViewModel,
    onBack: () -> Unit,
) {
    val core = LocalCore.current
    val offline by core.playableOnly.collectAsStateWithLifecycle()
    val offlineGate = rememberOfflineGate()
    val currentSongId = LocalPlaybackFacts.current.currentSongId
    val nowPlayingLabel = stringResource(R.string.queue_now_playing)
    var dialogState by remember { mutableStateOf<RadioDialogState?>(null) }
    var pendingDelete by remember { mutableStateOf<RadioStationView?>(null) }
    var confirmBatchDelete by remember { mutableStateOf(false) }
    val selection = rememberSelectionState<String>()
    SelectionBackHandler(selection)
    val selectedStations = remember(model.stations, selection.selected) {
        model.stations.filter { it.id in selection.selected }
    }

    Column(modifier = Modifier.fillMaxSize()) {
        if (selection.active) {
            SelectionBar(
                count = selection.count,
                onClear = selection::clear,
                onSelectAll = { selection.selectAll(model.stations.map { it.id }) },
                onPlay = {
                    selectedStations.firstOrNull()?.let { first ->
                        offlineGate { model.play(first) }
                    }
                    selection.clear()
                },
                removeLabel = stringResource(R.string.action_delete),
                onRemove = { offlineGate { confirmBatchDelete = true } },
            )
        } else {
            TopRow(
                onBack = onBack,
                actions = {
                    IconButton(
                        onClick = { offlineGate { dialogState = RadioDialogState.Add } },
                        shapes = IconButtonDefaults.shapes(),
                        modifier = Modifier.alpha(if (offline) DIMMED_ALPHA else 1f),
                    ) {
                        Icon(
                            painter = painterResource(R.drawable.ic_add),
                            contentDescription = stringResource(R.string.radio_add_station),
                        )
                    }
                },
            )
        }
        PullToRefreshBox(
            isRefreshing = model.refreshing,
            onRefresh = model::refresh,
            modifier = Modifier.weight(1f),
        ) {
            LazyColumn(
                contentPadding = bottomListPadding(),
                modifier = Modifier.fillMaxSize().testTag(ListTag),
            ) {
                item(key = "title") {
                    ScreenTitle(title = stringResource(R.string.title_radio))
                }
                when {
                    model.loading -> item(key = "status") { ListLoading() }
                    offline && model.stations.isEmpty() -> item(key = "status") {
                        ListMessage(stringResource(R.string.notice_offline_not_possible))
                    }
                    model.error && model.stations.isEmpty() -> item(key = "status") {
                        ListMessage(
                            text = stringResource(R.string.error_list),
                            actionLabel = stringResource(R.string.action_retry),
                            onAction = model::refresh,
                        )
                    }
                    model.stations.isEmpty() -> item(key = "status") {
                        ListMessage(stringResource(R.string.empty_radio))
                    }
                    else -> items(model.stations, key = { it.id }) { station ->
                        val isPlaying = currentSongId == station.id
                        RadioStationRow(
                            station = station,
                            isPlaying = isPlaying,
                            nowPlayingLabel = nowPlayingLabel,
                            offline = offline,
                            selected = selection.isSelected(station.id),
                            onPlay = selection.onClick(station.id) { offlineGate { model.play(station) } },
                            onLongClick = selection.onLongClick(station.id),
                            onEdit = { offlineGate { dialogState = RadioDialogState.Edit(station) } },
                            onDelete = { offlineGate { pendingDelete = station } },
                            modifier = itemMotion(),
                        )
                    }
                }
            }
        }
    }

    dialogState?.let { state ->
        RadioStationDialog(
            editing = (state as? RadioDialogState.Edit)?.station,
            offline = offline,
            onDismiss = { dialogState = null },
            onConfirm = { name, streamUrl, homePageUrl ->
                when (state) {
                    RadioDialogState.Add -> model.create(name, streamUrl, homePageUrl)
                    is RadioDialogState.Edit -> model.update(state.station.id, name, streamUrl, homePageUrl)
                }
                dialogState = null
            },
        )
    }

    pendingDelete?.let { target ->
        AlertDialog(
            onDismissRequest = { pendingDelete = null },
            title = { Text(stringResource(R.string.radio_delete_title)) },
            text = { Text(stringResource(R.string.radio_delete_message, target.name)) },
            confirmButton = {
                TextButton(
                    onClick = {
                        model.delete(target)
                        pendingDelete = null
                    },
                ) {
                    Text(stringResource(R.string.action_delete))
                }
            },
            dismissButton = {
                TextButton(onClick = { pendingDelete = null }) {
                    Text(stringResource(R.string.action_cancel))
                }
            },
        )
    }
    if (confirmBatchDelete) {
        ConfirmDialog(
            title = stringResource(R.string.selection_delete_radio_title),
            text = stringResource(R.string.selection_delete_radio_text, selectedStations.size),
            confirmLabel = stringResource(R.string.action_delete),
            onConfirm = {
                selectedStations.forEach { model.delete(it) }
                selection.clear()
            },
            onDismiss = { confirmBatchDelete = false },
        )
    }
}

@Composable
private fun RadioStationRow(
    station: RadioStationView,
    isPlaying: Boolean,
    nowPlayingLabel: String,
    offline: Boolean,
    selected: Boolean,
    onPlay: () -> Unit,
    onLongClick: () -> Unit,
    onEdit: () -> Unit,
    onDelete: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val colors = MaterialTheme.colorScheme
    val uriHandler = LocalUriHandler.current
    var menuExpanded by remember { mutableStateOf(false) }
    val hasHomepage = RadioValidation.isValidHttpUrl(station.homePageUrl)

    ListRow(
        title = station.name,
        subtitle = station.homePageUrl.ifEmpty { station.streamUrl },
        selected = selected,
        onClick = onPlay,
        onLongClick = onLongClick,
        modifier = modifier
            .nowPlayingState(nowPlayingLabel.takeIf { isPlaying })
            .alpha(if (offline) DIMMED_ALPHA else 1f),
        container = if (isPlaying) colors.primaryContainer else Color.Unspecified,
        onContainer = if (isPlaying) colors.onPrimaryContainer else colors.onSurface,
        onContainerVariant = if (isPlaying) colors.onPrimaryContainer else colors.onSurfaceVariant,
        leading = {
            if (station.coverArtId.isNotEmpty()) {
                RowCover(station.coverArtId)
            } else {
                Box(
                    modifier = Modifier
                        .size(RowCoverSize)
                        .clip(RoundedCornerShape(12.dp))
                        .background(colors.surfaceContainerHighest),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(
                        painter = painterResource(R.drawable.ic_radio),
                        contentDescription = null,
                        tint = colors.onSurfaceVariant,
                    )
                }
            }
        },
        trailing = {
            Box {
                IconButton(
                    onClick = { menuExpanded = true },
                    shapes = IconButtonDefaults.shapes(),
                ) {
                    Icon(
                        painter = painterResource(R.drawable.ic_more_vert),
                        contentDescription = stringResource(R.string.action_more_options),
                        tint = if (isPlaying) colors.onPrimaryContainer else colors.onSurfaceVariant,
                    )
                }
                if (menuExpanded) {
                    val entries = buildList {
                        add(MenuEntry(stringResource(R.string.radio_edit_station), onClick = onEdit, dimmed = offline))
                        if (hasHomepage) {
                            add(
                                MenuEntry(
                                    stringResource(R.string.radio_open_homepage),
                                    onClick = { runCatching { uriHandler.openUri(station.homePageUrl) } },
                                ),
                            )
                        }
                        add(MenuEntry(stringResource(R.string.radio_delete_station), onClick = onDelete, dimmed = offline))
                    }
                    AppMenu(
                        expanded = true,
                        onDismiss = { menuExpanded = false },
                        entries = entries,
                    )
                }
            }
        },
    )
}

@Composable
private fun RadioStationDialog(
    editing: RadioStationView?,
    offline: Boolean,
    onDismiss: () -> Unit,
    onConfirm: (name: String, streamUrl: String, homePageUrl: String) -> Unit,
) {
    var name by remember(editing) { mutableStateOf(editing?.name.orEmpty()) }
    var streamUrl by remember(editing) { mutableStateOf(editing?.streamUrl.orEmpty()) }
    var homePageUrl by remember(editing) { mutableStateOf(editing?.homePageUrl.orEmpty()) }

    val validStream = streamUrl.trim().isEmpty() || RadioValidation.isValidHttpUrl(streamUrl)
    val validHomepage = homePageUrl.trim().isEmpty() || RadioValidation.isValidHttpUrl(homePageUrl)
    val canConfirm = !offline && RadioValidation.isValidStation(name, streamUrl, homePageUrl)

    AlertDialog(
        onDismissRequest = onDismiss,
        title = {
            Text(stringResource(if (editing != null) R.string.radio_dialog_edit_title else R.string.radio_dialog_add_title))
        },
        text = {
            Column(modifier = Modifier.fillMaxWidth()) {
                OutlinedTextField(
                    value = name,
                    onValueChange = { if (it.length <= 200) name = it },
                    label = { Text(stringResource(R.string.radio_name_label)) },
                    placeholder = { Text(stringResource(R.string.radio_name_hint)) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
                Spacer(Modifier.height(12.dp))
                OutlinedTextField(
                    value = streamUrl,
                    onValueChange = { if (it.length <= 2000) streamUrl = it },
                    label = { Text(stringResource(R.string.radio_stream_url_label)) },
                    placeholder = { Text(stringResource(R.string.radio_stream_url_hint)) },
                    isError = !validStream,
                    supportingText = if (!validStream) {
                        { Text(stringResource(R.string.radio_invalid_url)) }
                    } else {
                        null
                    },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
                Spacer(Modifier.height(12.dp))
                OutlinedTextField(
                    value = homePageUrl,
                    onValueChange = { if (it.length <= 2000) homePageUrl = it },
                    label = { Text(stringResource(R.string.radio_homepage_url_label)) },
                    placeholder = { Text(stringResource(R.string.radio_homepage_url_hint)) },
                    isError = !validHomepage,
                    supportingText = if (!validHomepage) {
                        { Text(stringResource(R.string.radio_invalid_url)) }
                    } else {
                        null
                    },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        },
        confirmButton = {
            TextButton(
                onClick = { onConfirm(name, streamUrl, homePageUrl) },
                enabled = canConfirm,
            ) {
                Text(stringResource(if (editing != null) R.string.action_save else R.string.radio_action_add))
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) {
                Text(stringResource(R.string.action_cancel))
            }
        },
    )
}
