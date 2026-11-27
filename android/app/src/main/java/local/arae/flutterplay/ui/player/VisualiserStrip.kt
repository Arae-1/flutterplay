// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.player

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import local.arae.flutterplay.FlutterplayApplication
import local.arae.flutterplay.R
import local.arae.flutterplay.data.VisualiserSettings
import local.arae.flutterplay.data.VisualiserStyle
import local.arae.flutterplay.playback.SpectrumAnalyzer
import local.arae.flutterplay.playback.VisualiserFrame
import local.arae.flutterplay.playback.WaveformBuffer
import local.arae.flutterplay.ui.common.LocalReducedMotion
import kotlin.math.max
import kotlin.math.min

object VisualiserTags {
    const val Strip = "visualiser-strip"
}

/**
 * Real-time audio visualiser strip for the player screen.
 * Tapping cycles through [VisualiserStyle.Bars], [VisualiserStyle.Waveform], and [VisualiserStyle.MirroredBars].
 */
@Composable
fun VisualiserStrip(
    settings: VisualiserSettings,
    modifier: Modifier = Modifier,
) {
    if (!settings.enabled) return
    val app = LocalContext.current.applicationContext as? FlutterplayApplication ?: return
    val controller = app.visualiser
    val reducedMotion = LocalReducedMotion.current
    val frame by controller.frame.collectAsStateWithLifecycle()

    DisposableEffect(controller, reducedMotion) {
        controller.setReducedMotion(reducedMotion)
        controller.setWatching(true)
        onDispose { controller.setWatching(false) }
    }

    VisualiserCanvas(
        frame = frame,
        style = settings.style,
        gradient = settings.gradient,
        onCycleStyle = controller::cycleStyle,
        modifier = modifier,
    )
}

@Composable
internal fun VisualiserCanvas(
    frame: VisualiserFrame,
    style: VisualiserStyle,
    gradient: Boolean,
    onCycleStyle: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val baseColor = MaterialTheme.colorScheme.primary
    val tipColor = if (gradient) MaterialTheme.colorScheme.tertiary else baseColor
    val styleLabel = stringResource(style.labelRes())
    val description = stringResource(R.string.visualiser_description, styleLabel)
    val interaction = remember { MutableInteractionSource() }

    Canvas(
        modifier = modifier
            .fillMaxWidth()
            .height(STRIP_HEIGHT)
            .clickable(
                interactionSource = interaction,
                indication = null,
                role = Role.Button,
                onClickLabel = stringResource(R.string.visualiser_next_style),
                onClick = onCycleStyle,
            )
            .semantics { contentDescription = description }
            .testTag(VisualiserTags.Strip),
    ) {
        when (style) {
            VisualiserStyle.Bars -> drawBars(frame.bars, baseColor, tipColor, mirrored = false)
            VisualiserStyle.MirroredBars -> drawBars(frame.bars, baseColor, tipColor, mirrored = true)
            VisualiserStyle.Waveform -> drawWaveform(frame.waveformMin, frame.waveformMax, baseColor, tipColor)
        }
    }
}

private fun androidx.compose.ui.graphics.drawscope.DrawScope.drawBars(
    bars: List<Float>,
    baseColor: Color,
    tipColor: Color,
    mirrored: Boolean,
) {
    val width = size.width
    val height = size.height
    if (width <= 0f || height <= 0f || bars.isEmpty()) return
    val count = min(bars.size, SpectrumAnalyzer.BANDS)
    val pitch = width / count
    val gap = max(1f, pitch * GAP_SHARE).coerceAtMost(pitch * 0.5f)
    val barWidth = (pitch - gap).coerceAtLeast(1f)
    val radius = CornerRadius(barWidth * 0.35f, barWidth * 0.35f)
    val minHeight = 1.dp.toPx().coerceAtMost(height)

    val brush = if (baseColor != tipColor) {
        if (mirrored) {
            Brush.verticalGradient(listOf(tipColor, baseColor, tipColor), startY = 0f, endY = height)
        } else {
            Brush.verticalGradient(listOf(tipColor, baseColor), startY = 0f, endY = height)
        }
    } else {
        null
    }

    for (i in 0 until count) {
        val level = bars[i].coerceIn(0f, 1f)
        val x = i * pitch + gap * 0.5f
        if (mirrored) {
            val half = (level * height * 0.5f).coerceIn(minHeight * 0.5f, height * 0.5f)
            val top = height * 0.5f - half
            if (brush != null) {
                drawRoundRect(brush = brush, topLeft = Offset(x, top), size = Size(barWidth, half * 2f), cornerRadius = radius)
            } else {
                drawRoundRect(color = baseColor, topLeft = Offset(x, top), size = Size(barWidth, half * 2f), cornerRadius = radius)
            }
        } else {
            val barHeight = (level * height).coerceIn(minHeight, height)
            val top = height - barHeight
            if (brush != null) {
                drawRoundRect(brush = brush, topLeft = Offset(x, top), size = Size(barWidth, barHeight), cornerRadius = radius)
            } else {
                drawRoundRect(color = baseColor, topLeft = Offset(x, top), size = Size(barWidth, barHeight), cornerRadius = radius)
            }
        }
    }
}

private fun androidx.compose.ui.graphics.drawscope.DrawScope.drawWaveform(
    mins: List<Float>,
    maxs: List<Float>,
    baseColor: Color,
    tipColor: Color,
) {
    val width = size.width
    val height = size.height
    val count = min(min(mins.size, maxs.size), WaveformBuffer.COLUMNS)
    if (width <= 0f || height <= 0f || count <= 0) return

    val pitch = width / count
    val gap = max(1f, pitch * GAP_SHARE).coerceAtMost(pitch * 0.5f)
    val colWidth = (pitch - gap).coerceAtLeast(1f)
    val radius = CornerRadius(colWidth * 0.35f, colWidth * 0.35f)
    val centre = height * 0.5f
    val minThickness = 1.dp.toPx().coerceAtMost(height)
    val brush = if (baseColor != tipColor) {
        Brush.verticalGradient(listOf(tipColor, baseColor, tipColor), startY = 0f, endY = height)
    } else {
        null
    }

    for (i in 0 until count) {
        val lo = mins[i].coerceIn(-1f, 1f)
        val hi = maxs[i].coerceIn(-1f, 1f)
        var top = centre - hi * centre
        var bottom = centre - lo * centre
        if (bottom - top < minThickness) {
            val mid = (top + bottom) * 0.5f
            top = (mid - minThickness * 0.5f).coerceAtLeast(0f)
            bottom = (top + minThickness).coerceAtMost(height)
        }
        val x = i * pitch + gap * 0.5f
        if (brush != null) {
            drawRoundRect(brush = brush, topLeft = Offset(x, top), size = Size(colWidth, bottom - top), cornerRadius = radius)
        } else {
            drawRoundRect(color = baseColor, topLeft = Offset(x, top), size = Size(colWidth, bottom - top), cornerRadius = radius)
        }
    }
}

internal fun VisualiserStyle.labelRes(): Int = when (this) {
    VisualiserStyle.Bars -> R.string.visualiser_style_bars
    VisualiserStyle.Waveform -> R.string.visualiser_style_waveform
    VisualiserStyle.MirroredBars -> R.string.visualiser_style_mirrored
}

private val STRIP_HEIGHT = 28.dp
private const val GAP_SHARE = 0.28f
