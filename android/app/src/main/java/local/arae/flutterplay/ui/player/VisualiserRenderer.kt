// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.player

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import local.arae.flutterplay.FlutterplayApplication
import local.arae.flutterplay.R
import local.arae.flutterplay.data.VisualiserColourMode
import local.arae.flutterplay.data.VisualiserGradientMode
import local.arae.flutterplay.data.VisualiserIdleStyle
import local.arae.flutterplay.data.VisualiserSettings
import local.arae.flutterplay.data.VisualiserStyle
import local.arae.flutterplay.playback.AnalysisAudioProcessor
import local.arae.flutterplay.playback.VisualiserRenderState
import local.arae.flutterplay.playback.WaveformBuffer
import local.arae.flutterplay.ui.common.LocalReducedMotion
import local.arae.flutterplay.ui.theme.ContrastRule
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sin

/**
 * Reusable real-time audio visualiser driven by Compose's vsync frame clock.
 * Reads [local.arae.flutterplay.playback.VisualiserController.frameTick] inside `Canvas` so only
 * the draw phase invalidates per frame with zero recompositions.
 */
@Composable
fun VisualiserView(
    settings: VisualiserSettings,
    modifier: Modifier = Modifier,
    backdropMode: Boolean = false,
    previewMode: Boolean = false,
    overrideStyle: VisualiserStyle? = null,
    circularInsetFraction: Float = 0f,
    surfaceColor: Color = MaterialTheme.colorScheme.surface,
    onCycleStyle: (() -> Unit)? = null,
) {
    if (!previewMode && !settings.enabled) return
    val app = LocalContext.current.applicationContext as? FlutterplayApplication ?: return
    val controller = app.visualiser
    val reducedMotion = LocalReducedMotion.current
    val density = LocalDensity.current
    var canvasWidthPx by remember { mutableFloatStateOf(0f) }

    DisposableEffect(controller, previewMode, reducedMotion) {
        controller.setReducedMotion(reducedMotion)
        if (previewMode) {
            controller.addPreviewWatcher()
        } else {
            controller.addWatcher()
        }
        onDispose {
            if (previewMode) {
                controller.removePreviewWatcher()
            } else {
                controller.removeWatcher()
            }
        }
    }

    LaunchedEffect(controller, settings, previewMode) {
        val targetPitchPx = with(density) { 10.dp.toPx() }.coerceAtLeast(1f)
        while (true) {
            withFrameNanos { nowNanos ->
                val autoBars = if (canvasWidthPx > 0f) {
                    (canvasWidthPx / targetPitchPx).toInt().coerceIn(12, 64)
                } else {
                    0
                }
                controller.stepFrame(
                    nowNanos = nowNanos,
                    isPreview = previewMode,
                    targetBarCount = autoBars,
                )
            }
        }
    }

    val effectiveStyle = overrideStyle ?: settings.style
    val colorScheme = MaterialTheme.colorScheme
    val palette = remember(settings, colorScheme, surfaceColor, backdropMode) {
        resolvePalette(settings, colorScheme, surfaceColor, backdropMode)
    }

    val primaryPath = remember { Path() }
    val fillPath = remember { Path() }
    val secondaryPath = remember { Path() }

    val interaction = remember { MutableInteractionSource() }
    val styleLabel = stringResource(effectiveStyle.labelRes())
    val description = stringResource(R.string.visualiser_description, styleLabel)
    val nextStyleLabel = stringResource(R.string.visualiser_next_style)
    val cycleAction = onCycleStyle ?: controller::cycleStyle

    val interactiveModifier = if (!backdropMode) {
        Modifier
            .clickable(
                interactionSource = interaction,
                indication = null,
                role = Role.Button,
                onClickLabel = nextStyleLabel,
                onClick = cycleAction,
            )
            .semantics { contentDescription = description }
    } else {
        Modifier
    }

    Canvas(
        modifier = modifier
            .onSizeChanged { canvasWidthPx = it.width.toFloat() }
            .then(interactiveModifier),
    ) {
        // Subscribe to draw-phase invalidation on every vsync tick with zero recompositions.
        controller.frameTick.value
        val state = controller.renderState
        val isIdle = state.isSilent && !state.isPlaying
        if (isIdle && settings.idleStyle == VisualiserIdleStyle.Hidden) return@Canvas

        drawVisualiser(
            style = effectiveStyle,
            settings = settings,
            state = state,
            palette = palette,
            isIdle = isIdle,
            circularInsetFraction = circularInsetFraction,
            primaryPath = primaryPath,
            fillPath = fillPath,
            secondaryPath = secondaryPath,
        )
    }
}

private data class VisualiserPalette(
    val base: Color,
    val mid: Color,
    val tip: Color,
    val useThreeStop: Boolean,
    val colourMode: VisualiserColourMode,
    val gradientMode: VisualiserGradientMode,
    val verticalFade: Boolean,
    val masterAlpha: Float,
    val enforceContrast: Boolean,
    val surfaceColor: Color,
) {
    fun sampleColor(fraction: Float, energy: Float, alphaScale: Float = 1f): Color {
        val t = fraction.coerceIn(0f, 1f)
        val raw = when (colourMode) {
            VisualiserColourMode.CustomSolid -> base
            VisualiserColourMode.Spectrum -> {
                val c = Color.hsv((t * 300f) % 360f, 0.82f, 0.96f)
                if (enforceContrast) ensureContrast(c, surfaceColor) else c
            }
            VisualiserColourMode.EnergyReactive -> interpolateStops(energy.coerceIn(0f, 1f))
            VisualiserColourMode.ThemeAccent,
            VisualiserColourMode.AlbumPalette,
            VisualiserColourMode.CustomGradient,
            -> if (gradientMode == VisualiserGradientMode.None) base else interpolateStops(t)
        }
        return raw.copy(alpha = (masterAlpha * alphaScale).coerceIn(0f, 1f))
    }

    fun interpolateStops(t: Float): Color {
        val clamped = t.coerceIn(0f, 1f)
        return if (useThreeStop) {
            if (clamped < 0.5f) {
                lerp(base, mid, clamped * 2f)
            } else {
                lerp(mid, tip, (clamped - 0.5f) * 2f)
            }
        } else {
            lerp(base, tip, clamped)
        }
    }

    fun createAreaBrush(
        width: Float,
        height: Float,
        energy: Float,
        mirrored: Boolean = false,
        alphaScale: Float = 1f,
    ): Brush? {
        if (colourMode == VisualiserColourMode.CustomSolid) return null
        if (colourMode == VisualiserColourMode.EnergyReactive && !verticalFade) return null
        if (gradientMode == VisualiserGradientMode.None && colourMode != VisualiserColourMode.Spectrum && !verticalFade) {
            return null
        }

        val a = (masterAlpha * alphaScale).coerceIn(0f, 1f)
        val fadeAlpha = if (verticalFade) a * 0.18f else a

        if (colourMode == VisualiserColourMode.Spectrum) {
            val stops = listOf(
                sampleColor(0f, energy, alphaScale),
                sampleColor(0.25f, energy, alphaScale),
                sampleColor(0.5f, energy, alphaScale),
                sampleColor(0.75f, energy, alphaScale),
                sampleColor(1f, energy, alphaScale),
            )
            return when (gradientMode) {
                VisualiserGradientMode.Vertical -> Brush.verticalGradient(stops.reversed(), startY = 0f, endY = height)
                VisualiserGradientMode.Radial -> Brush.radialGradient(
                    colors = stops,
                    center = Offset(width * 0.5f, height * 0.5f),
                    radius = max(width, height) * 0.6f,
                )
                else -> Brush.horizontalGradient(stops, startX = 0f, endX = width)
            }
        }

        if (colourMode == VisualiserColourMode.EnergyReactive) {
            val c = interpolateStops(energy)
            return if (mirrored) {
                Brush.verticalGradient(
                    listOf(c.copy(alpha = a), c.copy(alpha = fadeAlpha), c.copy(alpha = a)),
                    startY = 0f,
                    endY = height,
                )
            } else {
                Brush.verticalGradient(
                    listOf(c.copy(alpha = a), c.copy(alpha = fadeAlpha)),
                    startY = 0f,
                    endY = height,
                )
            }
        }

        val bCol = base.copy(alpha = fadeAlpha)
        val mCol = mid.copy(alpha = a)
        val tCol = tip.copy(alpha = a)
        val bFull = base.copy(alpha = a)

        return when (gradientMode) {
            VisualiserGradientMode.None -> {
                if (verticalFade) {
                    if (mirrored) {
                        Brush.verticalGradient(listOf(bFull, bCol, bFull), startY = 0f, endY = height)
                    } else {
                        Brush.verticalGradient(listOf(bFull, bCol), startY = 0f, endY = height)
                    }
                } else {
                    null
                }
            }
            VisualiserGradientMode.Vertical,
            VisualiserGradientMode.PerBar,
            -> {
                val colors = if (mirrored) {
                    if (useThreeStop) listOf(tCol, mCol, bCol, mCol, tCol) else listOf(tCol, bCol, tCol)
                } else {
                    if (useThreeStop) listOf(tCol, mCol, bCol) else listOf(tCol, bCol)
                }
                Brush.verticalGradient(colors, startY = 0f, endY = height)
            }
            VisualiserGradientMode.Horizontal -> {
                val colors = if (useThreeStop) listOf(bFull, mCol, tCol) else listOf(bFull, tCol)
                Brush.horizontalGradient(colors, startX = 0f, endX = width)
            }
            VisualiserGradientMode.Radial -> {
                val colors = if (useThreeStop) listOf(bCol, mCol, tCol) else listOf(bCol, tCol)
                Brush.radialGradient(
                    colors = colors,
                    center = Offset(width * 0.5f, height * 0.5f),
                    radius = max(width, height) * 0.6f,
                )
            }
        }
    }
}

private fun resolvePalette(
    settings: VisualiserSettings,
    scheme: ColorScheme,
    surfaceColor: Color,
    backdropMode: Boolean,
): VisualiserPalette {
    val enforce = settings.enforceContrast && !backdropMode
    val (rawBase, rawMid, rawTip, threeStop) = when (settings.colourMode) {
        VisualiserColourMode.ThemeAccent -> Quad(scheme.primary, scheme.secondary, scheme.tertiary, false)
        VisualiserColourMode.AlbumPalette -> Quad(scheme.primary, scheme.secondary, scheme.tertiary, true)
        VisualiserColourMode.CustomSolid -> {
            val c = Color(settings.customColourArgb)
            Quad(c, c, c, false)
        }
        VisualiserColourMode.CustomGradient -> Quad(
            Color(settings.customColourArgb),
            Color(settings.midColourArgb),
            Color(settings.secondColourArgb),
            settings.useThreeStop,
        )
        VisualiserColourMode.Spectrum -> Quad(scheme.primary, scheme.secondary, scheme.tertiary, true)
        VisualiserColourMode.EnergyReactive -> Quad(
            scheme.primary,
            scheme.secondary,
            scheme.tertiary,
            settings.useThreeStop,
        )
    }

    val base = if (enforce) ensureContrast(rawBase, surfaceColor) else rawBase
    val mid = if (enforce) ensureContrast(rawMid, surfaceColor) else rawMid
    val tip = if (enforce) ensureContrast(rawTip, surfaceColor) else rawTip

    return VisualiserPalette(
        base = base,
        mid = mid,
        tip = tip,
        useThreeStop = threeStop,
        colourMode = settings.colourMode,
        gradientMode = settings.gradientMode,
        verticalFade = settings.verticalFade,
        masterAlpha = if (backdropMode) settings.backdropOpacity else settings.opacity,
        enforceContrast = enforce,
        surfaceColor = surfaceColor,
    )
}

private data class Quad<A, B, C, D>(val a: A, val b: B, val c: C, val d: D)

/**
 * Adjusts [color] toward white or black until it meets WCAG 3:1 contrast against [background].
 */
internal fun ensureContrast(color: Color, background: Color, minRatio: Double = 3.0): Color {
    val opaque = color.copy(alpha = 1f)
    if (ContrastRule.ratio(opaque, background) >= minRatio) return opaque
    val target = if (background.luminance() < 0.5f) Color.White else Color.Black
    var lo = 0f
    var hi = 1f
    var best = target
    repeat(8) {
        val mid = (lo + hi) * 0.5f
        val candidate = lerp(opaque, target, mid)
        if (ContrastRule.ratio(candidate, background) >= minRatio) {
            best = candidate
            hi = mid
        } else {
            lo = mid
        }
    }
    return best
}

private fun DrawScope.drawVisualiser(
    style: VisualiserStyle,
    settings: VisualiserSettings,
    state: VisualiserRenderState,
    palette: VisualiserPalette,
    isIdle: Boolean,
    circularInsetFraction: Float,
    primaryPath: Path,
    fillPath: Path,
    secondaryPath: Path,
) {
    if (size.width <= 0f || size.height <= 0f) return
    when (style) {
        VisualiserStyle.Bars -> drawBars(settings, state, palette, isIdle, mirrored = false)
        VisualiserStyle.MirroredBars -> drawBars(settings, state, palette, isIdle, mirrored = true)
        VisualiserStyle.SegmentedBars -> drawSegmentedBars(settings, state, palette, isIdle)
        VisualiserStyle.SmoothWave -> drawSmoothWave(settings, state, palette, isIdle, primaryPath, fillPath)
        VisualiserStyle.MirroredWave -> drawMirroredWave(settings, state, palette, isIdle, primaryPath, fillPath, secondaryPath)
        VisualiserStyle.Waveform -> drawWaveform(settings, state, palette, isIdle, fillPath, primaryPath)
        VisualiserStyle.Circular -> drawCircular(settings, state, palette, isIdle, circularInsetFraction)
        VisualiserStyle.StereoVu -> drawStereoVu(settings, state, palette, isIdle)
        VisualiserStyle.Dots -> drawDots(settings, state, palette, isIdle)
        VisualiserStyle.Oscilloscope -> drawOscilloscope(settings, state, palette, isIdle, primaryPath)
    }
}

private fun barLevel(index: Int, state: VisualiserRenderState, settings: VisualiserSettings, isIdle: Boolean): Float {
    if (!isIdle) return state.bars[index].coerceIn(0f, 1f)
    return when (settings.idleStyle) {
        VisualiserIdleStyle.Hidden -> 0f
        VisualiserIdleStyle.Baseline -> 0f
        VisualiserIdleStyle.Breathe -> {
            (0.06f + 0.045f * sin(state.phaseSeconds * 1.8 + index * 0.34).toFloat()).coerceIn(0.02f, 0.14f)
        }
    }
}

private fun DrawScope.drawBars(
    settings: VisualiserSettings,
    state: VisualiserRenderState,
    palette: VisualiserPalette,
    isIdle: Boolean,
    mirrored: Boolean,
) {
    val count = min(state.barCount, state.bars.size)
    if (count <= 0) return
    val width = size.width
    val height = size.height
    val pitch = width / count
    val gap = (pitch * settings.barGap).coerceIn(0f, pitch * 0.65f)
    val barWidth = (pitch - gap).coerceAtLeast(1f)
    val cr = (barWidth * 0.5f * settings.cornerRadius).coerceAtMost(barWidth * 0.5f)
    val cornerRadius = CornerRadius(cr, cr)
    val minHeight = 1.5.dp.toPx().coerceAtMost(height)
    val peakHeight = 2.dp.toPx().coerceAtMost(height * 0.12f).coerceAtLeast(1.5f)
    val usePerBar = palette.gradientMode == VisualiserGradientMode.PerBar &&
        palette.colourMode != VisualiserColourMode.CustomSolid &&
        palette.colourMode != VisualiserColourMode.EnergyReactive
    val sharedBrush = if (!usePerBar) palette.createAreaBrush(width, height, state.energy, mirrored = mirrored) else null
    val glowPad = 2.5.dp.toPx()

    for (i in 0 until count) {
        val level = barLevel(i, state, settings, isIdle)
        val x = i * pitch + gap * 0.5f
        val barColor = if (usePerBar) {
            val frac = if (palette.colourMode == VisualiserColourMode.Spectrum) {
                i.toFloat() / max(1, count - 1)
            } else {
                level
            }
            palette.sampleColor(frac, state.energy)
        } else {
            palette.sampleColor(i.toFloat() / max(1, count - 1), state.energy)
        }

        if (mirrored) {
            val half = (level * height * 0.5f).coerceIn(minHeight * 0.5f, height * 0.5f)
            val top = height * 0.5f - half
            val h = half * 2f
            if (settings.glow && level > 0.02f) {
                drawRoundRect(
                    color = barColor.copy(alpha = barColor.alpha * 0.25f),
                    topLeft = Offset(x - glowPad * 0.5f, (top - glowPad).coerceAtLeast(0f)),
                    size = Size(barWidth + glowPad, (h + glowPad * 2f).coerceAtMost(height)),
                    cornerRadius = CornerRadius(cr + glowPad * 0.5f, cr + glowPad * 0.5f),
                )
            }
            if (sharedBrush != null) {
                drawRoundRect(sharedBrush, Offset(x, top), Size(barWidth, h), cornerRadius)
            } else {
                drawRoundRect(barColor, Offset(x, top), Size(barWidth, h), cornerRadius)
            }
            if (settings.peakHold && !isIdle) {
                val peak = state.peaks[i].coerceIn(0f, 1f)
                if (peak > 0.02f) {
                    val peakOffset = peak * height * 0.5f
                    val peakColor = palette.sampleColor(peak, state.energy)
                    val topPeakY = (height * 0.5f - peakOffset - peakHeight).coerceAtLeast(0f)
                    val botPeakY = (height * 0.5f + peakOffset).coerceAtMost(height - peakHeight)
                    drawRoundRect(peakColor, Offset(x, topPeakY), Size(barWidth, peakHeight), cornerRadius)
                    drawRoundRect(peakColor, Offset(x, botPeakY), Size(barWidth, peakHeight), cornerRadius)
                }
            }
        } else {
            val barHeight = (level * height).coerceIn(minHeight, height)
            val top = height - barHeight
            if (settings.glow && level > 0.02f) {
                drawRoundRect(
                    color = barColor.copy(alpha = barColor.alpha * 0.25f),
                    topLeft = Offset(x - glowPad * 0.5f, (top - glowPad).coerceAtLeast(0f)),
                    size = Size(barWidth + glowPad, (barHeight + glowPad).coerceAtMost(height)),
                    cornerRadius = CornerRadius(cr + glowPad * 0.5f, cr + glowPad * 0.5f),
                )
            }
            if (sharedBrush != null) {
                drawRoundRect(sharedBrush, Offset(x, top), Size(barWidth, barHeight), cornerRadius)
            } else {
                drawRoundRect(barColor, Offset(x, top), Size(barWidth, barHeight), cornerRadius)
            }
            if (settings.peakHold && !isIdle) {
                val peak = state.peaks[i].coerceIn(0f, 1f)
                if (peak > 0.02f) {
                    val peakY = (height - peak * height - peakHeight).coerceIn(0f, height - peakHeight)
                    val peakColor = palette.sampleColor(peak, state.energy)
                    drawRoundRect(peakColor, Offset(x, peakY), Size(barWidth, peakHeight), cornerRadius)
                }
            }
        }
    }
}

private fun DrawScope.drawSegmentedBars(
    settings: VisualiserSettings,
    state: VisualiserRenderState,
    palette: VisualiserPalette,
    isIdle: Boolean,
) {
    val count = min(state.barCount, state.bars.size)
    if (count <= 0) return
    val width = size.width
    val height = size.height
    val pitch = width / count
    val gap = (pitch * settings.barGap).coerceIn(0f, pitch * 0.65f)
    val barWidth = (pitch - gap).coerceAtLeast(1.5f)
    val segGap = 2.dp.toPx().coerceAtMost(height * 0.08f)
    val targetSegHeight = 4.dp.toPx()
    val maxSegments = max(4, floor((height + segGap) / (targetSegHeight + segGap)).toInt()).coerceAtMost(32)
    val segHeight = ((height - segGap * (maxSegments - 1)) / maxSegments).coerceAtLeast(1.5f)
    val cr = (min(barWidth, segHeight) * 0.5f * settings.cornerRadius)
    val cornerRadius = CornerRadius(cr, cr)

    for (i in 0 until count) {
        val level = barLevel(i, state, settings, isIdle)
        val x = i * pitch + gap * 0.5f
        val litSegments = max(if (settings.idleStyle == VisualiserIdleStyle.Baseline) 1 else 0, (level * maxSegments).toInt())

        for (s in 0 until litSegments.coerceAtMost(maxSegments)) {
            val segFraction = if (palette.gradientMode == VisualiserGradientMode.Horizontal || palette.colourMode == VisualiserColourMode.Spectrum) {
                i.toFloat() / max(1, count - 1)
            } else {
                s.toFloat() / max(1, maxSegments - 1)
            }
            val alphaScale = if (palette.verticalFade) 0.25f + 0.75f * (s.toFloat() / max(1, maxSegments - 1)) else 1f
            val color = palette.sampleColor(segFraction, state.energy, alphaScale)
            val y = height - (s + 1) * segHeight - s * segGap
            if (settings.glow) {
                drawRoundRect(
                    color = color.copy(alpha = color.alpha * 0.24f),
                    topLeft = Offset(x - 1f, y - 1f),
                    size = Size(barWidth + 2f, segHeight + 2f),
                    cornerRadius = cornerRadius,
                )
            }
            drawRoundRect(color, Offset(x, y), Size(barWidth, segHeight), cornerRadius)
        }

        if (settings.peakHold && !isIdle) {
            val peak = state.peaks[i].coerceIn(0f, 1f)
            val peakSeg = ((peak * maxSegments).toInt() - 1).coerceIn(0, maxSegments - 1)
            if (peak > 0.02f && peakSeg >= litSegments) {
                val frac = peakSeg.toFloat() / max(1, maxSegments - 1)
                val peakColor = palette.sampleColor(frac, state.energy)
                val y = height - (peakSeg + 1) * segHeight - peakSeg * segGap
                drawRoundRect(peakColor, Offset(x, y), Size(barWidth, segHeight), cornerRadius)
            }
        }
    }
}

private fun DrawScope.drawSmoothWave(
    settings: VisualiserSettings,
    state: VisualiserRenderState,
    palette: VisualiserPalette,
    isIdle: Boolean,
    strokePath: Path,
    fillPath: Path,
) {
    val count = min(state.barCount, state.bars.size)
    if (count < 2) return
    val width = size.width
    val height = size.height
    val stepX = width / (count - 1)
    val basePad = 2.dp.toPx().coerceAtMost(height * 0.1f)
    val usableH = (height - basePad * 2f).coerceAtLeast(1f)

    strokePath.reset()
    fillPath.reset()

    fun yAt(idx: Int): Float {
        val clamped = idx.coerceIn(0, count - 1)
        val lvl = barLevel(clamped, state, settings, isIdle)
        return (height - basePad - lvl * usableH).coerceIn(basePad, height - basePad)
    }

    val y0 = yAt(0)
    strokePath.moveTo(0f, y0)
    fillPath.moveTo(0f, height)
    fillPath.lineTo(0f, y0)

    for (i in 0 until count - 1) {
        val p0x = max(0, i - 1) * stepX
        val p0y = yAt(i - 1)
        val p1x = i * stepX
        val p1y = yAt(i)
        val p2x = (i + 1) * stepX
        val p2y = yAt(i + 1)
        val p3x = min(count - 1, i + 2) * stepX
        val p3y = yAt(i + 2)

        val cp1x = p1x + (p2x - p0x) / 6f
        val cp1y = (p1y + (p2y - p0y) / 6f).coerceIn(0f, height)
        val cp2x = p2x - (p3x - p1x) / 6f
        val cp2y = (p2y - (p3y - p1y) / 6f).coerceIn(0f, height)

        strokePath.cubicTo(cp1x, cp1y, cp2x, cp2y, p2x, p2y)
        fillPath.cubicTo(cp1x, cp1y, cp2x, cp2y, p2x, p2y)
    }
    fillPath.lineTo(width, height)
    fillPath.close()

    val fillBrush = palette.createAreaBrush(width, height, state.energy, mirrored = false, alphaScale = 0.35f)
    val strokeBrush = palette.createAreaBrush(width, height, state.energy, mirrored = false, alphaScale = 1f)
    val solidFill = palette.sampleColor(0.5f, state.energy, alphaScale = 0.32f)
    val solidStroke = palette.sampleColor(0.75f, state.energy, alphaScale = 1f)

    if (fillBrush != null) {
        drawPath(fillPath, brush = fillBrush)
    } else {
        drawPath(fillPath, color = solidFill)
    }

    val strokeWidth = 2.dp.toPx()
    if (settings.glow) {
        val glowStroke = Stroke(width = strokeWidth * 3.5f, cap = StrokeCap.Round, join = StrokeJoin.Round)
        drawPath(strokePath, color = solidStroke.copy(alpha = solidStroke.alpha * 0.28f), style = glowStroke)
    }
    val mainStroke = Stroke(width = strokeWidth, cap = StrokeCap.Round, join = StrokeJoin.Round)
    if (strokeBrush != null) {
        drawPath(strokePath, brush = strokeBrush, style = mainStroke)
    } else {
        drawPath(strokePath, color = solidStroke, style = mainStroke)
    }
}

private fun DrawScope.drawMirroredWave(
    settings: VisualiserSettings,
    state: VisualiserRenderState,
    palette: VisualiserPalette,
    isIdle: Boolean,
    topPath: Path,
    fillPath: Path,
    bottomPath: Path,
) {
    val count = min(state.barCount, state.bars.size)
    if (count < 2) return
    val width = size.width
    val height = size.height
    val cy = height * 0.5f
    val maxAmp = (cy - 2.dp.toPx()).coerceAtLeast(1f)
    val stepX = width / (count - 1)

    topPath.reset()
    bottomPath.reset()
    fillPath.reset()

    fun ampAt(idx: Int): Float = barLevel(idx.coerceIn(0, count - 1), state, settings, isIdle) * maxAmp

    val a0 = ampAt(0)
    topPath.moveTo(0f, cy - a0)
    fillPath.moveTo(0f, cy - a0)
    bottomPath.moveTo(0f, cy + a0)

    for (i in 0 until count - 1) {
        val p0x = max(0, i - 1) * stepX
        val p1x = i * stepX
        val p2x = (i + 1) * stepX
        val p3x = min(count - 1, i + 2) * stepX

        val aPrev = ampAt(i - 1)
        val aCur = ampAt(i)
        val aNext = ampAt(i + 1)
        val aAfter = ampAt(i + 2)

        val cp1x = p1x + (p2x - p0x) / 6f
        val cp2x = p2x - (p3x - p1x) / 6f

        val topCp1y = (cy - aCur + ((cy - aNext) - (cy - aPrev)) / 6f).coerceIn(0f, cy)
        val topCp2y = (cy - aNext - ((cy - aAfter) - (cy - aCur)) / 6f).coerceIn(0f, cy)
        topPath.cubicTo(cp1x, topCp1y, cp2x, topCp2y, p2x, cy - aNext)
        fillPath.cubicTo(cp1x, topCp1y, cp2x, topCp2y, p2x, cy - aNext)

        val botCp1y = (cy + aCur + ((cy + aNext) - (cy + aPrev)) / 6f).coerceIn(cy, height)
        val botCp2y = (cy + aNext - ((cy + aAfter) - (cy + aCur)) / 6f).coerceIn(cy, height)
        bottomPath.cubicTo(cp1x, botCp1y, cp2x, botCp2y, p2x, cy + aNext)
    }

    // Close the mirrored ribbon along the bottom curve in reverse.
    fillPath.lineTo(width, cy + ampAt(count - 1))
    for (i in (count - 1) downTo 1) {
        val p0x = min(count - 1, i + 1) * stepX
        val p1x = i * stepX
        val p2x = (i - 1) * stepX
        val p3x = max(0, i - 2) * stepX

        val y0 = cy + ampAt(i + 1)
        val y1 = cy + ampAt(i)
        val y2 = cy + ampAt(i - 1)
        val y3 = cy + ampAt(i - 2)

        val cp1x = p1x + (p2x - p0x) / 6f
        val cp1y = (y1 + (y2 - y0) / 6f).coerceIn(cy, height)
        val cp2x = p2x - (p3x - p1x) / 6f
        val cp2y = (y2 - (y3 - y1) / 6f).coerceIn(cy, height)
        fillPath.cubicTo(cp1x, cp1y, cp2x, cp2y, p2x, y2)
    }
    fillPath.close()

    val fillBrush = palette.createAreaBrush(width, height, state.energy, mirrored = true, alphaScale = 0.38f)
    val strokeBrush = palette.createAreaBrush(width, height, state.energy, mirrored = true, alphaScale = 1f)
    val solidFill = palette.sampleColor(0.5f, state.energy, alphaScale = 0.34f)
    val solidStroke = palette.sampleColor(0.8f, state.energy, alphaScale = 1f)

    if (fillBrush != null) {
        drawPath(fillPath, brush = fillBrush)
    } else {
        drawPath(fillPath, color = solidFill)
    }

    val strokeWidth = 1.75.dp.toPx()
    if (settings.glow) {
        val glowStroke = Stroke(width = strokeWidth * 3.5f, cap = StrokeCap.Round, join = StrokeJoin.Round)
        val glowColor = solidStroke.copy(alpha = solidStroke.alpha * 0.25f)
        drawPath(topPath, color = glowColor, style = glowStroke)
        drawPath(bottomPath, color = glowColor, style = glowStroke)
    }
    val mainStroke = Stroke(width = strokeWidth, cap = StrokeCap.Round, join = StrokeJoin.Round)
    if (strokeBrush != null) {
        drawPath(topPath, brush = strokeBrush, style = mainStroke)
        drawPath(bottomPath, brush = strokeBrush, style = mainStroke)
    } else {
        drawPath(topPath, color = solidStroke, style = mainStroke)
        drawPath(bottomPath, color = solidStroke, style = mainStroke)
    }
}

private fun DrawScope.drawWaveform(
    settings: VisualiserSettings,
    state: VisualiserRenderState,
    palette: VisualiserPalette,
    isIdle: Boolean,
    fillPath: Path,
    strokePath: Path,
) {
    val width = size.width
    val height = size.height
    val count = min(min(state.waveformMin.size, state.waveformMax.size), WaveformBuffer.COLUMNS)
    if (count < 2) return
    val cy = height * 0.5f
    val minThickness = 1.5.dp.toPx().coerceAtMost(height)

    fun minAt(i: Int): Float {
        if (!isIdle) return state.waveformMin[i].coerceIn(-1f, 1f)
        return when (settings.idleStyle) {
            VisualiserIdleStyle.Breathe -> -(0.04f + 0.03f * sin(state.phaseSeconds * 1.6 + i * 0.2).toFloat())
            else -> 0f
        }
    }

    fun maxAt(i: Int): Float {
        if (!isIdle) return state.waveformMax[i].coerceIn(-1f, 1f)
        return when (settings.idleStyle) {
            VisualiserIdleStyle.Breathe -> (0.04f + 0.03f * sin(state.phaseSeconds * 1.6 + i * 0.2).toFloat())
            else -> 0f
        }
    }

    val brush = palette.createAreaBrush(width, height, state.energy, mirrored = true)
    val solidColor = palette.sampleColor(0.5f, state.energy)

    if (settings.waveformSmooth) {
        val stepX = width / (count - 1)
        fillPath.reset()
        strokePath.reset()

        val top0 = (cy - maxAt(0) * cy).coerceIn(0f, cy - minThickness * 0.5f)
        fillPath.moveTo(0f, top0)
        strokePath.moveTo(0f, top0)

        for (i in 0 until count - 1) {
            val x1 = i * stepX
            val x2 = (i + 1) * stepX
            val midX = (x1 + x2) * 0.5f
            val y1 = (cy - maxAt(i) * cy).coerceIn(0f, cy - minThickness * 0.5f)
            val y2 = (cy - maxAt(i + 1) * cy).coerceIn(0f, cy - minThickness * 0.5f)
            fillPath.quadraticTo(x1, y1, midX, (y1 + y2) * 0.5f)
            strokePath.quadraticTo(x1, y1, midX, (y1 + y2) * 0.5f)
        }
        val topLast = (cy - maxAt(count - 1) * cy).coerceIn(0f, cy - minThickness * 0.5f)
        fillPath.lineTo(width, topLast)
        strokePath.lineTo(width, topLast)

        val botLast = (cy - minAt(count - 1) * cy).coerceIn(cy + minThickness * 0.5f, height)
        fillPath.lineTo(width, botLast)
        for (i in (count - 1) downTo 1) {
            val x1 = i * stepX
            val x2 = (i - 1) * stepX
            val midX = (x1 + x2) * 0.5f
            val y1 = (cy - minAt(i) * cy).coerceIn(cy + minThickness * 0.5f, height)
            val y2 = (cy - minAt(i - 1) * cy).coerceIn(cy + minThickness * 0.5f, height)
            fillPath.quadraticTo(x1, y1, midX, (y1 + y2) * 0.5f)
        }
        val bot0 = (cy - minAt(0) * cy).coerceIn(cy + minThickness * 0.5f, height)
        fillPath.lineTo(0f, bot0)
        fillPath.close()

        if (settings.glow) {
            drawPath(
                fillPath,
                color = solidColor.copy(alpha = solidColor.alpha * 0.25f),
                style = Stroke(width = 4.dp.toPx(), join = StrokeJoin.Round),
            )
        }
        if (brush != null) {
            drawPath(fillPath, brush = brush)
        } else {
            drawPath(fillPath, color = solidColor)
        }
    } else {
        val pitch = width / count
        val gap = (pitch * settings.barGap).coerceIn(0f, pitch * 0.6f)
        val colWidth = (pitch - gap).coerceAtLeast(1f)
        val cr = colWidth * 0.5f * settings.cornerRadius
        val cornerRadius = CornerRadius(cr, cr)

        for (i in 0 until count) {
            var top = cy - maxAt(i) * cy
            var bottom = cy - minAt(i) * cy
            if (bottom - top < minThickness) {
                val mid = (top + bottom) * 0.5f
                top = (mid - minThickness * 0.5f).coerceAtLeast(0f)
                bottom = (top + minThickness).coerceAtMost(height)
            }
            val x = i * pitch + gap * 0.5f
            if (settings.glow && (bottom - top) > minThickness * 1.5f) {
                drawRoundRect(
                    color = solidColor.copy(alpha = solidColor.alpha * 0.22f),
                    topLeft = Offset(x - 1.5f, (top - 2f).coerceAtLeast(0f)),
                    size = Size(colWidth + 3f, (bottom - top + 4f).coerceAtMost(height)),
                    cornerRadius = cornerRadius,
                )
            }
            if (brush != null) {
                drawRoundRect(brush, Offset(x, top), Size(colWidth, bottom - top), cornerRadius)
            } else {
                val c = palette.sampleColor(i.toFloat() / max(1, count - 1), state.energy)
                drawRoundRect(c, Offset(x, top), Size(colWidth, bottom - top), cornerRadius)
            }
        }
    }
}

private fun DrawScope.drawCircular(
    settings: VisualiserSettings,
    state: VisualiserRenderState,
    palette: VisualiserPalette,
    isIdle: Boolean,
    circularInsetFraction: Float,
) {
    val count = min(state.barCount, state.bars.size)
    if (count <= 0) return
    val cx = size.width * 0.5f
    val cy = size.height * 0.5f
    val outerLimit = min(cx, cy) - 4.dp.toPx()
    if (outerLimit <= 4f) return

    val inset = if (circularInsetFraction > 0f) circularInsetFraction.coerceIn(0.25f, 0.85f) else 0.44f
    val innerRadius = outerLimit * inset
    val maxBarLen = (outerLimit - innerRadius).coerceAtLeast(4f)
    val circumference = (2.0 * PI * innerRadius).toFloat()
    val pitch = circumference / count
    val strokeWidth = (pitch * (1f - settings.barGap)).coerceIn(1.5f, 12.dp.toPx())
    val cap = if (settings.cornerRadius > 0.2f) StrokeCap.Round else StrokeCap.Butt
    val minLen = 2.dp.toPx().coerceAtMost(maxBarLen)
    val angleStep = (2.0 * PI / count)

    // Subtle inner guide ring
    drawCircle(
        color = palette.sampleColor(0f, state.energy, alphaScale = 0.2f),
        radius = innerRadius,
        center = Offset(cx, cy),
        style = Stroke(width = 1.dp.toPx()),
    )

    for (i in 0 until count) {
        val level = barLevel(i, state, settings, isIdle)
        val len = (level * maxBarLen).coerceIn(minLen, maxBarLen)
        val angle = i * angleStep - PI * 0.5
        val cosA = cos(angle).toFloat()
        val sinA = sin(angle).toFloat()

        val start = Offset(cx + cosA * innerRadius, cy + sinA * innerRadius)
        val end = Offset(cx + cosA * (innerRadius + len), cy + sinA * (innerRadius + len))
        val colorFrac = when {
            palette.colourMode == VisualiserColourMode.Spectrum -> i.toFloat() / count
            palette.gradientMode == VisualiserGradientMode.Horizontal -> i.toFloat() / count
            else -> level
        }
        val color = palette.sampleColor(colorFrac, state.energy)

        if (settings.glow && level > 0.02f) {
            drawLine(
                color = color.copy(alpha = color.alpha * 0.28f),
                start = start,
                end = end,
                strokeWidth = strokeWidth * 2.2f,
                cap = cap,
            )
        }
        drawLine(
            color = color,
            start = start,
            end = end,
            strokeWidth = strokeWidth,
            cap = cap,
        )

        if (settings.peakHold && !isIdle) {
            val peak = state.peaks[i].coerceIn(0f, 1f)
            if (peak > 0.03f) {
                val peakR = innerRadius + (peak * maxBarLen).coerceIn(minLen, maxBarLen) + 2.dp.toPx()
                val peakCenter = Offset(cx + cosA * peakR, cy + sinA * peakR)
                drawCircle(
                    color = palette.sampleColor(peak, state.energy),
                    radius = (strokeWidth * 0.45f).coerceAtLeast(1.5f),
                    center = peakCenter,
                )
            }
        }
    }
}

private fun DrawScope.drawStereoVu(
    settings: VisualiserSettings,
    state: VisualiserRenderState,
    palette: VisualiserPalette,
    isIdle: Boolean,
) {
    val width = size.width
    val height = size.height
    val horizontal = width >= height
    val leftLevel = if (!isIdle) state.leftLevel.coerceIn(0f, 1f) else idleScalar(state, settings, 0.0)
    val rightLevel = if (!isIdle) state.rightLevel.coerceIn(0f, 1f) else idleScalar(state, settings, 0.7)
    val leftPeak = if (!isIdle) state.leftPeak.coerceIn(0f, 1f) else 0f
    val rightPeak = if (!isIdle) state.rightPeak.coerceIn(0f, 1f) else 0f

    val segments = max(12, min(40, if (settings.barCount > 0) settings.barCount else 24))
    val channelGap = 6.dp.toPx().coerceAtMost((if (horizontal) height else width) * 0.25f)
    val segGap = 2.dp.toPx()

    if (horizontal) {
        val barH = ((height - channelGap) * 0.5f).coerceAtLeast(3f)
        val segW = ((width - segGap * (segments - 1)) / segments).coerceAtLeast(1.5f)
        val cr = min(barH, segW) * 0.4f * settings.cornerRadius
        val cornerRadius = CornerRadius(cr, cr)

        drawVuChannelHorizontal(0f, barH, leftLevel, leftPeak, segments, segW, segGap, cornerRadius, settings, palette, state.energy, isIdle)
        drawVuChannelHorizontal(barH + channelGap, barH, rightLevel, rightPeak, segments, segW, segGap, cornerRadius, settings, palette, state.energy, isIdle)
    } else {
        val barW = ((width - channelGap) * 0.5f).coerceAtLeast(3f)
        val segH = ((height - segGap * (segments - 1)) / segments).coerceAtLeast(1.5f)
        val cr = min(barW, segH) * 0.4f * settings.cornerRadius
        val cornerRadius = CornerRadius(cr, cr)

        drawVuChannelVertical(0f, barW, leftLevel, leftPeak, segments, segH, segGap, cornerRadius, settings, palette, state.energy, isIdle)
        drawVuChannelVertical(barW + channelGap, barW, rightLevel, rightPeak, segments, segH, segGap, cornerRadius, settings, palette, state.energy, isIdle)
    }
}

private fun DrawScope.drawVuChannelHorizontal(
    topY: Float,
    barHeight: Float,
    level: Float,
    peak: Float,
    segments: Int,
    segW: Float,
    segGap: Float,
    cornerRadius: CornerRadius,
    settings: VisualiserSettings,
    palette: VisualiserPalette,
    energy: Float,
    isIdle: Boolean,
) {
    val lit = (level * segments).toInt().coerceIn(0, segments)
    val peakIdx = ((peak * segments).toInt() - 1).coerceIn(0, segments - 1)
    for (s in 0 until segments) {
        val frac = s.toFloat() / max(1, segments - 1)
        val x = s * (segW + segGap)
        val isLit = s < lit
        val isPeak = settings.peakHold && !isIdle && peak > 0.02f && s == peakIdx
        val alphaScale = when {
            isLit || isPeak -> 1f
            else -> 0.14f
        }
        val color = palette.sampleColor(frac, energy, alphaScale)
        if (settings.glow && (isLit || isPeak)) {
            drawRoundRect(
                color = color.copy(alpha = color.alpha * 0.25f),
                topLeft = Offset(x - 1f, topY - 1f),
                size = Size(segW + 2f, barHeight + 2f),
                cornerRadius = cornerRadius,
            )
        }
        drawRoundRect(color, Offset(x, topY), Size(segW, barHeight), cornerRadius)
    }
}

private fun DrawScope.drawVuChannelVertical(
    leftX: Float,
    barWidth: Float,
    level: Float,
    peak: Float,
    segments: Int,
    segH: Float,
    segGap: Float,
    cornerRadius: CornerRadius,
    settings: VisualiserSettings,
    palette: VisualiserPalette,
    energy: Float,
    isIdle: Boolean,
) {
    val lit = (level * segments).toInt().coerceIn(0, segments)
    val peakIdx = ((peak * segments).toInt() - 1).coerceIn(0, segments - 1)
    for (s in 0 until segments) {
        val frac = s.toFloat() / max(1, segments - 1)
        val y = size.height - (s + 1) * segH - s * segGap
        val isLit = s < lit
        val isPeak = settings.peakHold && !isIdle && peak > 0.02f && s == peakIdx
        val alphaScale = if (isLit || isPeak) 1f else 0.14f
        val color = palette.sampleColor(frac, energy, alphaScale)
        if (settings.glow && (isLit || isPeak)) {
            drawRoundRect(
                color = color.copy(alpha = color.alpha * 0.25f),
                topLeft = Offset(leftX - 1f, y - 1f),
                size = Size(barWidth + 2f, segH + 2f),
                cornerRadius = cornerRadius,
            )
        }
        drawRoundRect(color, Offset(leftX, y), Size(barWidth, segH), cornerRadius)
    }
}

private fun idleScalar(state: VisualiserRenderState, settings: VisualiserSettings, phaseOffset: Double): Float =
    when (settings.idleStyle) {
        VisualiserIdleStyle.Breathe -> (0.08f + 0.05f * sin(state.phaseSeconds * 1.8 + phaseOffset).toFloat()).coerceIn(0.02f, 0.18f)
        else -> 0f
    }

private fun DrawScope.drawDots(
    settings: VisualiserSettings,
    state: VisualiserRenderState,
    palette: VisualiserPalette,
    isIdle: Boolean,
) {
    val count = min(state.barCount, state.bars.size)
    if (count <= 0) return
    val width = size.width
    val height = size.height
    val pitch = width / count
    val dotRadius = ((pitch * (1f - settings.barGap)) * 0.48f).coerceIn(2.dp.toPx(), 10.dp.toPx()).coerceAtMost(height * 0.22f)
    val usableH = (height - dotRadius * 2f).coerceAtLeast(1f)

    for (i in 0 until count) {
        val level = barLevel(i, state, settings, isIdle)
        val cx = i * pitch + pitch * 0.5f
        val cy = height - dotRadius - level * usableH
        val frac = if (palette.gradientMode == VisualiserGradientMode.Horizontal || palette.colourMode == VisualiserColourMode.Spectrum) {
            i.toFloat() / max(1, count - 1)
        } else {
            level
        }
        val color = palette.sampleColor(frac, state.energy)

        // Subtle trail below dot when active
        if (level > 0.04f) {
            drawLine(
                color = color.copy(alpha = color.alpha * if (palette.verticalFade) 0.16f else 0.22f),
                start = Offset(cx, cy),
                end = Offset(cx, height - dotRadius * 0.5f),
                strokeWidth = (dotRadius * 0.45f).coerceAtLeast(1f),
                cap = StrokeCap.Round,
            )
        }
        if (settings.glow && level > 0.02f) {
            drawCircle(
                color = color.copy(alpha = color.alpha * 0.28f),
                radius = dotRadius * 1.9f,
                center = Offset(cx, cy),
            )
        }
        drawCircle(
            color = color,
            radius = dotRadius,
            center = Offset(cx, cy),
        )

        if (settings.peakHold && !isIdle) {
            val peak = state.peaks[i].coerceIn(0f, 1f)
            if (peak > level + 0.03f) {
                val peakY = height - dotRadius - peak * usableH
                drawCircle(
                    color = palette.sampleColor(peak, state.energy, alphaScale = 0.7f),
                    radius = (dotRadius * 0.55f).coerceAtLeast(1.5f),
                    center = Offset(cx, peakY),
                )
            }
        }
    }
}

private fun DrawScope.drawOscilloscope(
    settings: VisualiserSettings,
    state: VisualiserRenderState,
    palette: VisualiserPalette,
    isIdle: Boolean,
    path: Path,
) {
    val scope = state.oscilloscope
    val count = min(scope.size, AnalysisAudioProcessor.SCOPE_SAMPLES)
    if (count < 2) return
    val width = size.width
    val height = size.height
    val cy = height * 0.5f
    val amp = (cy - 3.dp.toPx()).coerceAtLeast(1f)
    val stepX = width / (count - 1)

    fun sampleAt(i: Int): Float {
        if (!isIdle) return scope[i].coerceIn(-1f, 1f)
        return when (settings.idleStyle) {
            VisualiserIdleStyle.Breathe -> (0.08f * sin(state.phaseSeconds * 2.2 + i * 0.15).toFloat())
            else -> 0f
        }
    }

    path.reset()
    val y0 = cy - sampleAt(0) * amp
    path.moveTo(0f, y0)
    for (i in 0 until count - 1) {
        val x1 = i * stepX
        val y1 = cy - sampleAt(i) * amp
        val x2 = (i + 1) * stepX
        val y2 = cy - sampleAt(i + 1) * amp
        path.quadraticTo(x1, y1, (x1 + x2) * 0.5f, (y1 + y2) * 0.5f)
    }
    path.lineTo(width, cy - sampleAt(count - 1) * amp)

    val strokeWidth = 2.dp.toPx()
    val brush = palette.createAreaBrush(width, height, state.energy, mirrored = true)
    val solidColor = palette.sampleColor(0.6f, state.energy)

    if (settings.glow) {
        drawPath(
            path = path,
            color = solidColor.copy(alpha = solidColor.alpha * 0.28f),
            style = Stroke(width = strokeWidth * 3.5f, cap = StrokeCap.Round, join = StrokeJoin.Round),
        )
    }
    val mainStroke = Stroke(width = strokeWidth, cap = StrokeCap.Round, join = StrokeJoin.Round)
    if (brush != null) {
        drawPath(path = path, brush = brush, style = mainStroke)
    } else {
        drawPath(path = path, color = solidColor, style = mainStroke)
    }
}
