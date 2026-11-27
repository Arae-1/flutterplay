// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.data

import kotlin.math.roundToInt

/** Display styles of the audio visualiser strip. */
enum class VisualiserStyle {
    Bars,
    Waveform,
    MirroredBars,
    ;

    fun next(): VisualiserStyle = entries[(ordinal + 1) % entries.size]
}

/** User preferences for the visualiser strip in the player. Off by default. */
data class VisualiserSettings(
    val enabled: Boolean = false,
    val style: VisualiserStyle = VisualiserStyle.Bars,
    val sensitivityDb: Float = 0f,
    val gradient: Boolean = false,
) {
    companion object {
        const val MIN_SENSITIVITY_DB = -12f
        const val MAX_SENSITIVITY_DB = 12f

        fun limitedSensitivity(value: Float): Float =
            if (value.isNaN()) 0f else value.coerceIn(MIN_SENSITIVITY_DB, MAX_SENSITIVITY_DB).roundToInt().toFloat()
    }
}
