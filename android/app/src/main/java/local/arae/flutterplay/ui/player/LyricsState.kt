// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.player

import local.arae.flutterplay.core.LyricLineView
import local.arae.flutterplay.core.LyricWordView
import local.arae.flutterplay.core.LyricsView

/** What the lyrics view shows for the song that plays (ANDROID_DESIGN.md, section 7.8.1). */
sealed interface LyricsState {
    /** The lookup runs. */
    data object Loading : LyricsState

    /** [synced] is true when each line has a start time and the lines are in the order of the start. */
    data class Found(val synced: Boolean, val lines: List<LyricLineView>) : LyricsState

    /** The sources answered and have no lyrics for the song. */
    data object None : LyricsState

    /** No source answered. The user can try again. */
    data object Failed : LyricsState
}

fun LyricsView.toState(): LyricsState = when (this) {
    is LyricsView.Found -> LyricsState.Found(synced, lines)
    LyricsView.NotFound -> LyricsState.None
    LyricsView.Failed -> LyricsState.Failed
}

/**
 * The index of the line that is current at [positionMs]: the last line that starts at or before the position. A line with the
 * same start as a later line is not current (the later line wins). `null` before the first line and for no lines.
 * The lines shall be in the order of their start. This is `current_line_index` of the core (`flutterplay_core::lyrics`).
 */
fun currentLineIndex(lines: List<LyricLineView>, positionMs: Long): Int? {
    var low = 0
    var high = lines.size
    while (low < high) {
        val middle = (low + high) ushr 1
        if (lines[middle].startMs <= positionMs) low = middle + 1 else high = middle
    }
    return (low - 1).takeIf { it >= 0 }
}

/**
 * The index of the word that is current at [positionMs] within a line: the last word that starts at or before [positionMs].
 * `null` before the first word or when [words] is empty. [words] shall be sorted by `startMs`.
 */
fun currentWordIndex(words: List<LyricWordView>, positionMs: Long): Int? {
    var low = 0
    var high = words.size
    while (low < high) {
        val middle = (low + high) ushr 1
        if (words[middle].startMs <= positionMs) low = middle + 1 else high = middle
    }
    return (low - 1).takeIf { it >= 0 }
}

/**
 * Progressive fill fraction in `[0f, 1f]` for [word] at [positionMs].
 * Uses `word.endMs` when `word.endMs > word.startMs`, else [nextWordStartMs], else [lineEndMs].
 * If no end time is known, returns `1f` once `positionMs >= word.startMs`.
 */
fun wordFillProgress(
    word: LyricWordView,
    nextWordStartMs: Long?,
    lineEndMs: Long?,
    positionMs: Long,
): Float {
    if (positionMs < word.startMs) return 0f
    val endMs = when {
        word.endMs > word.startMs -> word.endMs
        nextWordStartMs != null && nextWordStartMs > word.startMs -> nextWordStartMs
        lineEndMs != null && lineEndMs > word.startMs -> lineEndMs
        else -> return 1f
    }
    if (positionMs >= endMs) return 1f
    return ((positionMs - word.startMs).toFloat() / (endMs - word.startMs).toFloat()).coerceIn(0f, 1f)
}
