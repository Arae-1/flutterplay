// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.player

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import local.arae.flutterplay.FlutterplayApplication
import local.arae.flutterplay.R
import local.arae.flutterplay.core.PlayerView
import local.arae.flutterplay.core.RepeatView
import local.arae.flutterplay.data.CoreSession
import local.arae.flutterplay.data.PlayModeSettings
import local.arae.flutterplay.data.SettingsRepository
import local.arae.flutterplay.data.ShuffleStyle
import local.arae.flutterplay.data.toApp
import local.arae.flutterplay.ui.common.AppMenu
import local.arae.flutterplay.ui.common.MenuEntry
import local.arae.flutterplay.ui.common.SheetShape

/** The test tags of the play mode controls (ANDROID_DESIGN.md, section 7.10.1). */
object PlayModeTags {
    const val ShuffleStyle = "mode-shuffle-style"
    const val RepeatCount = "mode-repeat-count"
    const val StopAfterSong = "mode-stop-after-song"
    const val AutoContinue = "mode-auto-continue"
    const val PlaySimilar = "mode-play-similar"
    const val StopChip = "mode-chip-stop"
    const val AutoContinueChip = "mode-chip-auto-continue"
    const val RepeatChip = "mode-chip-repeat"
    const val ShuffleChip = "mode-chip-shuffle"
    const val QueueButton = "mode-queue-button"
    const val Sheet = "mode-sheet"
}

/**
 * The changes of the play modes (ANDROID_ARCHITECTURE.md, section 6.5). The four modes that the app keeps go through the settings:
 * `FlutterplayApplication` sends them to the core, and the player state shows the result. "Stop after song" is a flag of the core and goes there.
 */
@Stable
class PlayModeControls(private val settings: SettingsRepository, private val core: CoreSession) {
    private fun change(transform: (PlayModeSettings) -> PlayModeSettings) {
        settings.update { it.copy(playModes = transform(it.playModes)) }
    }

    fun setShuffleStyle(style: ShuffleStyle) = change { it.copy(shuffleStyle = style) }

    fun setRepeatCount(count: Int) = change { it.copy(repeatCount = count) }

    fun setAutoContinue(on: Boolean) = change { it.copy(autoContinue = on) }

    fun setStopAfterSong(on: Boolean) = core.library.setStopAfterCurrent(on)
}

@Composable
fun rememberPlayModeControls(core: CoreSession): PlayModeControls {
    val app = LocalContext.current.applicationContext as FlutterplayApplication
    return remember(core, app) { PlayModeControls(app.settings, core) }
}

/** True when the modes show at least one chip. */
internal fun PlayerView.hasModeChip(): Boolean =
    stopAfterCurrent || autoContinue || repeat == RepeatView.ONE || (shuffle && shuffleStyle.toApp() != ShuffleStyle.Random)

@Composable
internal fun shuffleStyleText(style: ShuffleStyle): String = stringResource(
    when (style) {
        ShuffleStyle.Random -> R.string.mode_shuffle_random
        ShuffleStyle.ByAlbum -> R.string.mode_shuffle_albums
        ShuffleStyle.Weighted -> R.string.mode_shuffle_weighted
    },
)

@Composable
internal fun repeatCountText(count: Int): String = pluralStringResource(R.plurals.mode_repeat_times, count, count)

/**
 * The rows of the play modes for a sheet: Shuffle, Repeat, Shuffle style, Repeat count, Stop after song, and Add similar at end.
 * "Shuffle style" is dimmed while the shuffle is off, and "Repeat count" is dimmed while the repeat mode is not "One". A dimmed row still works.
 */
@Composable
internal fun PlayModeRows(core: CoreSession, player: PlayerView) {
    val controls = rememberPlayModeControls(core)
    val groupState by core.group.collectAsStateWithLifecycle()
    val inGroup = groupState?.inGroup == true
    val canControl = !inGroup || (groupState?.canControl == true)
    val hostControlsText = stringResource(R.string.group_refused_not_allowed)
    val colors = MaterialTheme.colorScheme
    SheetRow(
        icon = R.drawable.ic_shuffle,
        label = stringResource(R.string.overflow_shuffle),
        onClick = { if (canControl) core.library.setShuffle(!player.shuffle) else core.postMessage(hostControlsText) },
        toggle = Toggle(player.shuffle, Role.Switch),
        dimmed = !canControl,
    ) {
        Switch(checked = player.shuffle, onCheckedChange = null)
    }
    SheetRow(
        icon = if (player.repeat == RepeatView.ONE) R.drawable.ic_repeat_one else R.drawable.ic_repeat,
        label = stringResource(R.string.overflow_repeat),
        onClick = { if (canControl) core.library.setRepeat(player.repeat.next()) else core.postMessage(hostControlsText) },
        dimmed = !canControl,
    ) {
        Text(
            text = stringResource(
                when (player.repeat) {
                    RepeatView.OFF -> R.string.repeat_off
                    RepeatView.ALL -> R.string.repeat_all
                    RepeatView.ONE -> R.string.repeat_one
                },
            ),
            style = MaterialTheme.typography.bodyLarge,
            color = colors.onSurfaceVariant,
        )
    }
    ChoiceSheetRow(
        icon = R.drawable.ic_sort,
        label = stringResource(R.string.mode_shuffle_style),
        choices = ShuffleStyle.entries,
        selected = player.shuffleStyle.toApp(),
        text = { shuffleStyleText(it) },
        onSelect = controls::setShuffleStyle,
        dimmed = !canControl || !player.shuffle,
        tag = PlayModeTags.ShuffleStyle,
        onBlocked = if (!canControl) { { core.postMessage(hostControlsText) } } else null,
    )
    ChoiceSheetRow(
        icon = R.drawable.ic_repeat_one,
        label = stringResource(R.string.mode_repeat_count),
        choices = PlayModeSettings.REPEAT_COUNTS,
        selected = player.repeatCount,
        text = { repeatCountText(it) },
        onSelect = controls::setRepeatCount,
        dimmed = !canControl || player.repeat != RepeatView.ONE,
        tag = PlayModeTags.RepeatCount,
        onBlocked = if (!canControl) { { core.postMessage(hostControlsText) } } else null,
    )
    SheetRow(
        icon = R.drawable.ic_stop_circle,
        label = stringResource(R.string.mode_stop_after_song),
        onClick = { if (canControl) controls.setStopAfterSong(!player.stopAfterCurrent) else core.postMessage(hostControlsText) },
        toggle = Toggle(player.stopAfterCurrent, Role.Switch),
        dimmed = !canControl,
        modifier = Modifier.testTag(PlayModeTags.StopAfterSong),
    ) {
        Switch(checked = player.stopAfterCurrent, onCheckedChange = null)
    }
    SheetRow(
        icon = R.drawable.ic_auto_awesome,
        label = stringResource(R.string.mode_auto_continue),
        onClick = { if (canControl) controls.setAutoContinue(!player.autoContinue) else core.postMessage(hostControlsText) },
        toggle = Toggle(player.autoContinue, Role.Switch),
        dimmed = !canControl,
        modifier = Modifier.testTag(PlayModeTags.AutoContinue),
    ) {
        Switch(checked = player.autoContinue, onCheckedChange = null)
    }
}

/** A row of a sheet with a value at its end. A tap opens a menu of the [choices]. */
@Composable
private fun <T> ChoiceSheetRow(
    icon: Int,
    label: String,
    choices: List<T>,
    selected: T,
    text: @Composable (T) -> String,
    onSelect: (T) -> Unit,
    dimmed: Boolean,
    tag: String,
    onBlocked: (() -> Unit)? = null,
) {
    var open by remember { mutableStateOf(false) }
    Box {
        SheetRow(
            icon = icon,
            label = label,
            onClick = { if (onBlocked != null) onBlocked() else open = true },
            dimmed = dimmed,
            modifier = Modifier.testTag(tag),
        ) {
            Text(text = text(selected), style = MaterialTheme.typography.bodyLarge, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        AppMenu(
            expanded = open,
            onDismiss = { open = false },
            entries = choices.map { choice -> MenuEntry(text(choice), onClick = { onSelect(choice) }, selected = choice == selected) },
        )
    }
}

/**
 * The chips of the modes that are on, in this order: "Stop after song", "Add similar at end", "Repeat 3x" (while the repeat mode is "One"),
 * and the shuffle style (while the shuffle is on and the style is not "Random songs"). A tap on the first two turns the mode off.
 * A tap on the last two opens a menu of the choices. A mode that is off has no chip.
 */
@Composable
fun RowScope.PlayModeChips(core: CoreSession, player: PlayerView) {
    val controls = rememberPlayModeControls(core)
    var repeatOpen by remember { mutableStateOf(false) }
    var shuffleOpen by remember { mutableStateOf(false) }
    if (player.stopAfterCurrent) {
        PlayerChip(
            icon = R.drawable.ic_stop_circle,
            text = stringResource(R.string.mode_stop_after_song),
            onClick = { controls.setStopAfterSong(false) },
            modifier = Modifier.testTag(PlayModeTags.StopChip),
        )
    }
    if (player.autoContinue) {
        PlayerChip(
            icon = R.drawable.ic_auto_awesome,
            text = stringResource(R.string.mode_auto_continue),
            onClick = { controls.setAutoContinue(false) },
            modifier = Modifier.testTag(PlayModeTags.AutoContinueChip),
        )
    }
    if (player.repeat == RepeatView.ONE) {
        Box {
            PlayerChip(
                icon = R.drawable.ic_repeat_one,
                text = stringResource(R.string.mode_chip_repeat, player.repeatCount),
                onClick = { repeatOpen = true },
                modifier = Modifier.testTag(PlayModeTags.RepeatChip),
            )
            AppMenu(
                expanded = repeatOpen,
                onDismiss = { repeatOpen = false },
                entries = PlayModeSettings.REPEAT_COUNTS.map { count ->
                    MenuEntry(repeatCountText(count), onClick = { controls.setRepeatCount(count) }, selected = count == player.repeatCount)
                },
            )
        }
    }
    val style = player.shuffleStyle.toApp()
    if (player.shuffle && style != ShuffleStyle.Random) {
        Box {
            PlayerChip(
                icon = R.drawable.ic_shuffle,
                text = stringResource(if (style == ShuffleStyle.ByAlbum) R.string.mode_chip_shuffle_albums else R.string.mode_chip_shuffle_weighted),
                onClick = { shuffleOpen = true },
                modifier = Modifier.testTag(PlayModeTags.ShuffleChip),
            )
            AppMenu(
                expanded = shuffleOpen,
                onDismiss = { shuffleOpen = false },
                entries = ShuffleStyle.entries.map { choice ->
                    MenuEntry(shuffleStyleText(choice), onClick = { controls.setShuffleStyle(choice) }, selected = choice == style)
                },
            )
        }
    }
}

/** The sheet of the play modes on the Queue screen: the rows of [PlayModeRows] under a title. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun PlayModesSheet(core: CoreSession, player: PlayerView, onDismiss: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        shape = SheetShape,
        containerColor = colors.surfaceContainerLow,
        modifier = Modifier.testTag(PlayModeTags.Sheet),
    ) {
        Column(modifier = Modifier.verticalScroll(rememberScrollState()).padding(horizontal = 24.dp).padding(bottom = 16.dp)) {
            Text(
                text = stringResource(R.string.mode_sheet_title),
                style = MaterialTheme.typography.titleMedium,
                color = colors.onSurface,
                modifier = Modifier.padding(bottom = 8.dp),
            )
            PlayModeRows(core, player)
        }
    }
}
