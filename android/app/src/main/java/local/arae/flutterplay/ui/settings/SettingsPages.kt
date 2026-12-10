// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.settings

import androidx.compose.material3.ButtonDefaults
import android.text.format.Formatter
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonGroupDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Slider
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.ToggleButton
import androidx.compose.material3.ToggleButtonDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import androidx.compose.foundation.layout.requiredHeight
import kotlin.math.roundToInt
import kotlinx.coroutines.launch
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import local.arae.flutterplay.ui.signin.messageResource
import local.arae.flutterplay.data.EqualizerSettings
import local.arae.flutterplay.ui.common.PressSurface
import local.arae.flutterplay.ui.common.PressShapes
import local.arae.flutterplay.ui.common.RowPressedRadius
import local.arae.flutterplay.ui.common.RowRadius
import local.arae.flutterplay.R
import local.arae.flutterplay.core.SessionView
import local.arae.flutterplay.data.AppSettings
import local.arae.flutterplay.data.DOWNLOAD_BIT_RATES
import local.arae.flutterplay.data.DownloadFormat
import local.arae.flutterplay.data.NotificationAction
import local.arae.flutterplay.data.StreamQuality
import local.arae.flutterplay.core.OfflineKindView
import local.arae.flutterplay.core.RootProblemView
import local.arae.flutterplay.core.StorageMoveErrorView
import local.arae.flutterplay.ui.common.DIMMED_ALPHA
import local.arae.flutterplay.ui.common.LocalCore
import local.arae.flutterplay.ui.common.rememberOfflineGate
import local.arae.flutterplay.ui.downloads.RedownloadDialog
import local.arae.flutterplay.ui.downloads.rememberFreeBytes
import androidx.compose.ui.Alignment
import androidx.compose.ui.draw.alpha
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import local.arae.flutterplay.data.TranscodeFormat
import local.arae.flutterplay.data.VisualiserGradientMode
import local.arae.flutterplay.data.VisualiserSettings
import local.arae.flutterplay.data.VisualiserStyle
import local.arae.flutterplay.ui.common.ConfirmDialog
import local.arae.flutterplay.ui.common.ScreenMargin
import local.arae.flutterplay.ui.home.Tile
import local.arae.flutterplay.ui.player.labelRes

/** Bottom bar: the order of the bar and overflow tabs, the tabs that show in the bar (2 to 4), and the progress fill of the pill. */
@Composable
fun BottomBarPage(settings: AppSettings, model: SettingsModel, onBack: () -> Unit) {
    val barChoices = settings.tabs.filter { it.on }
    val overflowChoices = settings.tabs.filterNot { it.on }
    SettingsPage(title = stringResource(R.string.settings_bottom_bar), onBack = onBack, onReset = model::resetBottomBar) {
        SectionLabel(stringResource(R.string.settings_bottom_bar))
        OrderedChoices(
            choices = barChoices,
            icon = { it.icon },
            label = { stringResource(it.label) },
            onMove = { from, to -> model.change { it.moveTabInGroup(on = true, from = from, to = to) } },
            onSwitch = { tab, on -> model.change { it.withTab(tab, on) } },
            canSwitch = { settings.barTabs.size > AppSettings.MIN_BAR_TABS },
        )
        SectionLabel(stringResource(R.string.settings_overflow_menu))
        OrderedChoices(
            choices = overflowChoices,
            icon = { it.icon },
            label = { stringResource(it.label) },
            onMove = { from, to -> model.change { it.moveTabInGroup(on = false, from = from, to = to) } },
            onSwitch = { tab, on -> model.change { it.withTab(tab, on) } },
            canSwitch = { settings.barTabs.size < AppSettings.MAX_BAR_TABS },
        )
        SectionLabel(stringResource(R.string.settings_mini_player))
        SwitchRow(
            label = stringResource(R.string.settings_progress_fill),
            checked = settings.progressFill,
            onChange = { value -> model.change { it.copy(progressFill = value) } },
        )
    }
}

/** Home grid: the number of columns, the tiles, and the sections. Every change shows on Home at once. */
@Composable
fun HomeGridPage(settings: AppSettings, model: SettingsModel, onBack: () -> Unit) {
    SettingsPage(title = stringResource(R.string.settings_home_grid), onBack = onBack, onReset = model::resetHomeGrid) {
        SectionLabel(stringResource(R.string.settings_columns))
        ColumnButtons(selected = settings.homeColumns, onSelect = { count -> model.change { it.copy(homeColumns = count) } })
        SectionLabel(stringResource(R.string.settings_tiles))
        OrderedChoices(
            choices = settings.homeTiles,
            icon = Tile::icon,
            label = { stringResource(it.label) },
            onMove = { from, to -> model.change { it.copy(homeTiles = it.homeTiles.moved(from, to)) } },
            onSwitch = { tile, on ->
                model.change { current -> current.copy(homeTiles = current.homeTiles.map { if (it.item == tile) it.copy(on = on) else it }) }
            },
        )
        SectionLabel(stringResource(R.string.settings_sections))
        OrderedChoices(
            choices = settings.homeSections,
            icon = null,
            label = { stringResource(it.title) },
            onMove = { from, to -> model.change { it.copy(homeSections = it.homeSections.moved(from, to)) } },
            onSwitch = { section, on ->
                model.change { current ->
                    current.copy(homeSections = current.homeSections.map { if (it.item == section) it.copy(on = on) else it })
                }
            },
        )
    }
}

@Composable
private fun ColumnButtons(selected: Int, onSelect: (Int) -> Unit) {
    Row(
        modifier = Modifier.fillMaxWidth().padding(horizontal = ScreenMargin),
        horizontalArrangement = Arrangement.spacedBy(ButtonGroupDefaults.ConnectedSpaceBetween),
    ) {
        val choices = AppSettings.COLUMN_CHOICES
        choices.forEachIndexed { index, count ->
            val shapes = when (index) {
                0 -> ButtonGroupDefaults.connectedLeadingButtonShapes()
                choices.lastIndex -> ButtonGroupDefaults.connectedTrailingButtonShapes()
                else -> ButtonGroupDefaults.connectedMiddleButtonShapes()
            }
            val checkIcon: (@Composable () -> Unit)? =
                if (count == selected) ({ Icon(painterResource(R.drawable.ic_check), contentDescription = null) }) else null
            ToggleButton(
                checked = count == selected,
                onCheckedChange = { onSelect(count) },
                modifier = Modifier.weight(1f).semantics { role = Role.RadioButton }.testTag("columns-$count"),
                shapes = shapes,
                icon = checkIcon,
                colors = ToggleButtonDefaults.colors(
                    containerColor = MaterialTheme.colorScheme.secondaryContainer,
                    contentColor = MaterialTheme.colorScheme.onSecondaryContainer,
                ),
            ) {
                Text(count.toString())
            }
        }
    }
}

/** Now playing: the chips and visualiser of the full-screen player that the user can turn off. */
@Composable
fun NowPlayingPage(
    settings: AppSettings,
    model: SettingsModel,
    onBack: () -> Unit,
    onOpenVisualiser: () -> Unit = {},
) {
    val chips = settings.chips
    val visualiser = settings.visualiser
    SettingsPage(title = stringResource(R.string.settings_now_playing), onBack = onBack, onReset = model::resetNowPlaying) {
        SectionLabel(stringResource(R.string.settings_chips))
        SwitchRow(stringResource(R.string.settings_chip_format), chips.format, { v -> model.change { it.copy(chips = it.chips.copy(format = v)) } })
        SwitchRow(stringResource(R.string.settings_chip_output), chips.output, { v -> model.change { it.copy(chips = it.chips.copy(output = v)) } })
        SwitchRow(stringResource(R.string.settings_chip_speed), chips.speed, { v -> model.change { it.copy(chips = it.chips.copy(speed = v)) } })
        SwitchRow(stringResource(R.string.settings_chip_sleep), chips.sleep, { v -> model.change { it.copy(chips = it.chips.copy(sleep = v)) } })
        SectionLabel(stringResource(R.string.settings_visualiser))
        VisualiserEntryRow(
            enabled = visualiser.enabled,
            styleLabel = stringResource(visualiser.style.labelRes()),
            onClick = onOpenVisualiser,
        )
    }
}

@Composable
private fun VisualiserEntryRow(enabled: Boolean, styleLabel: String, onClick: () -> Unit) {
    PressSurface(
        onClick = onClick,
        modifier = Modifier.fillMaxWidth().height(56.dp).testTag("now-playing-visualiser"),
        shapes = PressShapes(RowRadius, RowPressedRadius),
        contentAlignment = Alignment.CenterStart,
    ) {
        Row(
            modifier = Modifier.fillMaxWidth().padding(horizontal = ScreenMargin),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = stringResource(R.string.settings_visualiser),
                style = MaterialTheme.typography.bodyLarge,
                color = MaterialTheme.colorScheme.onSurface,
                modifier = Modifier.weight(1f),
            )
            Text(
                text = if (enabled) {
                    stringResource(R.string.settings_visualiser_summary_on, styleLabel)
                } else {
                    stringResource(R.string.settings_crossfade_off)
                },
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

/**
 * Playback: the maximum bit rate and the format of the streams, one set for Wi-Fi and one set for mobile data. The app sends the set
 * of the active network to the core (see `NetworkMeter`).
 */
@Composable
fun PlaybackPage(settings: AppSettings, model: SettingsModel, onBack: () -> Unit, onOpenEqualizer: () -> Unit = {}) {
    SettingsPage(title = stringResource(R.string.settings_playback), onBack = onBack, onReset = model::resetPlayback) {
        SectionLabel(stringResource(R.string.settings_wifi))
        QualityRows(settings.wifi, tag = "wifi") { change -> model.change { it.copy(wifi = change(it.wifi)) } }
        SectionLabel(stringResource(R.string.settings_mobile_data))
        QualityRows(settings.mobile, tag = "mobile") { change -> model.change { it.copy(mobile = change(it.mobile)) } }
        SectionLabel(stringResource(R.string.settings_crossfade))
        CrossfadeRow(
            seconds = settings.crossfadeSeconds,
            onChange = { seconds -> model.change { it.copy(crossfadeSeconds = seconds) } },
        )
        SectionLabel(stringResource(R.string.settings_equalizer))
        EqualizerEntryRow(enabled = settings.equalizer.enabled, onClick = onOpenEqualizer)
        SectionLabel(stringResource(R.string.settings_replay_gain))
        ReplayGainRows(settings.replayGain) { change -> model.change { it.copy(replayGain = change(it.replayGain)) } }
        SectionLabel(stringResource(R.string.settings_play_modes))
        PlayModeSettingsRows(settings.playModes) { change -> model.change { it.copy(playModes = change(it.playModes)) } }
        SectionLabel(stringResource(R.string.settings_lyrics))
        SwitchRow(
            label = stringResource(R.string.settings_lyrics_lrclib),
            checked = settings.lookupOnLrclib,
            onChange = { checked -> model.change { it.copy(lookupOnLrclib = checked) } },
            modifier = Modifier.testTag(LyricsSettingsTags.Lrclib),
        )
        SectionLabel(stringResource(R.string.settings_scrobbling))
        SwitchRow(
            label = stringResource(R.string.settings_scrobble_plays),
            checked = settings.scrobbleEnabled,
            onChange = { checked -> model.change { it.copy(scrobbleEnabled = checked) } },
            modifier = Modifier.testTag(ScrobbleSettingsTags.ScrobblePlays),
        )
        SwitchRow(
            label = stringResource(R.string.settings_private_mode),
            summary = stringResource(R.string.settings_private_mode_summary),
            checked = settings.privateMode,
            onChange = { checked -> model.change { it.copy(privateMode = checked) } },
            modifier = Modifier.testTag(ScrobbleSettingsTags.PrivateMode),
        )
        SectionLabel(stringResource(R.string.settings_queue))
        SwitchRow(
            label = stringResource(R.string.settings_restore_queue),
            summary = stringResource(R.string.settings_restore_queue_summary),
            checked = settings.restoreQueue,
            onChange = { checked -> model.change { it.copy(restoreQueue = checked) } },
            modifier = Modifier.testTag(QueueSettingsTags.RestoreQueue),
        )
        ChoiceRow(
            label = stringResource(R.string.settings_queue_write_interval),
            choices = AppSettings.QUEUE_WRITE_INTERVAL_CHOICES,
            selected = settings.queueWriteIntervalSeconds,
            text = { seconds -> stringResource(R.string.settings_queue_interval_seconds, seconds) },
            onSelect = { seconds -> model.change { it.copy(queueWriteIntervalSeconds = seconds) } },
            tag = QueueSettingsTags.WriteInterval,
        )
        SectionLabel(stringResource(R.string.settings_notification))
        ChoiceRow(
            label = stringResource(R.string.settings_notification_action),
            choices = NotificationAction.entries,
            selected = settings.notificationAction,
            text = { action -> stringResource(notificationActionLabel(action)) },
            onSelect = { action -> model.change { it.copy(notificationAction = action) } },
            tag = NotificationSettingsTags.Action,
        )
    }
}

@Composable
private fun CrossfadeRow(seconds: Int, onChange: (Int) -> Unit) {
    val label = stringResource(R.string.settings_crossfade)
    val valueText = if (seconds <= 0) {
        stringResource(R.string.settings_crossfade_off)
    } else {
        stringResource(R.string.settings_crossfade_seconds, seconds)
    }
    val range = 0f..EqualizerSettings.MAX_CROSSFADE_SECONDS.toFloat()
    val steps = EqualizerSettings.MAX_CROSSFADE_SECONDS - 1
    Column(Modifier.fillMaxWidth().padding(horizontal = ScreenMargin)) {
        Row(Modifier.fillMaxWidth().padding(top = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(
                text = label,
                style = MaterialTheme.typography.bodyLarge,
                color = MaterialTheme.colorScheme.onSurface,
                modifier = Modifier.weight(1f),
            )
            Text(
                text = valueText,
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        Slider(
            value = seconds.toFloat(),
            onValueChange = { onChange(it.roundToInt().coerceIn(0, EqualizerSettings.MAX_CROSSFADE_SECONDS)) },
            valueRange = range,
            steps = steps,
            modifier = Modifier.requiredHeight(48.dp).testTag("playback-crossfade").clearAndSetSemantics {
                contentDescription = label
                stateDescription = valueText
                progressBarRangeInfo = ProgressBarRangeInfo(seconds.toFloat(), range, steps)
                setProgress { target ->
                    onChange(target.roundToInt().coerceIn(0, EqualizerSettings.MAX_CROSSFADE_SECONDS))
                    true
                }
            },
        )
    }
}

@Composable
private fun EqualizerEntryRow(enabled: Boolean, onClick: () -> Unit) {
    PressSurface(
        onClick = onClick,
        modifier = Modifier.fillMaxWidth().height(56.dp).testTag("playback-equalizer"),
        shapes = PressShapes(RowRadius, RowPressedRadius),
        contentAlignment = Alignment.CenterStart,
    ) {
        Row(
            modifier = Modifier.fillMaxWidth().padding(horizontal = ScreenMargin),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = stringResource(R.string.settings_equalizer),
                style = MaterialTheme.typography.bodyLarge,
                color = MaterialTheme.colorScheme.onSurface,
                modifier = Modifier.weight(1f),
            )
            Text(
                text = stringResource(if (enabled) R.string.eq_on else R.string.settings_crossfade_off),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

/** The test tags of the lyrics rows. */
object LyricsSettingsTags {
    const val Lrclib = "lyrics-lrclib"
}

object ScrobbleSettingsTags {
    const val ScrobblePlays = "scrobble-plays"
    const val PrivateMode = "scrobble-private-mode"
}

object QueueSettingsTags {
    const val RestoreQueue = "queue-restore"
    const val WriteInterval = "queue-write-interval"
}

object NotificationSettingsTags {
    const val Action = "notification-action"
}

private fun notificationActionLabel(action: NotificationAction): Int = when (action) {
    NotificationAction.Stop -> R.string.notification_action_stop
    NotificationAction.Favourite -> R.string.notification_action_favourite
    NotificationAction.Shuffle -> R.string.notification_action_shuffle
    NotificationAction.Repeat -> R.string.notification_action_repeat
    NotificationAction.None -> R.string.notification_action_none
}

/** The two rows of one set: the maximum bit rate and the format. [update] changes the set in the settings. */
@Composable
private fun QualityRows(quality: StreamQuality, tag: String, update: ((StreamQuality) -> StreamQuality) -> Unit) {
    ChoiceRow(
        label = stringResource(R.string.settings_max_bit_rate),
        choices = AppSettings.BIT_RATE_CHOICES,
        selected = quality.maxBitRate,
        text = { kbps ->
            if (kbps == 0) stringResource(R.string.settings_bit_rate_original) else stringResource(R.string.player_format_kbps, kbps)
        },
        onSelect = { kbps -> update { it.copy(maxBitRate = kbps) } },
        tag = "$tag-bit-rate",
    )
    ChoiceRow(
        label = stringResource(R.string.settings_transcode_format),
        choices = TranscodeFormat.entries,
        selected = quality.format,
        text = { format ->
            stringResource(
                when (format) {
                    TranscodeFormat.ServerDefault -> R.string.settings_format_server_default
                    TranscodeFormat.Mp3 -> R.string.settings_format_mp3
                    TranscodeFormat.Opus -> R.string.settings_format_opus
                },
            )
        },
        onSelect = { format -> update { it.copy(format = format) } },
        tag = "$tag-format",
    )
}

/** The test tags of the controls of the page "Downloads". */
object DownloadSettingsTags {
    const val WorkOffline = "dl-work-offline"
    const val ProbeInterval = "dl-probe-interval"
    const val WifiOnly = "dl-wifi-only"
    const val Format = "dl-format"
    const val BitRate = "dl-bit-rate"
    const val Again = "dl-again"
    const val Folder = "dl-folder"
    const val Limit = "dl-limit"
    const val Used = "dl-used"
    const val Free = "dl-free"
}

/**
 * Downloads (OFFLINE_DESIGN.md, section 4.4): the manual offline mode, the network rule, the quality and the limit of the downloads,
 * and the space that they use. The app sends each change to the core at once (see `FlutterplayApplication`).
 */
@Composable
fun DownloadsPage(settings: AppSettings, model: SettingsModel, onBack: () -> Unit) {
    val context = LocalContext.current
    val core = LocalCore.current
    val downloads by core.downloads.collectAsStateWithLifecycle()
    val pins by core.pins.collectAsStateWithLifecycle()
    val offline by core.offline.collectAsStateWithLifecycle()
    val group by core.group.collectAsStateWithLifecycle()
    val inGroup = group?.inGroup == true
    val gate = rememberOfflineGate()
    val freeBytes = rememberFreeBytes(downloads)
    var askAgain by remember { mutableStateOf(false) }
    var chooseFolder by remember { mutableStateOf(false) }
    val locations = remember(model) { model.storageLocations() }
    val currentPath = settings.offlineStorageDir.ifEmpty { locations.firstOrNull()?.path.orEmpty() }
    val currentLabel = locations.firstOrNull { it.path == currentPath }?.label ?: currentPath
    LaunchedEffect(core) {
        launch {
            core.storageMoveFinished.collect { result ->
                val messageId = when {
                    result.ok -> R.string.settings_dl_folder_move_ok
                    result.cancelled -> R.string.settings_dl_folder_move_cancelled
                    else -> when (result.error) {
                        StorageMoveErrorView.NONE -> R.string.settings_dl_folder_move_ok
                        StorageMoveErrorView.NOT_ABSOLUTE -> R.string.settings_dl_folder_error_not_absolute
                        StorageMoveErrorView.SAME_FOLDER -> R.string.settings_dl_folder_error_same
                        StorageMoveErrorView.NESTED -> R.string.settings_dl_folder_error_nested
                        StorageMoveErrorView.NOT_USABLE -> R.string.settings_dl_folder_error_not_usable
                        StorageMoveErrorView.COPY_FAILED -> R.string.settings_dl_folder_error_copy
                        StorageMoveErrorView.OLD_NOT_REMOVED -> R.string.settings_dl_folder_error_old
                    }
                }
                core.postMessage(context.getString(messageId))
            }
        }
        launch {
            core.folderRejected.collect { problem ->
                val messageId = when (problem) {
                    RootProblemView.NOT_ABSOLUTE -> R.string.settings_dl_folder_error_not_absolute
                    RootProblemView.NOT_A_DIRECTORY,
                    RootProblemView.CANNOT_CREATE,
                    RootProblemView.NOT_WRITABLE,
                    RootProblemView.NONE -> R.string.settings_dl_folder_error_not_usable
                }
                core.postMessage(context.getString(messageId))
            }
        }
    }
    SettingsPage(title = stringResource(R.string.settings_downloads), onBack = onBack, onReset = model::resetDownloads) {
        SectionLabel(stringResource(R.string.settings_downloads_mode))
        SwitchRow(
            label = stringResource(R.string.settings_work_offline),
            checked = settings.manualOffline,
            enabled = !inGroup,
            onChange = model::setWorkOffline,
            summary = if (inGroup) stringResource(R.string.group_offline_switch_disabled) else null,
            modifier = Modifier.testTag(DownloadSettingsTags.WorkOffline),
        )
        ChoiceRow(
            label = stringResource(R.string.settings_probe_interval),
            choices = AppSettings.OFFLINE_PROBE_INTERVAL_CHOICES,
            selected = settings.offlineProbeIntervalSeconds,
            text = { seconds ->
                if (seconds < 60) {
                    stringResource(R.string.settings_probe_interval_seconds, seconds)
                } else {
                    stringResource(R.string.settings_probe_interval_minutes, seconds / 60)
                }
            },
            onSelect = { seconds -> model.change { it.copy(offlineProbeIntervalSeconds = seconds) } },
            tag = DownloadSettingsTags.ProbeInterval,
        )
        SectionLabel(stringResource(R.string.settings_downloads_network))
        SwitchRow(
            label = stringResource(R.string.settings_wifi_only),
            checked = settings.downloadWifiOnly,
            onChange = { value -> model.change { it.copy(downloadWifiOnly = value) } },
            modifier = Modifier.testTag(DownloadSettingsTags.WifiOnly),
        )
        SectionLabel(stringResource(R.string.settings_downloads_quality))
        ChoiceRow(
            label = stringResource(R.string.settings_dl_format),
            choices = DownloadFormat.entries,
            selected = settings.downloadFormat,
            text = { format ->
                stringResource(
                    when (format) {
                        DownloadFormat.Original -> R.string.settings_dl_format_original
                        DownloadFormat.Mp3 -> R.string.settings_format_mp3
                        DownloadFormat.Opus -> R.string.settings_format_opus
                        DownloadFormat.Aac -> R.string.settings_format_aac
                    },
                )
            },
            onSelect = { format -> model.change { it.copy(downloadFormat = format) } },
            tag = DownloadSettingsTags.Format,
        )
        if (settings.downloadFormat != DownloadFormat.Original) {
            ChoiceRow(
                label = stringResource(R.string.settings_dl_bit_rate),
                choices = DOWNLOAD_BIT_RATES,
                selected = settings.downloadBitRate,
                text = { kbps -> stringResource(R.string.player_format_kbps, kbps) },
                onSelect = { kbps -> model.change { it.copy(downloadBitRate = kbps) } },
                tag = DownloadSettingsTags.BitRate,
            )
        }
        // The user otherwise expects that the old files change (OFFLINE_DESIGN.md, section 3).
        Text(
            text = stringResource(R.string.settings_dl_new_only),
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.padding(horizontal = ScreenMargin, vertical = 8.dp),
        )
        val dimmed = offline.kind != OfflineKindView.ONLINE
        OutlinedButton(
            onClick = { gate { askAgain = true } },
            enabled = pins.isNotEmpty(),
            shapes = ButtonDefaults.shapes(),
            modifier = Modifier
                .padding(horizontal = ScreenMargin)
                .alpha(if (dimmed) DIMMED_ALPHA else 1f)
                .testTag(DownloadSettingsTags.Again),
        ) { Text(stringResource(R.string.downloads_all_again)) }
        SectionLabel(stringResource(R.string.settings_downloads_storage))
        StorageFolderRow(
            value = currentLabel,
            onClick = { chooseFolder = true },
        )
        ChoiceRow(
            label = stringResource(R.string.settings_dl_limit),
            choices = AppSettings.DOWNLOAD_LIMIT_CHOICES_GIB,
            selected = settings.downloadLimitGib,
            text = { gib ->
                if (gib == 0) stringResource(R.string.settings_dl_limit_none) else stringResource(R.string.settings_dl_limit_gib, gib)
            },
            onSelect = { gib -> model.change { it.copy(downloadLimitGib = gib) } },
            tag = DownloadSettingsTags.Limit,
        )
        LabelValueRow(
            label = stringResource(R.string.settings_dl_used),
            value = stringResource(
                R.string.settings_dl_used_value,
                Formatter.formatShortFileSize(context, downloads?.readyBytes ?: 0),
                downloads?.ready ?: 0,
            ),
            tag = DownloadSettingsTags.Used,
        )
        LabelValueRow(
            label = stringResource(R.string.settings_dl_free),
            value = freeBytes?.let { Formatter.formatShortFileSize(context, it) }.orEmpty(),
            tag = DownloadSettingsTags.Free,
        )
    }
    if (askAgain) RedownloadDialog(onDismiss = { askAgain = false })
    if (chooseFolder) {
        StorageFolderDialog(
            locations = locations,
            currentPath = currentPath,
            onSelect = { path ->
                chooseFolder = false
                model.changeStorageDirectory(path)
            },
            onDismiss = { chooseFolder = false },
        )
    }
    val activeDownloads = downloads
    if (activeDownloads?.moving == true) {
        val progress = activeDownloads.moveProgress
        AlertDialog(
            onDismissRequest = {},
            title = { Text(stringResource(R.string.settings_dl_folder_moving)) },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    val fraction = if (progress.filesTotal > 0) {
                        (progress.filesDone.toFloat() / progress.filesTotal).coerceIn(0f, 1f)
                    } else {
                        null
                    }
                    if (fraction != null) {
                        LinearProgressIndicator(progress = { fraction }, modifier = Modifier.fillMaxWidth())
                        Text(
                            text = stringResource(R.string.settings_dl_folder_moving_progress, progress.filesDone, progress.filesTotal),
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    } else {
                        LinearProgressIndicator(modifier = Modifier.fillMaxWidth())
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = model::cancelStorageMove) {
                    Text(stringResource(R.string.settings_dl_folder_move_cancel))
                }
            },
        )
    }
}

@Composable
private fun StorageFolderRow(value: String, onClick: () -> Unit) {
    PressSurface(
        onClick = onClick,
        modifier = Modifier.fillMaxWidth().height(56.dp).testTag(DownloadSettingsTags.Folder),
        shapes = PressShapes(RowRadius, RowPressedRadius),
        contentAlignment = Alignment.CenterStart,
    ) {
        Row(
            modifier = Modifier.fillMaxWidth().padding(horizontal = ScreenMargin),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = stringResource(R.string.settings_dl_folder),
                style = MaterialTheme.typography.bodyLarge,
                color = MaterialTheme.colorScheme.onSurface,
                modifier = Modifier.weight(1f),
            )
            Text(
                text = value,
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

@Composable
private fun StorageFolderDialog(
    locations: List<StorageLocationOption>,
    currentPath: String,
    onSelect: (String) -> Unit,
    onDismiss: () -> Unit,
) {
    var customMode by remember { mutableStateOf(false) }
    var customPath by remember(currentPath) { mutableStateOf(currentPath) }
    if (customMode) {
        AlertDialog(
            onDismissRequest = onDismiss,
            title = { Text(stringResource(R.string.settings_dl_folder_custom_title)) },
            text = {
                OutlinedTextField(
                    value = customPath,
                    onValueChange = { customPath = it },
                    label = { Text(stringResource(R.string.settings_dl_folder_custom_hint)) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
            },
            confirmButton = {
                TextButton(onClick = { onSelect(customPath.trim()) }, enabled = customPath.isNotBlank()) {
                    Text(stringResource(android.R.string.ok))
                }
            },
            dismissButton = {
                TextButton(onClick = onDismiss) {
                    Text(stringResource(android.R.string.cancel))
                }
            },
        )
    } else {
        AlertDialog(
            onDismissRequest = onDismiss,
            title = { Text(stringResource(R.string.settings_dl_folder)) },
            text = {
                Column {
                    locations.forEach { option ->
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clickable { onSelect(option.path) }
                                .padding(vertical = 4.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            RadioButton(
                                selected = option.path == currentPath,
                                onClick = { onSelect(option.path) },
                            )
                            Column(modifier = Modifier.weight(1f).padding(start = 8.dp)) {
                                Text(option.label, style = MaterialTheme.typography.bodyLarge)
                                Text(
                                    option.path,
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                        }
                    }
                    TextButton(
                        onClick = { customMode = true },
                        modifier = Modifier.padding(top = 8.dp),
                    ) {
                        Text(stringResource(R.string.settings_dl_folder_custom))
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = onDismiss) {
                    Text(stringResource(android.R.string.cancel))
                }
            },
        )
    }
}

/** A row with a label and a value that the user cannot change. */
@Composable
private fun LabelValueRow(label: String, value: String, tag: String) {
    Row(
        modifier = Modifier.fillMaxWidth().height(56.dp).padding(horizontal = ScreenMargin).testTag(tag),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(label, style = MaterialTheme.typography.bodyLarge, color = MaterialTheme.colorScheme.onSurface, modifier = Modifier.weight(1f))
        Text(value, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

/** Data and storage: for the cover cache and for the audio cache, the size limit, the size in use, and the button that clears it. */
@Composable
fun DataPage(settings: AppSettings, model: SettingsModel, onBack: () -> Unit) {
    val context = LocalContext.current
    val exportSettingsLauncher = androidx.activity.compose.rememberLauncherForActivityResult(
        androidx.activity.result.contract.ActivityResultContracts.CreateDocument("application/json"),
    ) { uri -> if (uri != null) model.exportSettings(uri) }
    val importSettingsLauncher = androidx.activity.compose.rememberLauncherForActivityResult(
        androidx.activity.result.contract.ActivityResultContracts.OpenDocument(),
    ) { uri -> if (uri != null) model.importSettings(uri) }
    val exportLogsLauncher = androidx.activity.compose.rememberLauncherForActivityResult(
        androidx.activity.result.contract.ActivityResultContracts.CreateDocument("text/plain"),
    ) { uri -> if (uri != null) model.exportLogs(uri) }

    LaunchedEffect(model) {
        model.refreshCacheSize()
        model.refreshAudioCacheSize()
    }
    SettingsPage(title = stringResource(R.string.settings_data), onBack = onBack, onReset = model::resetData) {
        SectionLabel(stringResource(R.string.settings_cache_limit))
        RadioChoices(
            choices = AppSettings.CACHE_CHOICES_MIB,
            selected = settings.cacheLimitMib,
            label = { mib -> cacheLimitLabel(mib) },
            onSelect = { mib -> model.change { it.copy(cacheLimitMib = mib) } },
        )
        SectionLabel(stringResource(R.string.settings_cache_used))
        Text(
            text = model.cacheBytes?.let { Formatter.formatShortFileSize(context, it) }.orEmpty(),
            style = MaterialTheme.typography.bodyLarge,
            color = MaterialTheme.colorScheme.onSurface,
            modifier = Modifier.padding(horizontal = ScreenMargin).testTag("cache-used"),
        )
        Spacer(Modifier.height(16.dp))
        OutlinedButton(onClick = model::clearCache, shapes = ButtonDefaults.shapes(), modifier = Modifier.padding(horizontal = ScreenMargin).testTag("clear-cache")) {
            Text(stringResource(R.string.settings_clear_cache))
        }
        Spacer(Modifier.height(16.dp))
        SectionLabel(stringResource(R.string.settings_audio_cache_limit))
        RadioChoices(
            choices = AppSettings.AUDIO_CACHE_CHOICES_MIB,
            selected = settings.audioCacheLimitMib,
            label = { mib -> cacheLimitLabel(mib) },
            onSelect = { mib -> model.change { it.copy(audioCacheLimitMib = mib) } },
        )
        SectionLabel(stringResource(R.string.settings_audio_cache_used))
        Text(
            text = model.audioCacheBytes?.let { Formatter.formatShortFileSize(context, it) }.orEmpty(),
            style = MaterialTheme.typography.bodyLarge,
            color = MaterialTheme.colorScheme.onSurface,
            modifier = Modifier.padding(horizontal = ScreenMargin).testTag("audio-cache-used"),
        )
        Spacer(Modifier.height(16.dp))
        OutlinedButton(
            onClick = model::clearAudioCache,
            shapes = ButtonDefaults.shapes(),
            modifier = Modifier.padding(horizontal = ScreenMargin).testTag("clear-audio-cache"),
        ) {
            Text(stringResource(R.string.settings_clear_audio_cache))
        }
        Spacer(Modifier.height(16.dp))
        SectionLabel(stringResource(R.string.settings_backup_restore))
        Row(
            modifier = Modifier.padding(horizontal = ScreenMargin),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            OutlinedButton(
                onClick = { exportSettingsLauncher.launch("flutterplay-settings.json") },
                shapes = ButtonDefaults.shapes(),
                modifier = Modifier.testTag("export-settings"),
            ) {
                Text(stringResource(R.string.settings_export_settings))
            }
            OutlinedButton(
                onClick = { importSettingsLauncher.launch(arrayOf("application/json", "text/plain", "*/*")) },
                shapes = ButtonDefaults.shapes(),
                modifier = Modifier.testTag("import-settings"),
            ) {
                Text(stringResource(R.string.settings_import_settings))
            }
        }
        Spacer(Modifier.height(16.dp))
        SectionLabel(stringResource(R.string.settings_logs))
        OutlinedButton(
            onClick = { exportLogsLauncher.launch("flutterplay-logs.txt") },
            shapes = ButtonDefaults.shapes(),
            modifier = Modifier.padding(horizontal = ScreenMargin).testTag("export-logs"),
        ) {
            Text(stringResource(R.string.settings_export_logs))
        }
    }
}

@Composable
private fun cacheLimitLabel(mib: Int): String {
    val context = LocalContext.current
    return formatCacheLimitMib(
        mib = mib,
        offLabel = context.getString(R.string.settings_audio_cache_off),
        mibLabel = { context.getString(R.string.settings_cache_size_mib, it) },
        gibLabel = { context.getString(R.string.settings_cache_size_gib, it) },
    )
}

internal fun formatCacheLimitMib(
    mib: Int,
    offLabel: String,
    mibLabel: (Int) -> String,
    gibLabel: (Int) -> String,
): String = when {
    mib <= 0 -> offLabel
    mib % MIB_PER_GIB == 0 -> gibLabel(mib / MIB_PER_GIB)
    else -> mibLabel(mib)
}

private const val MIB_PER_GIB = 1024

/** Server: the address, the user, the last sync, the confirmation of plain HTTP, "Sync now", "Sign in again", and "Sign out". */
@Composable
fun ServerPage(session: SessionView?, model: SettingsModel, onBack: () -> Unit) {
    var confirmSignOut by remember { mutableStateOf(false) }
    val offline by LocalCore.current.offline.collectAsStateWithLifecycle()
    val syncing = session?.syncing == true
    val canSync = !syncing && offline.kind == OfflineKindView.ONLINE
    SettingsPage(title = stringResource(R.string.settings_server), onBack = onBack) {
        SectionLabel(stringResource(R.string.sign_in_address))
        ValueText(session?.serverUrl.orEmpty())
        SectionLabel(stringResource(R.string.sign_in_user))
        ValueText(session?.userName.orEmpty())
        SectionLabel(stringResource(R.string.settings_last_sync))
        val lastSyncText = when {
            syncing -> stringResource(R.string.settings_syncing)
            session?.lastSync != null -> formatLastSync(session.lastSync!!)
            else -> stringResource(R.string.settings_last_sync_never)
        }
        ValueText(lastSyncText, modifier = Modifier.testTag("last-sync"))
        Spacer(Modifier.height(12.dp))
        Row(
            modifier = Modifier.padding(horizontal = ScreenMargin),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            OutlinedButton(
                onClick = model::syncNow,
                enabled = canSync,
                shapes = ButtonDefaults.shapes(),
                modifier = Modifier.testTag("sync-now"),
            ) { Text(stringResource(R.string.settings_sync_now)) }
            OutlinedButton(
                onClick = model::rescanNow,
                enabled = canSync,
                shapes = ButtonDefaults.shapes(),
                modifier = Modifier.testTag("rescan-now"),
            ) { Text(stringResource(R.string.settings_rescan_now)) }
        }
        session?.problem?.let { problem ->
            SectionLabel(stringResource(R.string.settings_session_problem))
            Text(
                text = stringResource(problem.kind.messageResource()),
                style = MaterialTheme.typography.bodyLarge,
                color = MaterialTheme.colorScheme.error,
                modifier = Modifier.padding(horizontal = ScreenMargin).testTag("session-problem"),
            )
        }
        if (session?.usesPlainHttp == true) {
            SectionLabel(stringResource(R.string.settings_plain_http))
            ValueText(stringResource(R.string.settings_plain_http_confirmed))
            TextButton(
                onClick = model::revokePlainHttp,
                shapes = ButtonDefaults.shapes(),
                modifier = Modifier.padding(horizontal = 12.dp).testTag("revoke-plain-http"),
            ) { Text(stringResource(R.string.settings_plain_http_remove)) }
        }
        Spacer(Modifier.height(24.dp))
        Row(
            modifier = Modifier.padding(horizontal = ScreenMargin),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            OutlinedButton(
                onClick = model::signInAgain,
                shapes = ButtonDefaults.shapes(),
                modifier = Modifier.testTag("sign-in-again"),
            ) { Text(stringResource(R.string.settings_sign_in_again)) }
            Button(
                onClick = { confirmSignOut = true },
                shapes = ButtonDefaults.shapes(),
                modifier = Modifier.testTag("sign-out"),
            ) { Text(stringResource(R.string.settings_sign_out)) }
        }
    }
    if (confirmSignOut) {
        ConfirmDialog(
            title = stringResource(R.string.settings_sign_out),
            text = stringResource(R.string.settings_sign_out_text),
            confirmLabel = stringResource(R.string.settings_sign_out),
            onConfirm = model::signOut,
            onDismiss = { confirmSignOut = false },
            confirmModifier = Modifier.testTag("sign-out-confirm"),
        )
    }
}

internal fun formatLastSync(isoUtc: String): String = try {
    val instant = Instant.parse(isoUtc)
    DateTimeFormatter.ofLocalizedDateTime(FormatStyle.MEDIUM)
        .withZone(ZoneId.systemDefault())
        .format(instant)
} catch (_: Exception) {
    isoUtc
}

@Composable
private fun ValueText(text: String, modifier: Modifier = Modifier) {
    Text(
        text = text,
        style = MaterialTheme.typography.bodyLarge,
        color = MaterialTheme.colorScheme.onSurface,
        modifier = modifier.padding(horizontal = ScreenMargin),
    )
}

/** The libraries of the app and their licences. The list names the direct dependencies. */
private val Libraries = listOf(
    "AndroidX, Jetpack Compose, Material 3, Media3, DataStore" to "Apache-2.0",
    "Coil, OkHttp, kotlinx.coroutines, kotlinx.serialization" to "Apache-2.0",
    "JNA" to "Apache-2.0 or LGPL-2.1",
    "UniFFI" to "MPL-2.0",
    "rustls and rustls-platform-verifier" to "Apache-2.0 or MIT",
    "Material Symbols" to "Apache-2.0",
)

/** About: the version, the licence of the app, and the licences of the libraries. */
@Composable
fun AboutPage(onBack: () -> Unit) {
    val context = LocalContext.current
    val version = remember(context) { context.packageManager.getPackageInfo(context.packageName, 0).versionName.orEmpty() }
    SettingsPage(title = stringResource(R.string.settings_about), onBack = onBack) {
        SectionLabel(stringResource(R.string.settings_version))
        ValueText(version)
        SectionLabel(stringResource(R.string.settings_licence))
        ValueText("GPL-3.0-or-later")
        SectionLabel(stringResource(R.string.settings_libraries))
        for ((name, licence) in Libraries) {
            Column(modifier = Modifier.padding(horizontal = ScreenMargin, vertical = 6.dp)) {
                Text(name, style = MaterialTheme.typography.bodyLarge, color = MaterialTheme.colorScheme.onSurface)
                Text(licence, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
    }
}

