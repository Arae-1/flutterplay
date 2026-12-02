// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.data

import kotlin.math.roundToInt

/** Display styles of the audio visualiser. */
enum class VisualiserStyle {
    Bars,
    MirroredBars,
    SegmentedBars,
    SmoothWave,
    MirroredWave,
    Waveform,
    Circular,
    StereoVu,
    Dots,
    Oscilloscope,
    ;

    fun next(): VisualiserStyle = entries[(ordinal + 1) % entries.size]
}

/** Placement of the visualiser relative to the album cover in the full-screen player. */
enum class CoverVisualiserPlacement {
    Off,
    BehindArt,
    AroundArt,
    ToggleFull,
}

/** Band symmetry / mirroring arrangement for spectrum-based styles. */
enum class VisualiserSymmetry {
    None,
    CenterOut,
    EdgesIn,
    Reversed,
}

/** Visual behaviour when audio is paused or silent. */
enum class VisualiserIdleStyle {
    Hidden,
    Baseline,
    Breathe,
}

/** Colour source for rendering the visualiser. */
enum class VisualiserColourMode {
    ThemeAccent,
    AlbumPalette,
    CustomSolid,
    CustomGradient,
    Spectrum,
    EnergyReactive,
}

/** Gradient direction / distribution across the visualiser. */
enum class VisualiserGradientMode {
    None,
    Vertical,
    PerBar,
    Horizontal,
    Radial,
}

/** A reusable visualiser preset capturing style, shape, colour, and audio response settings. */
data class VisualiserPreset(
    val id: String,
    val name: String,
    val builtIn: Boolean = false,
    val style: VisualiserStyle = VisualiserStyle.Bars,
    val barCount: Int = 0,
    val barGap: Float = 0.25f,
    val cornerRadius: Float = 0.35f,
    val peakHold: Boolean = true,
    val peakHoldMs: Int = 450,
    val peakFallSpeed: Float = 1.0f,
    val symmetry: VisualiserSymmetry = VisualiserSymmetry.None,
    val idleStyle: VisualiserIdleStyle = VisualiserIdleStyle.Baseline,
    val waveformSmooth: Boolean = true,
    val glow: Boolean = false,
    val opacity: Float = 1.0f,
    val colourMode: VisualiserColourMode = VisualiserColourMode.ThemeAccent,
    val gradientMode: VisualiserGradientMode = VisualiserGradientMode.PerBar,
    val customColourArgb: Int = VisualiserSettings.DEFAULT_CUSTOM_COLOUR_ARGB,
    val midColourArgb: Int = VisualiserSettings.DEFAULT_MID_COLOUR_ARGB,
    val secondColourArgb: Int = VisualiserSettings.DEFAULT_SECOND_COLOUR_ARGB,
    val useThreeStop: Boolean = false,
    val verticalFade: Boolean = false,
    val enforceContrast: Boolean = true,
    val sensitivityDb: Float = 0f,
    val frequencyTiltDb: Float = 3f,
    val attackMs: Int = 25,
    val releaseMs: Int = 200,
) {
    /** Returns a copy of [settings] with this preset's visual and audio parameters applied. */
    fun applyTo(settings: VisualiserSettings): VisualiserSettings = settings.copy(
        style = style,
        barCount = VisualiserSettings.limitedBarCount(barCount),
        barGap = VisualiserSettings.limitedBarGap(barGap),
        cornerRadius = VisualiserSettings.limitedCornerRadius(cornerRadius),
        peakHold = peakHold,
        peakHoldMs = VisualiserSettings.limitedPeakHoldMs(peakHoldMs),
        peakFallSpeed = VisualiserSettings.limitedPeakFallSpeed(peakFallSpeed),
        symmetry = symmetry,
        idleStyle = idleStyle,
        waveformSmooth = waveformSmooth,
        glow = glow,
        opacity = VisualiserSettings.limitedOpacity(opacity),
        colourMode = colourMode,
        gradientMode = gradientMode,
        customColourArgb = customColourArgb,
        midColourArgb = midColourArgb,
        secondColourArgb = secondColourArgb,
        useThreeStop = useThreeStop,
        verticalFade = verticalFade,
        enforceContrast = enforceContrast,
        sensitivityDb = VisualiserSettings.limitedSensitivity(sensitivityDb),
        frequencyTiltDb = VisualiserSettings.limitedFrequencyTilt(frequencyTiltDb),
        attackMs = VisualiserSettings.limitedAttackMs(attackMs),
        releaseMs = VisualiserSettings.limitedReleaseMs(releaseMs),
    )

    companion object {
        const val USER_ID_PREFIX = "user:"

        fun fromSettings(id: String, name: String, settings: VisualiserSettings): VisualiserPreset = VisualiserPreset(
            id = if (id.startsWith(USER_ID_PREFIX)) id else "$USER_ID_PREFIX$id",
            name = name.trim(),
            builtIn = false,
            style = settings.style,
            barCount = settings.barCount,
            barGap = settings.barGap,
            cornerRadius = settings.cornerRadius,
            peakHold = settings.peakHold,
            peakHoldMs = settings.peakHoldMs,
            peakFallSpeed = settings.peakFallSpeed,
            symmetry = settings.symmetry,
            idleStyle = settings.idleStyle,
            waveformSmooth = settings.waveformSmooth,
            glow = settings.glow,
            opacity = settings.opacity,
            colourMode = settings.colourMode,
            gradientMode = settings.gradientMode,
            customColourArgb = settings.customColourArgb,
            midColourArgb = settings.midColourArgb,
            secondColourArgb = settings.secondColourArgb,
            useThreeStop = settings.useThreeStop,
            verticalFade = settings.verticalFade,
            enforceContrast = settings.enforceContrast,
            sensitivityDb = settings.sensitivityDb,
            frequencyTiltDb = settings.frequencyTiltDb,
            attackMs = settings.attackMs,
            releaseMs = settings.releaseMs,
        )
    }
}

/** Built-in visualiser presets matching desktop parity. */
object VisualiserPresets {
    val builtIn: List<VisualiserPreset> = listOf(
        VisualiserPreset(
            id = "builtin:classic_bars",
            name = "Classic Bars",
            builtIn = true,
            style = VisualiserStyle.Bars,
            barCount = 32,
            barGap = 0.25f,
            cornerRadius = 0.35f,
            peakHold = true,
            peakHoldMs = 450,
            peakFallSpeed = 1.0f,
            colourMode = VisualiserColourMode.ThemeAccent,
            gradientMode = VisualiserGradientMode.PerBar,
            sensitivityDb = 0f,
            frequencyTiltDb = 3f,
            attackMs = 25,
            releaseMs = 200,
        ),
        VisualiserPreset(
            id = "builtin:ambient_glow",
            name = "Ambient Glow",
            builtIn = true,
            style = VisualiserStyle.SmoothWave,
            barCount = 32,
            peakHold = false,
            idleStyle = VisualiserIdleStyle.Breathe,
            waveformSmooth = true,
            glow = true,
            opacity = 0.85f,
            colourMode = VisualiserColourMode.AlbumPalette,
            gradientMode = VisualiserGradientMode.Horizontal,
            verticalFade = true,
            sensitivityDb = 1f,
            frequencyTiltDb = 2f,
            attackMs = 45,
            releaseMs = 360,
        ),
        VisualiserPreset(
            id = "builtin:retro_led",
            name = "Retro LED",
            builtIn = true,
            style = VisualiserStyle.SegmentedBars,
            barCount = 24,
            barGap = 0.22f,
            cornerRadius = 0.15f,
            peakHold = true,
            peakHoldMs = 650,
            peakFallSpeed = 0.8f,
            colourMode = VisualiserColourMode.CustomGradient,
            gradientMode = VisualiserGradientMode.Vertical,
            customColourArgb = 0xFF22C55E.toInt(),
            midColourArgb = 0xFFFACC15.toInt(),
            secondColourArgb = 0xFFEF4444.toInt(),
            useThreeStop = true,
            sensitivityDb = 0f,
            frequencyTiltDb = 3f,
            attackMs = 15,
            releaseMs = 180,
        ),
        VisualiserPreset(
            id = "builtin:silk_ribbon",
            name = "Silk Ribbon",
            builtIn = true,
            style = VisualiserStyle.MirroredWave,
            barCount = 48,
            peakHold = false,
            symmetry = VisualiserSymmetry.CenterOut,
            idleStyle = VisualiserIdleStyle.Breathe,
            waveformSmooth = true,
            glow = true,
            opacity = 0.9f,
            colourMode = VisualiserColourMode.AlbumPalette,
            gradientMode = VisualiserGradientMode.Horizontal,
            sensitivityDb = 0f,
            frequencyTiltDb = 3f,
            attackMs = 35,
            releaseMs = 300,
        ),
        VisualiserPreset(
            id = "builtin:vinyl_halo",
            name = "Vinyl Halo",
            builtIn = true,
            style = VisualiserStyle.Circular,
            barCount = 48,
            barGap = 0.25f,
            cornerRadius = 0.5f,
            peakHold = true,
            peakHoldMs = 500,
            peakFallSpeed = 1.0f,
            glow = true,
            colourMode = VisualiserColourMode.Spectrum,
            gradientMode = VisualiserGradientMode.Radial,
            sensitivityDb = 0f,
            frequencyTiltDb = 4f,
            attackMs = 20,
            releaseMs = 220,
        ),
        VisualiserPreset(
            id = "builtin:studio_vu",
            name = "Studio VU",
            builtIn = true,
            style = VisualiserStyle.StereoVu,
            barCount = 32,
            cornerRadius = 0.2f,
            peakHold = true,
            peakHoldMs = 900,
            peakFallSpeed = 0.6f,
            colourMode = VisualiserColourMode.CustomGradient,
            gradientMode = VisualiserGradientMode.Horizontal,
            customColourArgb = 0xFF22C55E.toInt(),
            midColourArgb = 0xFFF59E0B.toInt(),
            secondColourArgb = 0xFFEF4444.toInt(),
            useThreeStop = true,
            sensitivityDb = 0f,
            frequencyTiltDb = 0f,
            attackMs = 15,
            releaseMs = 280,
        ),
        VisualiserPreset(
            id = "builtin:minimal_dots",
            name = "Minimal Dots",
            builtIn = true,
            style = VisualiserStyle.Dots,
            barCount = 32,
            barGap = 0.35f,
            cornerRadius = 1.0f,
            peakHold = false,
            idleStyle = VisualiserIdleStyle.Breathe,
            colourMode = VisualiserColourMode.ThemeAccent,
            gradientMode = VisualiserGradientMode.None,
            sensitivityDb = 0f,
            frequencyTiltDb = 3f,
            attackMs = 25,
            releaseMs = 220,
        ),
    )

    fun byId(id: String): VisualiserPreset? = builtIn.firstOrNull { it.id == id }
}

/** User preferences for the audio visualiser across player surfaces. Off by default. */
data class VisualiserSettings(
    val enabled: Boolean = false,
    val style: VisualiserStyle = VisualiserStyle.Bars,
    // Placements
    val coverPlacement: CoverVisualiserPlacement = CoverVisualiserPlacement.ToggleFull,
    val showInSheetBackdrop: Boolean = true,
    val showInStrip: Boolean = false,
    val showInMiniPlayer: Boolean = false,
    val backdropOpacity: Float = 0.22f,
    // Shape
    val barCount: Int = 0,
    val barGap: Float = 0.25f,
    val cornerRadius: Float = 0.35f,
    val peakHold: Boolean = true,
    val peakHoldMs: Int = 450,
    val peakFallSpeed: Float = 1.0f,
    val symmetry: VisualiserSymmetry = VisualiserSymmetry.None,
    val idleStyle: VisualiserIdleStyle = VisualiserIdleStyle.Baseline,
    val waveformSmooth: Boolean = true,
    val glow: Boolean = false,
    val opacity: Float = 1.0f,
    val stripHeightDp: Int = 32,
    // Colour
    val colourMode: VisualiserColourMode = VisualiserColourMode.ThemeAccent,
    val gradientMode: VisualiserGradientMode = VisualiserGradientMode.PerBar,
    val customColourArgb: Int = DEFAULT_CUSTOM_COLOUR_ARGB,
    val midColourArgb: Int = DEFAULT_MID_COLOUR_ARGB,
    val secondColourArgb: Int = DEFAULT_SECOND_COLOUR_ARGB,
    val useThreeStop: Boolean = false,
    val verticalFade: Boolean = false,
    val enforceContrast: Boolean = true,
    // Audio & Motion
    val sensitivityDb: Float = 0f,
    val frequencyTiltDb: Float = 3f,
    val attackMs: Int = 25,
    val releaseMs: Int = 200,
    val syncOffsetMs: Int = 80,
    val highRefresh: Boolean = true,
    // Custom Presets
    val customPresets: List<VisualiserPreset> = emptyList(),
) {
    /** Applies [preset] while preserving enabled state, placements, sync offset, refresh rate, and custom presets. */
    fun applyPreset(preset: VisualiserPreset): VisualiserSettings = preset.applyTo(this)

    /** Saves or updates a custom preset with [name] using the current settings. */
    fun saveCustomPreset(name: String, id: String? = null): VisualiserSettings {
        val trimmed = name.trim()
        if (trimmed.isEmpty()) return this
        val presetId = id?.takeIf { it.isNotBlank() }?.let {
            if (it.startsWith(VisualiserPreset.USER_ID_PREFIX)) it else "${VisualiserPreset.USER_ID_PREFIX}$it"
        } ?: nextCustomPresetId(trimmed)
        val preset = VisualiserPreset.fromSettings(presetId, trimmed, this)
        val existingIdx = customPresets.indexOfFirst { it.id == presetId }
        val updated = if (existingIdx >= 0) {
            customPresets.toMutableList().apply { set(existingIdx, preset) }
        } else {
            customPresets + preset
        }
        return copy(customPresets = updated)
    }

    /** Removes the custom preset with [id], if present. */
    fun deleteCustomPreset(id: String): VisualiserSettings =
        copy(customPresets = customPresets.filterNot { it.id == id })

    private fun nextCustomPresetId(name: String): String {
        val slug = name.lowercase().replace(Regex("[^a-z0-9]+"), "_").trim('_').ifEmpty { "preset" }
        var candidate = "${VisualiserPreset.USER_ID_PREFIX}$slug"
        var n = 2
        while (customPresets.any { it.id == candidate }) {
            candidate = "${VisualiserPreset.USER_ID_PREFIX}${slug}_$n"
            n++
        }
        return candidate
    }

    companion object {
        const val MIN_SENSITIVITY_DB = -12f
        const val MAX_SENSITIVITY_DB = 12f
        const val MIN_FREQUENCY_TILT_DB = -6f
        const val MAX_FREQUENCY_TILT_DB = 12f
        const val MIN_ATTACK_MS = 5
        const val MAX_ATTACK_MS = 120
        const val MIN_RELEASE_MS = 60
        const val MAX_RELEASE_MS = 800
        const val MIN_PEAK_HOLD_MS = 100
        const val MAX_PEAK_HOLD_MS = 2000
        const val MIN_PEAK_FALL_SPEED = 0.2f
        const val MAX_PEAK_FALL_SPEED = 3.0f
        const val MIN_SYNC_OFFSET_MS = 0
        const val MAX_SYNC_OFFSET_MS = 400
        const val MIN_BAR_GAP = 0f
        const val MAX_BAR_GAP = 0.6f
        const val MIN_CORNER_RADIUS = 0f
        const val MAX_CORNER_RADIUS = 1.0f
        const val MIN_OPACITY = 0.1f
        const val MAX_OPACITY = 1.0f
        const val MIN_BACKDROP_OPACITY = 0.05f
        const val MAX_BACKDROP_OPACITY = 0.8f
        const val MIN_STRIP_HEIGHT_DP = 20
        const val MAX_STRIP_HEIGHT_DP = 64

        const val DEFAULT_CUSTOM_COLOUR_ARGB = 0xFF6750A4.toInt()
        const val DEFAULT_MID_COLOUR_ARGB = 0xFFE86F51.toInt()
        const val DEFAULT_SECOND_COLOUR_ARGB = 0xFF2EC4B6.toInt()

        val BAR_COUNT_CHOICES = listOf(0, 16, 24, 32, 48, 64)

        fun limitedSensitivity(value: Float): Float =
            if (value.isNaN()) 0f else value.coerceIn(MIN_SENSITIVITY_DB, MAX_SENSITIVITY_DB).roundToInt().toFloat()

        fun limitedFrequencyTilt(value: Float): Float =
            if (value.isNaN()) 3f else (value.coerceIn(MIN_FREQUENCY_TILT_DB, MAX_FREQUENCY_TILT_DB) * 2f).roundToInt() / 2f

        fun limitedAttackMs(value: Int): Int = value.coerceIn(MIN_ATTACK_MS, MAX_ATTACK_MS)

        fun limitedReleaseMs(value: Int): Int = value.coerceIn(MIN_RELEASE_MS, MAX_RELEASE_MS)

        fun limitedPeakHoldMs(value: Int): Int = value.coerceIn(MIN_PEAK_HOLD_MS, MAX_PEAK_HOLD_MS)

        fun limitedPeakFallSpeed(value: Float): Float =
            if (value.isNaN()) 1.0f else (value.coerceIn(MIN_PEAK_FALL_SPEED, MAX_PEAK_FALL_SPEED) * 10f).roundToInt() / 10f

        fun limitedSyncOffsetMs(value: Int): Int = value.coerceIn(MIN_SYNC_OFFSET_MS, MAX_SYNC_OFFSET_MS)

        fun limitedBarCount(value: Int): Int = if (value in BAR_COUNT_CHOICES) value else 0

        fun limitedBarGap(value: Float): Float =
            if (value.isNaN()) 0.25f else value.coerceIn(MIN_BAR_GAP, MAX_BAR_GAP)

        fun limitedCornerRadius(value: Float): Float =
            if (value.isNaN()) 0.35f else value.coerceIn(MIN_CORNER_RADIUS, MAX_CORNER_RADIUS)

        fun limitedOpacity(value: Float): Float =
            if (value.isNaN()) 1.0f else value.coerceIn(MIN_OPACITY, MAX_OPACITY)

        fun limitedBackdropOpacity(value: Float): Float =
            if (value.isNaN()) 0.22f else value.coerceIn(MIN_BACKDROP_OPACITY, MAX_BACKDROP_OPACITY)

        fun limitedStripHeightDp(value: Int): Int = value.coerceIn(MIN_STRIP_HEIGHT_DP, MAX_STRIP_HEIGHT_DP)
    }
}
