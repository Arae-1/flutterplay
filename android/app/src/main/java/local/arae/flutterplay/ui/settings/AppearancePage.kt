// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.settings

import local.arae.flutterplay.ui.common.rememberPressSource
import local.arae.flutterplay.ui.common.pressClickable
import local.arae.flutterplay.ui.common.PressShapes
import local.arae.flutterplay.ui.common.PressSelectSurface
import local.arae.flutterplay.ui.common.PressArea
import androidx.compose.material3.ButtonDefaults
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Slider
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.ButtonGroupDefaults
import androidx.compose.material3.ToggleButton
import androidx.compose.material3.ToggleButtonDefaults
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
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.dp
import local.arae.flutterplay.R
import local.arae.flutterplay.data.AppSettings
import local.arae.flutterplay.data.ColorSourceKind
import local.arae.flutterplay.ui.common.ScreenMargin
import local.arae.flutterplay.ui.theme.SeedPresets
import local.arae.flutterplay.ui.theme.ThemeMode

/** The test tag of the swatch of a seed colour: the index of the preset, or [CUSTOM_SWATCH] for the custom colour. */
fun swatchTag(index: Int) = "swatch-$index"

const val CUSTOM_SWATCH = -1

/** Appearance: the mode, the colour source, the preview, and the pure black background (ANDROID_DESIGN.md, section 7.11). */
@Composable
fun AppearancePage(settings: AppSettings, model: SettingsModel, onBack: () -> Unit) {
    SettingsPage(title = stringResource(R.string.settings_appearance), onBack = onBack, onReset = model::resetAppearance) {
        SectionLabel(stringResource(R.string.settings_mode))
        ModeButtons(selected = settings.themeMode, onSelect = { mode -> model.change { it.copy(themeMode = mode) } })
        SectionLabel(stringResource(R.string.settings_colour_source))
        SourceCard(
            selected = settings.colorSource == ColorSourceKind.Wallpaper,
            title = stringResource(R.string.settings_source_wallpaper),
            summary = stringResource(R.string.settings_source_wallpaper_summary),
            onSelect = { model.change { it.copy(colorSource = ColorSourceKind.Wallpaper) } },
        )
        Spacer(Modifier.height(8.dp))
        SourceCard(
            selected = settings.colorSource == ColorSourceKind.Seed,
            title = stringResource(R.string.settings_source_seed),
            summary = null,
            onSelect = { model.change { it.copy(colorSource = ColorSourceKind.Seed) } },
        )
        Swatches(
            seed = settings.seedArgb,
            selected = settings.colorSource == ColorSourceKind.Seed,
            onSeed = { argb -> model.change { it.copy(colorSource = ColorSourceKind.Seed, seedArgb = argb) } },
        )
        SourceCard(
            selected = settings.colorSource == ColorSourceKind.AlbumArt,
            title = stringResource(R.string.settings_source_album_art),
            summary = stringResource(R.string.settings_source_album_art_summary),
            onSelect = { model.change { it.copy(colorSource = ColorSourceKind.AlbumArt) } },
        )
        SectionLabel(stringResource(R.string.settings_preview))
        PreviewStrip()
        Spacer(Modifier.height(16.dp))
        SwitchRow(
            label = stringResource(R.string.settings_pure_black),
            checked = settings.pureBlack,
            onChange = { value -> model.change { it.copy(pureBlack = value) } },
        )
        SectionLabel(stringResource(R.string.settings_artist_page))
        SwitchRow(
            label = stringResource(R.string.settings_show_artist_images),
            checked = settings.showArtistImages,
            onChange = { value -> model.change { it.copy(showArtistImages = value) } },
        )
        SwitchRow(
            label = stringResource(R.string.settings_show_artist_info),
            summary = stringResource(R.string.settings_show_artist_info_summary),
            checked = settings.showArtistInfo,
            onChange = { value -> model.change { it.copy(showArtistInfo = value) } },
        )
    }
}

/** The three modes as a connected button group. The selected button shows a check mark. */
@Composable
private fun ModeButtons(selected: ThemeMode, onSelect: (ThemeMode) -> Unit) {
    val labels = mapOf(
        ThemeMode.System to R.string.settings_mode_system,
        ThemeMode.Light to R.string.settings_mode_light,
        ThemeMode.Dark to R.string.settings_mode_dark,
    )
    Row(
        modifier = Modifier.fillMaxWidth().padding(horizontal = ScreenMargin),
        horizontalArrangement = Arrangement.spacedBy(ButtonGroupDefaults.ConnectedSpaceBetween),
    ) {
        ThemeMode.entries.forEachIndexed { index, mode ->
            val shapes = when (index) {
                0 -> ButtonGroupDefaults.connectedLeadingButtonShapes()
                ThemeMode.entries.lastIndex -> ButtonGroupDefaults.connectedTrailingButtonShapes()
                else -> ButtonGroupDefaults.connectedMiddleButtonShapes()
            }
            val checkIcon: (@Composable () -> Unit)? =
                if (mode == selected) ({ Icon(painterResource(R.drawable.ic_check), contentDescription = null) }) else null
            ToggleButton(
                checked = mode == selected,
                onCheckedChange = { onSelect(mode) },
                modifier = Modifier.weight(1f).semantics { role = Role.RadioButton }.testTag("mode-${mode.name}"),
                shapes = shapes,
                icon = checkIcon,
                colors = ToggleButtonDefaults.colors(
                    containerColor = MaterialTheme.colorScheme.secondaryContainer,
                    contentColor = MaterialTheme.colorScheme.onSecondaryContainer,
                ),
            ) {
                Text(stringResource(labels.getValue(mode)))
            }
        }
    }
}

/** A colour source: a radio button, the title, and a line of text. The selected source has the colour `primary-container`. */
@Composable
private fun SourceCard(selected: Boolean, title: String, summary: String?, onSelect: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    PressSelectSurface(
        selected = selected,
        onClick = onSelect,
        role = Role.RadioButton,
        modifier = Modifier.padding(horizontal = ScreenMargin).fillMaxWidth().testTag("source-$title"),
        shapes = PressShapes(24.dp, 14.dp),
        color = if (selected) colors.primaryContainer else colors.surfaceContainerLow,
        contentAlignment = Alignment.CenterStart,
    ) {
        Row(
            modifier = Modifier.padding(horizontal = 16.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            RadioButton(selected = selected, onClick = null)
            Spacer(Modifier.width(16.dp))
            Column {
                Text(
                    text = title,
                    style = MaterialTheme.typography.titleMedium,
                    color = if (selected) colors.onPrimaryContainer else colors.onSurface,
                )
                if (summary != null) {
                    Text(
                        text = summary,
                        style = MaterialTheme.typography.bodyMedium,
                        color = if (selected) colors.onPrimaryContainer else colors.onSurfaceVariant,
                    )
                }
            }
        }
    }
}

private val SwatchSize = 40.dp
private val SwatchPressedRadius = 12.dp

/** The six preset colours and the custom colour. A tap on a swatch chooses the seed colour. The custom swatch opens the picker. */
@Composable
private fun Swatches(seed: Int, selected: Boolean, onSeed: (Int) -> Unit) {
    var picking by remember { mutableStateOf(false) }
    val presetIndex = SeedPresets.all.indexOf(seed)
    Row(
        modifier = Modifier.fillMaxWidth().padding(horizontal = ScreenMargin, vertical = 12.dp),
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        SeedPresets.all.forEachIndexed { index, argb ->
            Swatch(
                color = Color(argb),
                checked = selected && presetIndex == index,
                description = stringResource(R.string.settings_seed_preset, index + 1),
                tag = swatchTag(index),
                onClick = { onSeed(argb) },
            )
        }
        val custom = presetIndex < 0
        Swatch(
            color = if (custom) Color(seed) else MaterialTheme.colorScheme.surfaceContainerHighest,
            checked = selected && custom,
            description = stringResource(R.string.settings_seed_custom),
            tag = swatchTag(CUSTOM_SWATCH),
            icon = if (custom) null else R.drawable.ic_palette,
            onClick = { picking = true },
        )
    }
    if (picking) {
        ColourDialog(initial = seed, onDismiss = { picking = false }, onConfirm = {
            picking = false
            onSeed(it)
        })
    }
}

@Composable
private fun Swatch(color: Color, checked: Boolean, description: String, tag: String, onClick: () -> Unit, icon: Int? = null) {
    val ring = if (checked) BorderStroke(3.dp, MaterialTheme.colorScheme.primary) else BorderStroke(0.dp, Color.Transparent)
    val source = rememberPressSource()
    PressArea(
        source = source,
        hit = Modifier
            .size(SwatchSize + 8.dp)
            .border(ring, CircleShape)
            .pressClickable(source, onClick = onClick, role = Role.RadioButton)
            .semantics {
                contentDescription = description
                selected = checked
            }
            .testTag(tag),
        visual = Modifier.size(SwatchSize),
        shapes = PressShapes(SwatchSize / 2, SwatchPressedRadius),
        color = color,
        pressedColor = color,
    ) {
        when {
            checked -> Icon(painterResource(R.drawable.ic_check), contentDescription = null, tint = Color.White)
            icon != null -> Icon(painterResource(icon), contentDescription = null, tint = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}

/** The six colours of the active scheme: primary, primary container, secondary container, tertiary container, and two surface containers. */
@Composable
private fun PreviewStrip() {
    val colors = MaterialTheme.colorScheme
    val strip = listOf(
        colors.primary, colors.primaryContainer, colors.secondaryContainer,
        colors.tertiaryContainer, colors.surfaceContainerHigh, colors.surfaceContainer,
    )
    Row(
        modifier = Modifier
            .padding(horizontal = ScreenMargin)
            .fillMaxWidth()
            .height(36.dp)
            .clip(RoundedCornerShape(18.dp))
            .testTag("preview"),
    ) {
        for (color in strip) Box(Modifier.weight(1f).fillMaxWidth().height(36.dp).background(color))
    }
}

/** The picker of the custom colour: HSV sliders and a field for the hex value. */
@Composable
private fun ColourDialog(initial: Int, onDismiss: () -> Unit, onConfirm: (Int) -> Unit) {
    val hsv = remember(initial) { FloatArray(3).also { android.graphics.Color.colorToHSV(initial, it) } }
    var hue by remember { mutableFloatStateOf(hsv[0]) }
    var saturation by remember { mutableFloatStateOf(hsv[1]) }
    var brightness by remember { mutableFloatStateOf(hsv[2]) }
    var text by remember { mutableStateOf(hexOf(initial)) }
    val parsed = parseHex(text)
    fun updateFromHsv(h: Float = hue, s: Float = saturation, v: Float = brightness) {
        hue = h
        saturation = s
        brightness = v
        text = hexOf(android.graphics.Color.HSVToColor(floatArrayOf(h, s, v)))
    }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.settings_seed_custom)) },
        text = {
            Column {
                Box(Modifier.fillMaxWidth().height(48.dp).clip(RoundedCornerShape(12.dp)).background(Color(parsed ?: initial)))
                Spacer(Modifier.height(16.dp))
                HsvSlider(
                    value = hue,
                    range = 0f..HUE_MAX,
                    label = stringResource(R.string.settings_seed_hue),
                    tag = "hue",
                    onValueChange = { updateFromHsv(h = it) },
                )
                HsvSlider(
                    value = saturation,
                    range = 0f..1f,
                    label = stringResource(R.string.settings_seed_saturation),
                    tag = "saturation",
                    onValueChange = { updateFromHsv(s = it) },
                )
                HsvSlider(
                    value = brightness,
                    range = 0f..1f,
                    label = stringResource(R.string.settings_seed_value),
                    tag = "value",
                    onValueChange = { updateFromHsv(v = it) },
                )
                OutlinedTextField(
                    value = text,
                    onValueChange = { value ->
                        text = value.take(HEX_LENGTH)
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
                    modifier = Modifier.fillMaxWidth().testTag("hex"),
                )
            }
        },
        confirmButton = {
            TextButton(onClick = { parsed?.let(onConfirm) }, enabled = parsed != null, shapes = ButtonDefaults.shapes()) { Text(stringResource(R.string.action_ok)) }
        },
        dismissButton = { TextButton(onClick = onDismiss, shapes = ButtonDefaults.shapes()) { Text(stringResource(R.string.action_cancel)) } },
    )
}

@Composable
private fun HsvSlider(
    value: Float,
    range: ClosedFloatingPointRange<Float>,
    label: String,
    tag: String,
    onValueChange: (Float) -> Unit,
) {
    val interaction = remember { MutableInteractionSource() }
    Slider(
        value = value,
        onValueChange = onValueChange,
        valueRange = range,
        modifier = Modifier.testTag(tag).semantics { contentDescription = label },
        interactionSource = interaction,
    )
}

private const val HUE_MAX = 360f
private const val HEX_LENGTH = 7

/** The text `#RRGGBB` of a colour. */
internal fun hexOf(argb: Int): String = "#%06X".format(argb and 0xFFFFFF)

/** The colour (opaque) of the text `#RRGGBB` or `RRGGBB`, or null when the text is not a colour. */
internal fun parseHex(text: String): Int? {
    val digits = text.removePrefix("#")
    if (digits.length != 6 || digits.any { it !in "0123456789abcdefABCDEF" }) return null
    return 0xFF000000.toInt() or digits.toInt(16)
}
