// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.settings

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredHeight
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.FilledTonalIconButton
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import local.arae.flutterplay.R
import local.arae.flutterplay.data.AppSettings
import local.arae.flutterplay.data.CoverVisualiserPlacement
import local.arae.flutterplay.data.VisualiserColourMode
import local.arae.flutterplay.data.VisualiserGradientMode
import local.arae.flutterplay.data.VisualiserIdleStyle
import local.arae.flutterplay.data.VisualiserPreset
import local.arae.flutterplay.data.VisualiserPresets
import local.arae.flutterplay.data.VisualiserSettings
import local.arae.flutterplay.data.VisualiserStyle
import local.arae.flutterplay.data.VisualiserSymmetry
import local.arae.flutterplay.ui.common.ConfirmDialog
import local.arae.flutterplay.ui.common.PressShapes
import local.arae.flutterplay.ui.common.PressSurface
import local.arae.flutterplay.ui.common.RowPressedRadius
import local.arae.flutterplay.ui.common.RowRadius
import local.arae.flutterplay.ui.common.ScreenMargin
import local.arae.flutterplay.ui.player.VisualiserTags
import local.arae.flutterplay.ui.player.VisualiserView
import local.arae.flutterplay.ui.player.labelRes
import kotlin.math.roundToInt

private enum class ColourSlot { Base, Mid, Tip }

private val VISUALISER_SWATCHES = listOf(
    0xFF6750A4.toInt(),
    0xFF2EC4B6.toInt(),
    0xFF22C55E.toInt(),
    0xFFFACC15.toInt(),
    0xFFE86F51.toInt(),
    0xFFEF4444.toInt(),
    0xFF3B82F6.toInt(),
    0xFFEC4899.toInt(),
)

/**
 * Full visualiser customisation page with a pinned live preview, built-in and custom presets,
 * placement toggles, 10-style selector, shape/colour controls, and audio response tuning.
 */
@Composable
fun VisualiserSettingsPage(
    settings: AppSettings,
    model: SettingsModel,
    onBack: () -> Unit,
) {
    val vis = settings.visualiser
    val updateVis: ((VisualiserSettings) -> VisualiserSettings) -> Unit = { transform ->
        model.change { it.copy(visualiser = transform(it.visualiser)) }
    }
    var confirmReset by remember { mutableStateOf(false) }
    var saveDialogOpen by remember { mutableStateOf(false) }
    var pendingDeletePreset by remember { mutableStateOf<VisualiserPreset?>(null) }
    var pickingColourSlot by remember { mutableStateOf<ColourSlot?>(null) }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .statusBarsPadding()
            .navigationBarsPadding(),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .height(80.dp)
                .padding(horizontal = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            FilledTonalIconButton(
                onClick = onBack,
                shapes = IconButtonDefaults.shapes(),
                modifier = Modifier.size(48.dp),
            ) {
                Icon(painterResource(R.drawable.ic_arrow_back), contentDescription = stringResource(R.string.action_back))
            }
            Spacer(Modifier.width(16.dp))
            Text(
                text = stringResource(R.string.settings_visualiser),
                style = MaterialTheme.typography.headlineMedium,
                color = MaterialTheme.colorScheme.onSurface,
                modifier = Modifier.weight(1f),
            )
            TextButton(
                onClick = { confirmReset = true },
                modifier = Modifier.testTag("visualiser-reset"),
            ) {
                Text(stringResource(R.string.settings_reset))
            }
        }

        // Pinned live preview card at the top so changes are immediately visible while scrolling.
        val previewSurface = MaterialTheme.colorScheme.surfaceContainerHighest
        Surface(
            color = previewSurface,
            shape = RoundedCornerShape(20.dp),
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = ScreenMargin)
                .height(132.dp),
        ) {
            Box(modifier = Modifier.fillMaxSize()) {
                VisualiserView(
                    settings = vis,
                    previewMode = true,
                    surfaceColor = previewSurface,
                    onCycleStyle = { updateVis { it.copy(style = it.style.next()) } },
                    modifier = Modifier
                        .fillMaxSize()
                        .padding(12.dp)
                        .testTag(VisualiserTags.Preview),
                )
                Surface(
                    color = MaterialTheme.colorScheme.surfaceContainer.copy(alpha = 0.82f),
                    shape = RoundedCornerShape(10.dp),
                    modifier = Modifier
                        .align(Alignment.TopEnd)
                        .padding(8.dp),
                ) {
                    Text(
                        text = stringResource(vis.style.labelRes()),
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.padding(horizontal = 8.dp, vertical = 4.dp),
                    )
                }
            }
        }
        Spacer(Modifier.height(8.dp))

        Column(
            modifier = Modifier
                .weight(1f)
                .fillMaxWidth()
                .testTag(SETTINGS_PAGE_TAG)
                .verticalScroll(rememberScrollState()),
        ) {
            SwitchRow(
                label = stringResource(R.string.settings_visualiser_enabled),
                checked = vis.enabled,
                onChange = { v -> updateVis { it.copy(enabled = v) } },
                modifier = Modifier.testTag("visualiser-enabled"),
            )

            // Presets
            SectionLabel(stringResource(R.string.settings_visualiser_presets))
            PresetStrip(
                builtIn = VisualiserPresets.builtIn,
                custom = vis.customPresets,
                onApply = { preset -> updateVis { it.applyPreset(preset) } },
                onRequestDelete = { preset -> pendingDeletePreset = preset },
            )
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = ScreenMargin, vertical = 8.dp),
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                OutlinedButton(
                    onClick = { saveDialogOpen = true },
                    shapes = ButtonDefaults.shapes(),
                    modifier = Modifier.requiredHeight(44.dp).testTag("visualiser-save-preset"),
                ) {
                    Text(stringResource(R.string.settings_visualiser_save_preset))
                }
            }

            // Placement
            SectionLabel(stringResource(R.string.settings_visualiser_placement))
            ChoiceRow(
                label = stringResource(R.string.settings_visualiser_cover_placement),
                choices = CoverVisualiserPlacement.entries,
                selected = vis.coverPlacement,
                text = { stringResource(it.labelRes()) },
                onSelect = { placement -> updateVis { it.copy(coverPlacement = placement) } },
                tag = "visualiser-cover-placement",
            )
            SwitchRow(
                label = stringResource(R.string.settings_visualiser_sheet_backdrop),
                checked = vis.showInSheetBackdrop,
                onChange = { v -> updateVis { it.copy(showInSheetBackdrop = v) } },
                modifier = Modifier.testTag("visualiser-sheet-backdrop"),
            )
            SwitchRow(
                label = stringResource(R.string.settings_visualiser_strip),
                checked = vis.showInStrip,
                onChange = { v -> updateVis { it.copy(showInStrip = v) } },
                modifier = Modifier.testTag("visualiser-strip-toggle"),
            )
            if (vis.showInStrip) {
                VisualiserSliderRow(
                    label = stringResource(R.string.settings_visualiser_strip_height),
                    valueText = "${vis.stripHeightDp} dp",
                    value = vis.stripHeightDp.toFloat(),
                    range = VisualiserSettings.MIN_STRIP_HEIGHT_DP.toFloat()..VisualiserSettings.MAX_STRIP_HEIGHT_DP.toFloat(),
                    steps = (VisualiserSettings.MAX_STRIP_HEIGHT_DP - VisualiserSettings.MIN_STRIP_HEIGHT_DP) / 4 - 1,
                    onChange = { v -> updateVis { it.copy(stripHeightDp = VisualiserSettings.limitedStripHeightDp(v.roundToInt())) } },
                    tag = "visualiser-strip-height",
                )
            }
            SwitchRow(
                label = stringResource(R.string.settings_visualiser_mini_player),
                checked = vis.showInMiniPlayer,
                onChange = { v -> updateVis { it.copy(showInMiniPlayer = v) } },
                modifier = Modifier.testTag("visualiser-mini-player"),
            )
            VisualiserSliderRow(
                label = stringResource(R.string.settings_visualiser_backdrop_opacity),
                valueText = "${(vis.backdropOpacity * 100f).roundToInt()}%",
                value = vis.backdropOpacity,
                range = VisualiserSettings.MIN_BACKDROP_OPACITY..VisualiserSettings.MAX_BACKDROP_OPACITY,
                steps = 14,
                onChange = { v -> updateVis { it.copy(backdropOpacity = VisualiserSettings.limitedBackdropOpacity(v)) } },
                tag = "visualiser-backdrop-opacity",
            )

            // Style (10-style grid)
            SectionLabel(stringResource(R.string.settings_visualiser_style))
            StyleGrid(
                selected = vis.style,
                onSelect = { style -> updateVis { it.copy(style = style) } },
            )

            // Shape
            SectionLabel(stringResource(R.string.settings_visualiser_shape))
            BandDensityRow(
                selected = vis.barCount,
                onSelect = { count -> updateVis { it.copy(barCount = VisualiserSettings.limitedBarCount(count)) } },
            )
            VisualiserSliderRow(
                label = stringResource(R.string.settings_visualiser_bar_gap),
                valueText = "${(vis.barGap * 100f).roundToInt()}%",
                value = vis.barGap,
                range = VisualiserSettings.MIN_BAR_GAP..VisualiserSettings.MAX_BAR_GAP,
                steps = 11,
                onChange = { v -> updateVis { it.copy(barGap = VisualiserSettings.limitedBarGap(v)) } },
                tag = "visualiser-bar-gap",
            )
            VisualiserSliderRow(
                label = stringResource(R.string.settings_visualiser_corner_radius),
                valueText = "${(vis.cornerRadius * 100f).roundToInt()}%",
                value = vis.cornerRadius,
                range = VisualiserSettings.MIN_CORNER_RADIUS..VisualiserSettings.MAX_CORNER_RADIUS,
                steps = 19,
                onChange = { v -> updateVis { it.copy(cornerRadius = VisualiserSettings.limitedCornerRadius(v)) } },
                tag = "visualiser-corner-radius",
            )
            SwitchRow(
                label = stringResource(R.string.settings_visualiser_peak_hold),
                checked = vis.peakHold,
                onChange = { v -> updateVis { it.copy(peakHold = v) } },
                modifier = Modifier.testTag("visualiser-peak-hold"),
            )
            if (vis.peakHold) {
                VisualiserSliderRow(
                    label = stringResource(R.string.settings_visualiser_peak_hold_ms),
                    valueText = "${vis.peakHoldMs} ms",
                    value = vis.peakHoldMs.toFloat(),
                    range = VisualiserSettings.MIN_PEAK_HOLD_MS.toFloat()..VisualiserSettings.MAX_PEAK_HOLD_MS.toFloat(),
                    steps = 18,
                    onChange = { v -> updateVis { it.copy(peakHoldMs = VisualiserSettings.limitedPeakHoldMs(v.roundToInt())) } },
                    tag = "visualiser-peak-hold-ms",
                )
                VisualiserSliderRow(
                    label = stringResource(R.string.settings_visualiser_peak_fall_speed),
                    valueText = "%.1fx".format(vis.peakFallSpeed),
                    value = vis.peakFallSpeed,
                    range = VisualiserSettings.MIN_PEAK_FALL_SPEED..VisualiserSettings.MAX_PEAK_FALL_SPEED,
                    steps = 27,
                    onChange = { v -> updateVis { it.copy(peakFallSpeed = VisualiserSettings.limitedPeakFallSpeed(v)) } },
                    tag = "visualiser-peak-fall-speed",
                )
            }
            ChoiceRow(
                label = stringResource(R.string.settings_visualiser_symmetry),
                choices = VisualiserSymmetry.entries,
                selected = vis.symmetry,
                text = { stringResource(it.labelRes()) },
                onSelect = { sym -> updateVis { it.copy(symmetry = sym) } },
                tag = "visualiser-symmetry",
            )
            ChoiceRow(
                label = stringResource(R.string.settings_visualiser_idle),
                choices = VisualiserIdleStyle.entries,
                selected = vis.idleStyle,
                text = { stringResource(it.labelRes()) },
                onSelect = { idle -> updateVis { it.copy(idleStyle = idle) } },
                tag = "visualiser-idle",
            )
            SwitchRow(
                label = stringResource(R.string.settings_visualiser_waveform_smooth),
                checked = vis.waveformSmooth,
                onChange = { v -> updateVis { it.copy(waveformSmooth = v) } },
                modifier = Modifier.testTag("visualiser-waveform-smooth"),
            )
            SwitchRow(
                label = stringResource(R.string.settings_visualiser_glow),
                checked = vis.glow,
                onChange = { v -> updateVis { it.copy(glow = v) } },
                modifier = Modifier.testTag("visualiser-glow"),
            )
            VisualiserSliderRow(
                label = stringResource(R.string.settings_visualiser_opacity),
                valueText = "${(vis.opacity * 100f).roundToInt()}%",
                value = vis.opacity,
                range = VisualiserSettings.MIN_OPACITY..VisualiserSettings.MAX_OPACITY,
                steps = 17,
                onChange = { v -> updateVis { it.copy(opacity = VisualiserSettings.limitedOpacity(v)) } },
                tag = "visualiser-opacity",
            )

            // Colour
            SectionLabel(stringResource(R.string.settings_visualiser_colour))
            ChoiceRow(
                label = stringResource(R.string.settings_visualiser_colour_mode),
                choices = VisualiserColourMode.entries,
                selected = vis.colourMode,
                text = { stringResource(it.labelRes()) },
                onSelect = { mode -> updateVis { it.copy(colourMode = mode) } },
                tag = "visualiser-colour-mode",
            )
            ChoiceRow(
                label = stringResource(R.string.settings_visualiser_gradient_mode),
                choices = VisualiserGradientMode.entries,
                selected = vis.gradientMode,
                text = { stringResource(it.labelRes()) },
                onSelect = { mode -> updateVis { it.copy(gradientMode = mode) } },
                tag = "visualiser-gradient-mode",
            )
            if (vis.colourMode == VisualiserColourMode.CustomGradient) {
                SwitchRow(
                    label = stringResource(R.string.settings_visualiser_three_stop),
                    checked = vis.useThreeStop,
                    onChange = { v -> updateVis { it.copy(useThreeStop = v) } },
                    modifier = Modifier.testTag("visualiser-three-stop"),
                )
            }
            if (vis.colourMode == VisualiserColourMode.CustomSolid || vis.colourMode == VisualiserColourMode.CustomGradient) {
                ColourPickerRow(
                    label = stringResource(R.string.settings_visualiser_colour_base),
                    argb = vis.customColourArgb,
                    onClick = { pickingColourSlot = ColourSlot.Base },
                    tag = "visualiser-colour-base",
                )
            }
            if (vis.colourMode == VisualiserColourMode.CustomGradient && vis.useThreeStop) {
                ColourPickerRow(
                    label = stringResource(R.string.settings_visualiser_colour_mid),
                    argb = vis.midColourArgb,
                    onClick = { pickingColourSlot = ColourSlot.Mid },
                    tag = "visualiser-colour-mid",
                )
            }
            if (vis.colourMode == VisualiserColourMode.CustomGradient) {
                ColourPickerRow(
                    label = stringResource(R.string.settings_visualiser_colour_tip),
                    argb = vis.secondColourArgb,
                    onClick = { pickingColourSlot = ColourSlot.Tip },
                    tag = "visualiser-colour-tip",
                )
            }
            SwitchRow(
                label = stringResource(R.string.settings_visualiser_vertical_fade),
                checked = vis.verticalFade,
                onChange = { v -> updateVis { it.copy(verticalFade = v) } },
                modifier = Modifier.testTag("visualiser-vertical-fade"),
            )
            SwitchRow(
                label = stringResource(R.string.settings_visualiser_contrast),
                checked = vis.enforceContrast,
                onChange = { v -> updateVis { it.copy(enforceContrast = v) } },
                modifier = Modifier.testTag("visualiser-contrast"),
            )

            // Audio & Motion
            SectionLabel(stringResource(R.string.settings_visualiser_audio_motion))
            val sensInt = vis.sensitivityDb.roundToInt()
            VisualiserSliderRow(
                label = stringResource(R.string.settings_visualiser_sensitivity),
                valueText = if (sensInt > 0) "+$sensInt dB" else "$sensInt dB",
                value = vis.sensitivityDb,
                range = VisualiserSettings.MIN_SENSITIVITY_DB..VisualiserSettings.MAX_SENSITIVITY_DB,
                steps = (VisualiserSettings.MAX_SENSITIVITY_DB - VisualiserSettings.MIN_SENSITIVITY_DB).toInt() - 1,
                onChange = { v -> updateVis { it.copy(sensitivityDb = VisualiserSettings.limitedSensitivity(v)) } },
                tag = "visualiser-sensitivity",
            )
            val tiltText = if (vis.frequencyTiltDb > 0f) "+%.1f dB".format(vis.frequencyTiltDb) else "%.1f dB".format(vis.frequencyTiltDb)
            VisualiserSliderRow(
                label = stringResource(R.string.settings_visualiser_tilt),
                valueText = tiltText,
                value = vis.frequencyTiltDb,
                range = VisualiserSettings.MIN_FREQUENCY_TILT_DB..VisualiserSettings.MAX_FREQUENCY_TILT_DB,
                steps = ((VisualiserSettings.MAX_FREQUENCY_TILT_DB - VisualiserSettings.MIN_FREQUENCY_TILT_DB) * 2f).toInt() - 1,
                onChange = { v -> updateVis { it.copy(frequencyTiltDb = VisualiserSettings.limitedFrequencyTilt(v)) } },
                tag = "visualiser-tilt",
            )
            VisualiserSliderRow(
                label = stringResource(R.string.settings_visualiser_attack),
                valueText = "${vis.attackMs} ms",
                value = vis.attackMs.toFloat(),
                range = VisualiserSettings.MIN_ATTACK_MS.toFloat()..VisualiserSettings.MAX_ATTACK_MS.toFloat(),
                steps = (VisualiserSettings.MAX_ATTACK_MS - VisualiserSettings.MIN_ATTACK_MS) / 5 - 1,
                onChange = { v -> updateVis { it.copy(attackMs = VisualiserSettings.limitedAttackMs(v.roundToInt())) } },
                tag = "visualiser-attack",
            )
            VisualiserSliderRow(
                label = stringResource(R.string.settings_visualiser_release),
                valueText = "${vis.releaseMs} ms",
                value = vis.releaseMs.toFloat(),
                range = VisualiserSettings.MIN_RELEASE_MS.toFloat()..VisualiserSettings.MAX_RELEASE_MS.toFloat(),
                steps = (VisualiserSettings.MAX_RELEASE_MS - VisualiserSettings.MIN_RELEASE_MS) / 20 - 1,
                onChange = { v -> updateVis { it.copy(releaseMs = VisualiserSettings.limitedReleaseMs(v.roundToInt())) } },
                tag = "visualiser-release",
            )
            VisualiserSliderRow(
                label = stringResource(R.string.settings_visualiser_sync_offset),
                valueText = "${vis.syncOffsetMs} ms",
                value = vis.syncOffsetMs.toFloat(),
                range = VisualiserSettings.MIN_SYNC_OFFSET_MS.toFloat()..VisualiserSettings.MAX_SYNC_OFFSET_MS.toFloat(),
                steps = (VisualiserSettings.MAX_SYNC_OFFSET_MS - VisualiserSettings.MIN_SYNC_OFFSET_MS) / 10 - 1,
                onChange = { v -> updateVis { it.copy(syncOffsetMs = VisualiserSettings.limitedSyncOffsetMs(v.roundToInt())) } },
                tag = "visualiser-sync-offset",
            )
            SwitchRow(
                label = stringResource(R.string.settings_visualiser_high_refresh),
                checked = vis.highRefresh,
                onChange = { v -> updateVis { it.copy(highRefresh = v) } },
                modifier = Modifier.testTag("visualiser-high-refresh"),
            )
            Spacer(Modifier.height(24.dp))
        }
    }

    if (confirmReset) {
        ConfirmDialog(
            title = stringResource(R.string.settings_reset_title),
            text = stringResource(R.string.settings_reset_text),
            confirmLabel = stringResource(R.string.settings_reset),
            onConfirm = {
                confirmReset = false
                model.resetVisualiser()
            },
            onDismiss = { confirmReset = false },
            confirmModifier = Modifier.testTag("visualiser-reset-confirm"),
        )
    }

    if (saveDialogOpen) {
        SaveVisualiserPresetDialog(
            onDismiss = { saveDialogOpen = false },
            onSave = { name ->
                saveDialogOpen = false
                updateVis { it.saveCustomPreset(name) }
            },
        )
    }

    pendingDeletePreset?.let { preset ->
        ConfirmDialog(
            title = stringResource(R.string.settings_visualiser_delete_preset),
            text = stringResource(R.string.settings_visualiser_delete_preset_text, preset.name),
            confirmLabel = stringResource(R.string.action_delete),
            onConfirm = {
                pendingDeletePreset = null
                updateVis { it.deleteCustomPreset(preset.id) }
            },
            onDismiss = { pendingDeletePreset = null },
        )
    }

    pickingColourSlot?.let { slot ->
        val initialArgb = when (slot) {
            ColourSlot.Base -> vis.customColourArgb
            ColourSlot.Mid -> vis.midColourArgb
            ColourSlot.Tip -> vis.secondColourArgb
        }
        val titleRes = when (slot) {
            ColourSlot.Base -> R.string.settings_visualiser_colour_base
            ColourSlot.Mid -> R.string.settings_visualiser_colour_mid
            ColourSlot.Tip -> R.string.settings_visualiser_colour_tip
        }
        VisualiserColourDialog(
            title = stringResource(titleRes),
            initial = initialArgb,
            onDismiss = { pickingColourSlot = null },
            onConfirm = { argb ->
                pickingColourSlot = null
                updateVis {
                    when (slot) {
                        ColourSlot.Base -> it.copy(customColourArgb = argb)
                        ColourSlot.Mid -> it.copy(midColourArgb = argb)
                        ColourSlot.Tip -> it.copy(secondColourArgb = argb)
                    }
                }
            },
        )
    }
}

@Composable
private fun PresetStrip(
    builtIn: List<VisualiserPreset>,
    custom: List<VisualiserPreset>,
    onApply: (VisualiserPreset) -> Unit,
    onRequestDelete: (VisualiserPreset) -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .horizontalScroll(rememberScrollState())
            .padding(horizontal = ScreenMargin),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        builtIn.forEach { preset ->
            FilterChip(
                selected = false,
                onClick = { onApply(preset) },
                label = { Text(preset.name, maxLines = 1, overflow = TextOverflow.Ellipsis) },
            )
        }
        custom.forEach { preset ->
            FilterChip(
                selected = false,
                onClick = { onApply(preset) },
                label = { Text(preset.name, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                trailingIcon = {
                    Icon(
                        painter = painterResource(R.drawable.ic_close),
                        contentDescription = stringResource(R.string.settings_visualiser_delete_preset),
                        modifier = Modifier
                            .size(18.dp)
                            .clickable { onRequestDelete(preset) },
                    )
                },
            )
        }
    }
}

@Composable
private fun StyleGrid(
    selected: VisualiserStyle,
    onSelect: (VisualiserStyle) -> Unit,
) {
    val styles = VisualiserStyle.entries
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = ScreenMargin),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        styles.chunked(2).forEach { pair ->
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                pair.forEach { style ->
                    FilterChip(
                        selected = style == selected,
                        onClick = { onSelect(style) },
                        label = {
                            Text(
                                text = stringResource(style.labelRes()),
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        },
                        leadingIcon = if (style == selected) {
                            { Icon(painterResource(R.drawable.ic_check), contentDescription = null, modifier = Modifier.size(18.dp)) }
                        } else {
                            null
                        },
                        modifier = Modifier.weight(1f).testTag("visualiser-style-${style.name}"),
                    )
                }
                if (pair.size == 1) {
                    Spacer(Modifier.weight(1f))
                }
            }
        }
    }
}

@Composable
private fun BandDensityRow(
    selected: Int,
    onSelect: (Int) -> Unit,
) {
    val autoLabel = stringResource(R.string.settings_visualiser_bar_count_auto)
    Column(modifier = Modifier.fillMaxWidth().padding(vertical = 4.dp)) {
        Text(
            text = stringResource(R.string.settings_visualiser_bar_count),
            style = MaterialTheme.typography.bodyLarge,
            color = MaterialTheme.colorScheme.onSurface,
            modifier = Modifier.padding(horizontal = ScreenMargin, vertical = 4.dp),
        )
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .horizontalScroll(rememberScrollState())
                .padding(horizontal = ScreenMargin),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            VisualiserSettings.BAR_COUNT_CHOICES.forEach { count ->
                FilterChip(
                    selected = count == selected,
                    onClick = { onSelect(count) },
                    label = { Text(if (count == 0) autoLabel else count.toString()) },
                )
            }
        }
    }
}

@Composable
private fun VisualiserSliderRow(
    label: String,
    valueText: String,
    value: Float,
    range: ClosedFloatingPointRange<Float>,
    steps: Int,
    onChange: (Float) -> Unit,
    tag: String,
) {
    val clamped = value.coerceIn(range.start, range.endInclusive)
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
            value = clamped,
            onValueChange = onChange,
            valueRange = range,
            steps = steps.coerceAtLeast(0),
            modifier = Modifier
                .requiredHeight(48.dp)
                .testTag(tag)
                .clearAndSetSemantics {
                    contentDescription = label
                    stateDescription = valueText
                    progressBarRangeInfo = ProgressBarRangeInfo(clamped, range, steps.coerceAtLeast(0))
                    setProgress { target ->
                        onChange(target.coerceIn(range.start, range.endInclusive))
                        true
                    }
                },
        )
    }
}

@Composable
private fun ColourPickerRow(
    label: String,
    argb: Int,
    onClick: () -> Unit,
    tag: String,
) {
    PressSurface(
        onClick = onClick,
        modifier = Modifier.fillMaxWidth().height(56.dp).testTag(tag),
        shapes = PressShapes(RowRadius, RowPressedRadius),
        contentAlignment = Alignment.CenterStart,
    ) {
        Row(
            modifier = Modifier.fillMaxWidth().padding(horizontal = ScreenMargin),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = label,
                style = MaterialTheme.typography.bodyLarge,
                color = MaterialTheme.colorScheme.onSurface,
                modifier = Modifier.weight(1f),
            )
            Text(
                text = hexOf(argb),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            Spacer(Modifier.width(12.dp))
            Box(
                modifier = Modifier
                    .size(28.dp)
                    .clip(CircleShape)
                    .background(Color(argb))
                    .border(1.dp, MaterialTheme.colorScheme.outline, CircleShape),
            )
        }
    }
}

@Composable
private fun SaveVisualiserPresetDialog(
    onDismiss: () -> Unit,
    onSave: (String) -> Unit,
) {
    var name by remember { mutableStateOf("") }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.settings_visualiser_save_preset)) },
        text = {
            OutlinedTextField(
                value = name,
                onValueChange = { name = it },
                label = { Text(stringResource(R.string.settings_visualiser_preset_name)) },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
        },
        confirmButton = {
            Button(
                onClick = { onSave(name) },
                enabled = name.isNotBlank(),
                shapes = ButtonDefaults.shapes(),
            ) {
                Text(stringResource(R.string.action_save))
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss, shapes = ButtonDefaults.shapes()) {
                Text(stringResource(R.string.action_cancel))
            }
        },
    )
}

@Composable
private fun VisualiserColourDialog(
    title: String,
    initial: Int,
    onDismiss: () -> Unit,
    onConfirm: (Int) -> Unit,
) {
    val hsv = remember(initial) { FloatArray(3).also { android.graphics.Color.colorToHSV(initial, it) } }
    var hue by remember { mutableFloatStateOf(hsv[0]) }
    var saturation by remember { mutableFloatStateOf(hsv[1]) }
    var brightness by remember { mutableFloatStateOf(hsv[2]) }
    var text by remember { mutableStateOf(hexOf(initial)) }
    val parsed = parseHex(text)

    fun applyArgb(argb: Int) {
        val parts = FloatArray(3).also { android.graphics.Color.colorToHSV(argb, it) }
        hue = parts[0]
        saturation = parts[1]
        brightness = parts[2]
        text = hexOf(argb)
    }

    fun updateFromHsv(h: Float = hue, s: Float = saturation, v: Float = brightness) {
        hue = h
        saturation = s
        brightness = v
        text = hexOf(android.graphics.Color.HSVToColor(floatArrayOf(h, s, v)))
    }

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(title) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Box(
                    Modifier
                        .fillMaxWidth()
                        .height(40.dp)
                        .clip(RoundedCornerShape(12.dp))
                        .background(Color(parsed ?: initial)),
                )
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    VISUALISER_SWATCHES.forEach { swatchArgb ->
                        val isCurrent = parsed == swatchArgb
                        Box(
                            modifier = Modifier
                                .size(28.dp)
                                .clip(CircleShape)
                                .background(Color(swatchArgb))
                                .border(
                                    BorderStroke(if (isCurrent) 2.5.dp else 1.dp, if (isCurrent) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.outline),
                                    CircleShape,
                                )
                                .clickable { applyArgb(swatchArgb) },
                        )
                    }
                }
                Slider(
                    value = hue,
                    onValueChange = { updateFromHsv(h = it) },
                    valueRange = 0f..360f,
                )
                Slider(
                    value = saturation,
                    onValueChange = { updateFromHsv(s = it) },
                    valueRange = 0f..1f,
                )
                Slider(
                    value = brightness,
                    onValueChange = { updateFromHsv(v = it) },
                    valueRange = 0f..1f,
                )
                OutlinedTextField(
                    value = text,
                    onValueChange = { value ->
                        text = value.take(7)
                        parseHex(text)?.let { argb ->
                            val parts = FloatArray(3).also { android.graphics.Color.colorToHSV(argb, it) }
                            hue = parts[0]
                            saturation = parts[1]
                            brightness = parts[2]
                        }
                    },
                    label = { Text(stringResource(R.string.settings_seed_hex)) },
                    singleLine = true,
                    isError = parsed == null,
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Ascii),
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        },
        confirmButton = {
            TextButton(
                onClick = { parsed?.let(onConfirm) },
                enabled = parsed != null,
                shapes = ButtonDefaults.shapes(),
            ) {
                Text(stringResource(R.string.action_ok))
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss, shapes = ButtonDefaults.shapes()) {
                Text(stringResource(R.string.action_cancel))
            }
        },
    )
}

private fun CoverVisualiserPlacement.labelRes(): Int = when (this) {
    CoverVisualiserPlacement.Off -> R.string.visualiser_cover_off
    CoverVisualiserPlacement.BehindArt -> R.string.visualiser_cover_behind
    CoverVisualiserPlacement.AroundArt -> R.string.visualiser_cover_around
    CoverVisualiserPlacement.ToggleFull -> R.string.visualiser_cover_toggle
}

private fun VisualiserSymmetry.labelRes(): Int = when (this) {
    VisualiserSymmetry.None -> R.string.visualiser_symmetry_none
    VisualiserSymmetry.CenterOut -> R.string.visualiser_symmetry_center_out
    VisualiserSymmetry.EdgesIn -> R.string.visualiser_symmetry_edges_in
    VisualiserSymmetry.Reversed -> R.string.visualiser_symmetry_reversed
}

private fun VisualiserIdleStyle.labelRes(): Int = when (this) {
    VisualiserIdleStyle.Hidden -> R.string.visualiser_idle_hidden
    VisualiserIdleStyle.Baseline -> R.string.visualiser_idle_baseline
    VisualiserIdleStyle.Breathe -> R.string.visualiser_idle_breathe
}

private fun VisualiserColourMode.labelRes(): Int = when (this) {
    VisualiserColourMode.ThemeAccent -> R.string.visualiser_colour_theme
    VisualiserColourMode.AlbumPalette -> R.string.visualiser_colour_album
    VisualiserColourMode.CustomSolid -> R.string.visualiser_colour_custom_solid
    VisualiserColourMode.CustomGradient -> R.string.visualiser_colour_custom_gradient
    VisualiserColourMode.Spectrum -> R.string.visualiser_colour_spectrum
    VisualiserColourMode.EnergyReactive -> R.string.visualiser_colour_energy
}

private fun VisualiserGradientMode.labelRes(): Int = when (this) {
    VisualiserGradientMode.None -> R.string.visualiser_gradient_none
    VisualiserGradientMode.Vertical -> R.string.visualiser_gradient_vertical
    VisualiserGradientMode.PerBar -> R.string.visualiser_gradient_per_bar
    VisualiserGradientMode.Horizontal -> R.string.visualiser_gradient_horizontal
    VisualiserGradientMode.Radial -> R.string.visualiser_gradient_radial
}
