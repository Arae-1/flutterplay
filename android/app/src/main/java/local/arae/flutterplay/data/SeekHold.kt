// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.data

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlin.math.abs

/**
 * The position that the screens show after a seek.
 *
 * The player needs some time to report the new position. Until then the samples show the old position, and the core moves
 * the old sample forward. The hold keeps the seek target as the shown position from the moment of the seek. It ends when a
 * sample is near the target (within [toleranceMs]) or when [timeoutMs] have passed. Samples in between are stale and the
 * hold ignores them, so the shown position never goes back to the old position.
 */
class SeekHold(
    private val toleranceMs: Long = SAMPLE_STEP_MS,
    private val timeoutMs: Long = TIMEOUT_MS,
) {
    /** The held target in milliseconds, or null. The state is observable, so a screen shows the target at once. */
    var target: Long? by mutableStateOf(null)
        private set

    private var startedNs = 0L

    fun begin(targetMs: Long, nowNs: Long) {
        startedNs = nowNs
        target = targetMs
    }

    /** The position to show for a sample. While the hold is active this is the target. */
    fun shown(sampleMs: Long, nowNs: Long): Long {
        val held = target ?: return sampleMs
        val expired = (nowNs - startedNs) / NANOSECONDS_PER_MILLISECOND >= timeoutMs
        if (!expired && abs(sampleMs - held) > toleranceMs) return held
        target = null
        return if (expired) sampleMs else maxOf(sampleMs, held)
    }

    companion object {
        /** The step of the position samples of the player. */
        const val SAMPLE_STEP_MS = 250L
        const val TIMEOUT_MS = 1_500L
        private const val NANOSECONDS_PER_MILLISECOND = 1_000_000L
    }
}
