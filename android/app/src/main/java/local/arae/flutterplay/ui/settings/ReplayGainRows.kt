// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.settings

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.requiredHeight
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.disabled
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import local.arae.flutterplay.R
import local.arae.flutterplay.data.ReplayGainMode
import local.arae.flutterplay.data.ReplayGainSettings
import local.arae.flutterplay.ui.common.DIMMED_ALPHA
import local.arae.flutterplay.ui.common.ScreenMargin

/** The test tags of the ReplayGain rows. */
object ReplayGainTags {
    const val Mode = "rg-mode"
    const val Preamp = "rg-preamp"
    const val Fallback = "rg-fallback"
    const val Clipping = "rg-clipping"
}

/** The rows of the ReplayGain options (ANDROID_DESIGN.md, section 7.11). The three other rows work only while the mode is not "Off". */
@Composable
fun ReplayGainRows(settings: ReplayGainSettings, update: ((ReplayGainSettings) -> ReplayGainSettings) -> Unit) {
    val on = settings.mode != ReplayGainMode.Off
    ChoiceRow(
        label = stringResource(R.string.settings_replay_gain_mode),
        choices = ReplayGainMode.entries,
        selected = settings.mode,
        text = { mode ->
            stringResource(
                when (mode) {
                    ReplayGainMode.Off -> R.string.settings_replay_gain_off
                    ReplayGainMode.Track -> R.string.settings_replay_gain_track
                    ReplayGainMode.Album -> R.string.settings_replay_gain_album
                    ReplayGainMode.Auto -> R.string.settings_replay_gain_auto
                },
            )
        },
        onSelect = { mode -> update { it.copy(mode = mode) } },
        tag = ReplayGainTags.Mode,
    )
    GainSliderRow(
        label = stringResource(R.string.settings_replay_gain_preamp),
        valueDb = settings.preampDb,
        enabled = on,
        onChange = { db -> update { it.copy(preampDb = db) } },
        tag = ReplayGainTags.Preamp,
    )
    GainSliderRow(
        label = stringResource(R.string.settings_replay_gain_fallback),
        valueDb = settings.fallbackDb,
        enabled = on,
        onChange = { db -> update { it.copy(fallbackDb = db) } },
        tag = ReplayGainTags.Fallback,
    )
    SwitchRow(
        label = stringResource(R.string.settings_replay_gain_clipping),
        checked = settings.preventClipping,
        onChange = { checked -> update { it.copy(preventClipping = checked) } },
        enabled = on,
        modifier = Modifier.testTag(ReplayGainTags.Clipping),
    )
}

/** A label with the gain at its end, and a slider below. The slider moves in steps of [ReplayGainSettings.STEP_DB]. */
@Composable
private fun GainSliderRow(label: String, valueDb: Float, enabled: Boolean, onChange: (Float) -> Unit, tag: String) {
    val steps = ((ReplayGainSettings.MAX_DB - ReplayGainSettings.MIN_DB) / ReplayGainSettings.STEP_DB).toInt() - 1
    Column(Modifier.fillMaxWidth().padding(horizontal = ScreenMargin).alpha(if (enabled) 1f else DIMMED_ALPHA)) {
        Row(Modifier.fillMaxWidth().padding(top = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(
                text = label,
                style = MaterialTheme.typography.bodyLarge,
                color = MaterialTheme.colorScheme.onSurface,
                modifier = Modifier.weight(1f),
            )
            Text(
                text = stringResource(R.string.settings_gain_db, gainText(valueDb)),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        // The slider of Material 3 is 44 dp high and keeps its semantics on that part. The rule of the app asks for 48 dp, so the row of 48 dp
        // takes over the semantics of the slider: the label, the range with the value in dB, the step, and the state.
        val range = ReplayGainSettings.MIN_DB..ReplayGainSettings.MAX_DB
        val valueText = stringResource(R.string.settings_gain_db, gainText(valueDb))
        Slider(
            value = valueDb,
            onValueChange = { onChange(ReplayGainSettings.limited(it)) },
            valueRange = range,
            steps = steps,
            enabled = enabled,
            modifier = Modifier.requiredHeight(48.dp).testTag(tag).clearAndSetSemantics {
                contentDescription = label
                stateDescription = valueText
                progressBarRangeInfo = ProgressBarRangeInfo(valueDb, range, steps)
                if (!enabled) disabled()
                setProgress { target ->
                    onChange(ReplayGainSettings.limited(target))
                    true
                }
            },
        )
    }
}

/** The gain with its sign and one decimal: "+3.5", "−6.0", "0.0". */
internal fun gainText(db: Float): String {
    val text = "%.1f".format(java.util.Locale.ROOT, kotlin.math.abs(db))
    return when {
        db > 0f -> "+$text"
        db < 0f -> "−$text"
        else -> text
    }
}
