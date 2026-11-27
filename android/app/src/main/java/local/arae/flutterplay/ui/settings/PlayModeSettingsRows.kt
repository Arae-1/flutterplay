// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.settings

import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import local.arae.flutterplay.R
import local.arae.flutterplay.data.PlayModeSettings
import local.arae.flutterplay.data.ShuffleStyle
import local.arae.flutterplay.ui.player.repeatCountText
import local.arae.flutterplay.ui.player.shuffleStyleText

/** The test tags of the rows of the play modes. */
object PlayModeSettingsTags {
    const val ShuffleStyle = "pm-shuffle-style"
    const val RepeatCount = "pm-repeat-count"
    const val AutoContinue = "pm-auto-continue"
    const val PitchCorrection = "pm-pitch-correction"
}

/** The play modes that the app keeps (ANDROID_DESIGN.md, sections 7.10.1 and 7.11). */
@Composable
fun PlayModeSettingsRows(settings: PlayModeSettings, update: ((PlayModeSettings) -> PlayModeSettings) -> Unit) {
    ChoiceRow(
        label = stringResource(R.string.mode_shuffle_style),
        choices = ShuffleStyle.entries,
        selected = settings.shuffleStyle,
        text = { shuffleStyleText(it) },
        onSelect = { style -> update { it.copy(shuffleStyle = style) } },
        tag = PlayModeSettingsTags.ShuffleStyle,
    )
    ChoiceRow(
        label = stringResource(R.string.mode_repeat_count),
        choices = PlayModeSettings.REPEAT_COUNTS,
        selected = settings.repeatCount,
        text = { repeatCountText(it) },
        onSelect = { count -> update { it.copy(repeatCount = count) } },
        tag = PlayModeSettingsTags.RepeatCount,
    )
    SwitchRow(
        label = stringResource(R.string.mode_auto_continue),
        checked = settings.autoContinue,
        onChange = { on -> update { it.copy(autoContinue = on) } },
        modifier = Modifier.testTag(PlayModeSettingsTags.AutoContinue),
    )
    SwitchRow(
        label = stringResource(R.string.mode_pitch_correction),
        checked = settings.pitchCorrection,
        onChange = { on -> update { it.copy(pitchCorrection = on) } },
        modifier = Modifier.testTag(PlayModeSettingsTags.PitchCorrection),
    )
}
