// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.data

import kotlin.math.roundToInt
import local.arae.flutterplay.core.ReplayGainModeView

/** Which gain the core uses for a song. [Auto] is the album gain when the queue plays the album in order, else the track gain. */
enum class ReplayGainMode { Off, Track, Album, Auto }

/**
 * The ReplayGain options of the user (ANDROID_ARCHITECTURE.md, section 6.4). The core chooses the gain of each song from them.
 * The gains are in dB. The core and the screens limit them to [MIN_DB] up to [MAX_DB] in steps of [STEP_DB].
 */
data class ReplayGainSettings(
    val mode: ReplayGainMode = ReplayGainMode.Off,
    /** Added to the gain of a song that has ReplayGain values. */
    val preampDb: Float = 0f,
    /** The gain of a song that has no ReplayGain values. */
    val fallbackDb: Float = 0f,
    /** Lower the gain so that the loudest peak of the song stays below full scale. */
    val preventClipping: Boolean = true,
) {
    companion object {
        const val MIN_DB = -15f
        const val MAX_DB = 15f
        const val STEP_DB = 0.5f

        /** A gain inside the limits, on a step. A value that is not a number gives 0. */
        fun limited(db: Float): Float =
            if (db.isNaN()) 0f else (db.coerceIn(MIN_DB, MAX_DB) / STEP_DB).roundToInt() * STEP_DB
    }
}

fun ReplayGainMode.toCore(): ReplayGainModeView = when (this) {
    ReplayGainMode.Off -> ReplayGainModeView.OFF
    ReplayGainMode.Track -> ReplayGainModeView.TRACK
    ReplayGainMode.Album -> ReplayGainModeView.ALBUM
    ReplayGainMode.Auto -> ReplayGainModeView.AUTO
}
