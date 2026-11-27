// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.data

import android.net.Uri
import local.arae.flutterplay.core.EqSettingsView
import local.arae.flutterplay.core.EqualizerPresetView
import kotlin.math.roundToInt

/** Ten-band graphic equalizer settings stored in DataStore. */
data class EqualizerSettings(
    val enabled: Boolean = false,
    val autoHeadroom: Boolean = true,
    val preampDb: Float = 0f,
    val gainsDb: List<Float> = List(BANDS) { 0f },
) {
    fun toCore(): EqSettingsView = EqSettingsView(
        enabled = enabled,
        autoHeadroom = autoHeadroom,
        preampDb = preampDb.toDouble(),
        gainsDb = List(BANDS) { index -> gainsDb.getOrElse(index) { 0f }.toDouble() },
        headroomDb = 0.0,
    )

    fun withBand(band: Int, gainDb: Float): EqualizerSettings {
        if (band !in 0 until BANDS) return this
        val next = MutableList(BANDS) { index -> gainsDb.getOrElse(index) { 0f } }
        next[band] = limited(gainDb)
        return copy(gainsDb = next)
    }

    companion object {
        const val BANDS = 10
        const val MIN_DB = -12f
        const val MAX_DB = 12f
        const val STEP_DB = 0.5f
        const val MAX_CROSSFADE_SECONDS = 12

        val FREQUENCIES_HZ = listOf(31.25f, 62.5f, 125f, 250f, 500f, 1000f, 2000f, 4000f, 8000f, 16000f)

        fun limited(db: Float): Float {
            if (db.isNaN()) return 0f
            val clamped = db.coerceIn(MIN_DB, MAX_DB)
            return ((clamped / STEP_DB).roundToInt() * STEP_DB).coerceIn(MIN_DB, MAX_DB)
        }
    }
}

/** A user-defined equalizer preset stored in DataStore. */
data class EqualizerUserPreset(
    val id: String,
    val name: String,
    val preampDb: Float = 0f,
    val gainsDb: List<Float> = List(EqualizerSettings.BANDS) { 0f },
) {
    fun toCore(): EqualizerPresetView = EqualizerPresetView(
        id = id,
        name = name,
        preampDb = preampDb.toDouble(),
        gainsDb = List(EqualizerSettings.BANDS) { index -> gainsDb.getOrElse(index) { 0f }.toDouble() },
    )
}

internal fun encodeGains(gains: List<Float>): String =
    List(EqualizerSettings.BANDS) { index -> gains.getOrElse(index) { 0f } }.joinToString(",")

internal fun decodeGains(text: String?): List<Float> {
    if (text.isNullOrBlank()) return List(EqualizerSettings.BANDS) { 0f }
    val parts = text.split(',')
    return List(EqualizerSettings.BANDS) { index ->
        parts.getOrNull(index)?.toFloatOrNull()?.let(EqualizerSettings::limited) ?: 0f
    }
}

internal fun encodeUserPresets(presets: List<EqualizerUserPreset>): String =
    presets.joinToString("\n") { preset ->
        listOf(
            Uri.encode(preset.id),
            Uri.encode(preset.name),
            preset.preampDb.toString(),
            encodeGains(preset.gainsDb),
        ).joinToString("|")
    }

internal fun decodeUserPresets(text: String?): List<EqualizerUserPreset> {
    if (text.isNullOrBlank()) return emptyList()
    return text.split('\n').mapNotNull { line ->
        val parts = line.split('|')
        if (parts.size < 4) return@mapNotNull null
        val id = Uri.decode(parts[0]).takeIf { it.startsWith("user:") } ?: return@mapNotNull null
        val name = Uri.decode(parts[1]).trim().takeIf { it.isNotEmpty() } ?: return@mapNotNull null
        val preamp = parts[2].toFloatOrNull()?.let(EqualizerSettings::limited) ?: 0f
        val gains = decodeGains(parts[3])
        EqualizerUserPreset(id = id, name = name, preampDb = preamp, gainsDb = gains)
    }
}
