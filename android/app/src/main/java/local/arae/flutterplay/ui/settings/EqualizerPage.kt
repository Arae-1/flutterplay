// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.settings

import android.content.Context
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredHeight
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Slider
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.platform.LocalContext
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
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import local.arae.flutterplay.R
import local.arae.flutterplay.core.EqualizerPresetView
import local.arae.flutterplay.data.AppSettings
import local.arae.flutterplay.data.EqualizerSettings
import local.arae.flutterplay.data.EqualizerUserPreset
import local.arae.flutterplay.ui.common.DIMMED_ALPHA
import local.arae.flutterplay.ui.common.LocalCore
import local.arae.flutterplay.ui.common.ScreenMargin

object EqualizerTags {
    const val Enabled = "eq-enabled"
    const val Preset = "eq-preset"
    const val SavePreset = "eq-save-preset"
    const val DeletePreset = "eq-delete-preset"
    const val AutoHeadroom = "eq-auto-headroom"
    const val Preamp = "eq-preamp"
    fun band(index: Int) = "eq-band-$index"
}

private data class PresetChoice(
    val id: String,
    val label: String,
    val preampDb: Float,
    val gainsDb: List<Float>,
    val isUser: Boolean,
)

@Composable
fun EqualizerPage(settings: AppSettings, model: SettingsModel, onBack: () -> Unit) {
    val core = LocalCore.current
    val eq = settings.equalizer
    var draftEq by remember(eq) { mutableStateOf(eq) }
    val applyDraft: (EqualizerSettings) -> Unit = { next ->
        if (next != draftEq) {
            draftEq = next
            core.library.setEqualizer(next.toCore())
        }
    }
    val commitDraft: () -> Unit = {
        if (draftEq != eq) {
            val committed = draftEq
            model.change { it.copy(equalizer = committed) }
        }
    }
    val context = LocalContext.current
    val eqState by core.equalizer.collectAsStateWithLifecycle()
    val builtIn = remember(core) { core.library.builtInEqualizerPresets() }
    val choices = remember(builtIn, settings.equalizerUserPresets, context) {
        builtIn.map { preset ->
            PresetChoice(
                id = preset.id,
                label = builtInPresetName(context, preset),
                preampDb = preset.preampDb.toFloat(),
                gainsDb = preset.gainsDb.map { it.toFloat() },
                isUser = false,
            )
        } + settings.equalizerUserPresets.map { preset ->
            PresetChoice(
                id = preset.id,
                label = preset.name,
                preampDb = preset.preampDb,
                gainsDb = preset.gainsDb,
                isUser = true,
            )
        }
    }
    val activePresetId = eqState?.currentPreset
    val activeChoice = choices.firstOrNull { it.id == activePresetId }
    val customLabel = stringResource(R.string.eq_preset_custom)
    var saveDialogOpen by remember { mutableStateOf(false) }

    SettingsPage(title = stringResource(R.string.settings_equalizer), onBack = onBack) {
        SwitchRow(
            label = stringResource(R.string.eq_enabled),
            checked = eq.enabled,
            onChange = { checked -> model.change { it.copy(equalizer = it.equalizer.copy(enabled = checked)) } },
            modifier = Modifier.testTag(EqualizerTags.Enabled),
        )

        SectionLabel(stringResource(R.string.eq_presets))
        ChoiceRow(
            label = stringResource(R.string.eq_preset_label),
            choices = choices,
            selected = activeChoice,
            text = { it?.label ?: customLabel },
            onSelect = { choice ->
                if (choice != null) {
                    model.change {
                        it.copy(
                            equalizer = it.equalizer.copy(
                                preampDb = EqualizerSettings.limited(choice.preampDb),
                                gainsDb = List(EqualizerSettings.BANDS) { idx ->
                                    EqualizerSettings.limited(choice.gainsDb.getOrElse(idx) { 0f })
                                },
                            ),
                        )
                    }
                }
            },
            tag = EqualizerTags.Preset,
        )
        Row(
            modifier = Modifier.fillMaxWidth().padding(horizontal = ScreenMargin, vertical = 8.dp),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            OutlinedButton(
                onClick = { saveDialogOpen = true },
                shapes = ButtonDefaults.shapes(),
                modifier = Modifier.weight(1f).requiredHeight(48.dp).testTag(EqualizerTags.SavePreset),
            ) {
                Text(stringResource(R.string.eq_save_preset))
            }
            if (activeChoice?.isUser == true) {
                OutlinedButton(
                    onClick = {
                        val removeId = activeChoice.id
                        model.change {
                            it.copy(equalizerUserPresets = it.equalizerUserPresets.filterNot { p -> p.id == removeId })
                        }
                    },
                    shapes = ButtonDefaults.shapes(),
                    modifier = Modifier.weight(1f).requiredHeight(48.dp).testTag(EqualizerTags.DeletePreset),
                ) {
                    Text(stringResource(R.string.eq_delete_preset))
                }
            }
        }

        SectionLabel(stringResource(R.string.eq_preamp_section))
        SwitchRow(
            label = stringResource(R.string.eq_auto_headroom),
            checked = eq.autoHeadroom,
            onChange = { checked -> model.change { it.copy(equalizer = it.equalizer.copy(autoHeadroom = checked)) } },
            enabled = eq.enabled,
            modifier = Modifier.testTag(EqualizerTags.AutoHeadroom),
        )
        val headroomDb = eqState?.settings?.headroomDb?.toFloat() ?: 0f
        if (eq.enabled && eq.autoHeadroom && headroomDb > 0.05f) {
            Text(
                text = stringResource(R.string.eq_headroom_reduction, gainText(-headroomDb)),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(horizontal = ScreenMargin, vertical = 4.dp),
            )
        }
        EqDbSliderRow(
            label = stringResource(R.string.settings_replay_gain_preamp),
            valueDb = draftEq.preampDb,
            enabled = eq.enabled,
            onChange = { db -> applyDraft(draftEq.copy(preampDb = db)) },
            onChangeFinished = commitDraft,
            tag = EqualizerTags.Preamp,
        )

        SectionLabel(stringResource(R.string.eq_bands))
        for (band in 0 until EqualizerSettings.BANDS) {
            val freqLabel = bandFrequencyLabel(EqualizerSettings.FREQUENCIES_HZ[band])
            val gainDb = draftEq.gainsDb.getOrElse(band) { 0f }
            EqDbSliderRow(
                label = freqLabel,
                valueDb = gainDb,
                enabled = eq.enabled,
                onChange = { db -> applyDraft(draftEq.withBand(band, db)) },
                onChangeFinished = commitDraft,
                tag = EqualizerTags.band(band),
            )
        }
    }

    if (saveDialogOpen) {
        SavePresetDialog(
            onDismiss = { saveDialogOpen = false },
            onSave = { name ->
                saveDialogOpen = false
                val preset = EqualizerUserPreset(
                    id = "user:${System.currentTimeMillis()}",
                    name = name.trim(),
                    preampDb = draftEq.preampDb,
                    gainsDb = draftEq.gainsDb,
                )
                model.change { it.copy(equalizerUserPresets = it.equalizerUserPresets + preset) }
            },
        )
    }
}

@Composable
private fun EqDbSliderRow(
    label: String,
    valueDb: Float,
    enabled: Boolean,
    onChange: (Float) -> Unit,
    onChangeFinished: () -> Unit,
    tag: String,
) {
    val steps = ((EqualizerSettings.MAX_DB - EqualizerSettings.MIN_DB) / EqualizerSettings.STEP_DB).toInt() - 1
    val range = EqualizerSettings.MIN_DB..EqualizerSettings.MAX_DB
    val valueText = stringResource(R.string.settings_gain_db, gainText(valueDb))
    Column(
        Modifier
            .fillMaxWidth()
            .padding(horizontal = ScreenMargin)
            .alpha(if (enabled) 1f else DIMMED_ALPHA),
    ) {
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
            value = valueDb,
            onValueChange = { onChange(EqualizerSettings.limited(it)) },
            onValueChangeFinished = onChangeFinished,
            valueRange = range,
            steps = steps,
            enabled = enabled,
            modifier = Modifier.requiredHeight(48.dp).testTag(tag).clearAndSetSemantics {
                contentDescription = label
                stateDescription = valueText
                progressBarRangeInfo = ProgressBarRangeInfo(valueDb, range, steps)
                if (!enabled) disabled()
                setProgress { target ->
                    onChange(EqualizerSettings.limited(target))
                    onChangeFinished()
                    true
                }
            },
        )
    }
}

@Composable
private fun SavePresetDialog(onDismiss: () -> Unit, onSave: (String) -> Unit) {
    var name by remember { mutableStateOf("") }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.eq_save_preset)) },
        text = {
            Column {
                OutlinedTextField(
                    value = name,
                    onValueChange = { name = it },
                    label = { Text(stringResource(R.string.eq_preset_name)) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
                Spacer(Modifier.height(4.dp))
            }
        },
        confirmButton = {
            Button(
                onClick = { onSave(name) },
                enabled = name.isNotBlank(),
                shapes = ButtonDefaults.shapes(),
            ) {
                Text(stringResource(R.string.eq_save))
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss, shapes = ButtonDefaults.shapes()) {
                Text(stringResource(R.string.action_cancel))
            }
        },
    )
}

private fun bandFrequencyLabel(hz: Float): String =
    if (hz >= 1000f) {
        val khz = (hz / 1000f).toInt()
        "$khz kHz"
    } else {
        "${kotlin.math.round(hz).toInt()} Hz"
    }

private fun builtInPresetName(context: Context, preset: EqualizerPresetView): String = when (preset.id) {
    "flat" -> context.getString(R.string.eq_preset_flat)
    "bass-boost" -> context.getString(R.string.eq_preset_bass_boost)
    "treble-boost" -> context.getString(R.string.eq_preset_treble_boost)
    "loudness" -> context.getString(R.string.eq_preset_loudness)
    "vocal" -> context.getString(R.string.eq_preset_vocal)
    "rock" -> context.getString(R.string.eq_preset_rock)
    "pop" -> context.getString(R.string.eq_preset_pop)
    "jazz" -> context.getString(R.string.eq_preset_jazz)
    "classical" -> context.getString(R.string.eq_preset_classical)
    "electronic" -> context.getString(R.string.eq_preset_electronic)
    else -> preset.name.ifBlank { preset.id }
}
