// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay.ui.settings

import androidx.compose.material3.ButtonDefaults
import android.text.format.Formatter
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
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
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
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import local.arae.araeplay.R
import local.arae.araeplay.core.SessionView
import local.arae.araeplay.data.AppSettings
import local.arae.araeplay.data.StreamQuality
import local.arae.araeplay.data.TranscodeFormat
import local.arae.araeplay.ui.common.ScreenMargin
import local.arae.araeplay.ui.home.Tile

/** Bottom bar: the order of the tabs, the tabs that show in the bar (2 to 4), and the progress fill of the pill. */
@Composable
fun BottomBarPage(settings: AppSettings, model: SettingsModel, onBack: () -> Unit) {
    SettingsPage(title = stringResource(R.string.settings_bottom_bar), onBack = onBack) {
        SectionLabel(stringResource(R.string.settings_tabs))
        OrderedChoices(
            choices = settings.tabs,
            icon = { it.icon },
            label = { stringResource(it.label) },
            onMove = { from, to -> model.change { it.copy(tabs = it.tabs.moved(from, to)) } },
            onSwitch = { tab, on -> model.change { it.withTab(tab, on) } },
            canSwitch = { choice ->
                val count = settings.barTabs.size
                if (choice.on) count > AppSettings.MIN_BAR_TABS else count < AppSettings.MAX_BAR_TABS
            },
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
    SettingsPage(title = stringResource(R.string.settings_home_grid), onBack = onBack) {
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

/** Now playing: the chips of the full-screen player that the user can turn off. */
@Composable
fun NowPlayingPage(settings: AppSettings, model: SettingsModel, onBack: () -> Unit) {
    val chips = settings.chips
    SettingsPage(title = stringResource(R.string.settings_now_playing), onBack = onBack) {
        SectionLabel(stringResource(R.string.settings_chips))
        SwitchRow(stringResource(R.string.settings_chip_format), chips.format, { v -> model.change { it.copy(chips = it.chips.copy(format = v)) } })
        SwitchRow(stringResource(R.string.settings_chip_output), chips.output, { v -> model.change { it.copy(chips = it.chips.copy(output = v)) } })
        SwitchRow(stringResource(R.string.settings_chip_speed), chips.speed, { v -> model.change { it.copy(chips = it.chips.copy(speed = v)) } })
        SwitchRow(stringResource(R.string.settings_chip_sleep), chips.sleep, { v -> model.change { it.copy(chips = it.chips.copy(sleep = v)) } })
    }
}

/**
 * Playback: the maximum bit rate and the format of the streams, one set for Wi-Fi and one set for mobile data. The app sends the set
 * of the active network to the core (see `NetworkMeter`).
 */
@Composable
fun PlaybackPage(settings: AppSettings, model: SettingsModel, onBack: () -> Unit) {
    SettingsPage(title = stringResource(R.string.settings_playback), onBack = onBack) {
        SectionLabel(stringResource(R.string.settings_wifi))
        QualityRows(settings.wifi, tag = "wifi") { change -> model.change { it.copy(wifi = change(it.wifi)) } }
        SectionLabel(stringResource(R.string.settings_mobile_data))
        QualityRows(settings.mobile, tag = "mobile") { change -> model.change { it.copy(mobile = change(it.mobile)) } }
    }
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

/** Data and storage: the size limit of the cover cache, the size that it uses now, and the button that clears it. */
@Composable
fun DataPage(settings: AppSettings, model: SettingsModel, onBack: () -> Unit) {
    val context = LocalContext.current
    LaunchedEffect(model) { model.refreshCacheSize() }
    SettingsPage(title = stringResource(R.string.settings_data), onBack = onBack) {
        SectionLabel(stringResource(R.string.settings_cache_limit))
        RadioChoices(
            choices = AppSettings.CACHE_CHOICES_MIB,
            selected = settings.cacheLimitMib,
            label = { mib -> Formatter.formatShortFileSize(context, mib * BYTES_PER_MIB) },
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
    }
}

private const val BYTES_PER_MIB = 1024L * 1024L

/** Server: the address, the user, the confirmation of plain HTTP with a button to remove it, and the button "Sign out". */
@Composable
fun ServerPage(session: SessionView?, model: SettingsModel, onBack: () -> Unit) {
    var confirmSignOut by remember { mutableStateOf(false) }
    SettingsPage(title = stringResource(R.string.settings_server), onBack = onBack) {
        SectionLabel(stringResource(R.string.sign_in_address))
        ValueText(session?.serverUrl.orEmpty())
        SectionLabel(stringResource(R.string.sign_in_user))
        ValueText(session?.userName.orEmpty())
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
        Button(
            onClick = { confirmSignOut = true },
            shapes = ButtonDefaults.shapes(),
            modifier = Modifier.padding(horizontal = ScreenMargin).testTag("sign-out"),
        ) { Text(stringResource(R.string.settings_sign_out)) }
    }
    if (confirmSignOut) {
        AlertDialog(
            onDismissRequest = { confirmSignOut = false },
            title = { Text(stringResource(R.string.settings_sign_out)) },
            text = { Text(stringResource(R.string.settings_sign_out_text)) },
            confirmButton = {
                TextButton(onClick = {
                    confirmSignOut = false
                    model.signOut()
                }, shapes = ButtonDefaults.shapes(), modifier = Modifier.testTag("sign-out-confirm")) { Text(stringResource(R.string.settings_sign_out)) }
            },
            dismissButton = { TextButton(onClick = { confirmSignOut = false }, shapes = ButtonDefaults.shapes()) { Text(stringResource(R.string.action_cancel)) } },
        )
    }
}

@Composable
private fun ValueText(text: String) {
    Text(
        text = text,
        style = MaterialTheme.typography.bodyLarge,
        color = MaterialTheme.colorScheme.onSurface,
        modifier = Modifier.padding(horizontal = ScreenMargin),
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

