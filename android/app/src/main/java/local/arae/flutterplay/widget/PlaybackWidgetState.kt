// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.widget

import local.arae.flutterplay.core.PlayerView
import local.arae.flutterplay.core.QueueRow
import kotlin.math.roundToInt

/**
 * Display state for the home screen playback widget.
 */
data class PlaybackWidgetState(
    val title: String,
    val subtitle: String,
    val coverArtId: String,
    val isPlaying: Boolean,
    val hasSong: Boolean,
)

/**
 * Localized fallback strings used when formatting [PlaybackWidgetState].
 */
data class WidgetLabels(
    val idleTitle: String,
    val idleSubtitle: String,
    val unknownTitle: String,
    val unknownArtist: String,
)

/**
 * Derives [PlaybackWidgetState] from the core's current [player] and [queue].
 */
fun resolveWidgetState(
    player: PlayerView?,
    queue: List<QueueRow>,
    labels: WidgetLabels,
): PlaybackWidgetState {
    val song = if (player != null && player.currentEntryId != 0uL) {
        queue.firstOrNull { it.entryId == player.currentEntryId }?.song
    } else {
        null
    }
    return if (song != null) {
        PlaybackWidgetState(
            title = song.title.ifBlank { labels.unknownTitle },
            subtitle = song.artistName.ifBlank { labels.unknownArtist },
            coverArtId = song.coverArtId,
            isPlaying = player?.playing == true,
            hasSong = true,
        )
    } else {
        PlaybackWidgetState(
            title = labels.idleTitle,
            subtitle = labels.idleSubtitle,
            coverArtId = "",
            isPlaying = false,
            hasSong = false,
        )
    }
}

/**
 * Returns target dimensions that fit within [maxPx] while preserving aspect ratio.
 */
fun scaleToMaxDimension(width: Int, height: Int, maxPx: Int): Pair<Int, Int> {
    if (width <= 0 || height <= 0 || maxPx <= 0) return 0 to 0
    if (width <= maxPx && height <= maxPx) return width to height
    return if (width >= height) {
        val scaledHeight = (height.toFloat() * maxPx / width).roundToInt().coerceAtLeast(1)
        maxPx to scaledHeight
    } else {
        val scaledWidth = (width.toFloat() * maxPx / height).roundToInt().coerceAtLeast(1)
        scaledWidth to maxPx
    }
}
