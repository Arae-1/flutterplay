// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.data

import local.arae.flutterplay.core.ShuffleStyleView

/** The way that the shuffle puts the songs in order. The core has the rule of each style. */
enum class ShuffleStyle { Random, ByAlbum, Weighted }

/**
 * The play modes that the app keeps after a restart (ANDROID_ARCHITECTURE.md, section 6.5). The core keeps no setting, so the app sends the
 * values at each start and at each change. "Stop after song" is not here: the core clears that flag when the playback stops.
 */
data class PlayModeSettings(
    val shuffleStyle: ShuffleStyle = ShuffleStyle.Random,
    /** How many times the repeat mode "One" plays the song again. One of [REPEAT_COUNTS]. */
    val repeatCount: Int = REPEAT_COUNTS.first(),
    /** When the queue ends, the core adds similar songs and goes on. */
    val autoContinue: Boolean = false,
    /** On: the pitch stays the same when the speed changes. */
    val pitchCorrection: Boolean = true,
) {
    companion object {
        /** The counts that the user can choose. The core accepts 1 up to 10. */
        val REPEAT_COUNTS = listOf(1, 2, 3, 5, 10)
    }
}

fun ShuffleStyle.toCore(): ShuffleStyleView = when (this) {
    ShuffleStyle.Random -> ShuffleStyleView.RANDOM
    ShuffleStyle.ByAlbum -> ShuffleStyleView.BY_ALBUM
    ShuffleStyle.Weighted -> ShuffleStyleView.WEIGHTED
}

/** The style of the player state. */
fun ShuffleStyleView.toApp(): ShuffleStyle = when (this) {
    ShuffleStyleView.RANDOM -> ShuffleStyle.Random
    ShuffleStyleView.BY_ALBUM -> ShuffleStyle.ByAlbum
    ShuffleStyleView.WEIGHTED -> ShuffleStyle.Weighted
}
