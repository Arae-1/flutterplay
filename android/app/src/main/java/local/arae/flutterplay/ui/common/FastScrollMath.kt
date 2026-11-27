// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.common

import kotlin.math.roundToInt

/**
 * The numbers of the fast scroller. The thumb and the offset of the list use the number of items, not pixels, because the items of a
 * list differ in height (a hero, a header, a row) and a list that loads by pages does not know the height of the rows it has not read.
 * [total] is the number of all items of the list, and [visible] is the number of items that the viewport shows.
 */
internal object FastScrollMath {
    /** The length of the thumb: the share of the visible items of the track, and never less than [minimum]. */
    fun thumbLength(track: Float, visible: Int, total: Int, minimum: Float): Float {
        if (total <= 0 || visible >= total) return track.coerceAtLeast(0f)
        return (track * visible / total).coerceIn(minimum.coerceAtMost(track), track).coerceAtLeast(0f)
    }

    /** The place of the list as a number from 0 (start) to 1 (end). [firstShare] is the part of the first item that is scrolled away. */
    fun scrollFraction(first: Int, firstShare: Float, visible: Int, total: Int): Float {
        val range = total - visible
        if (range <= 0) return 0f
        return ((first + firstShare) / range).coerceIn(0f, 1f)
    }

    /** The distance of the top of the thumb from the top of the track. */
    fun thumbTop(track: Float, thumb: Float, fraction: Float): Float = ((track - thumb).coerceAtLeast(0f)) * fraction.coerceIn(0f, 1f)

    /** The place of the list for a top of the thumb. This is the opposite of [thumbTop]. */
    fun fractionAt(top: Float, track: Float, thumb: Float): Float {
        val room = track - thumb
        return if (room <= 0f) 0f else (top / room).coerceIn(0f, 1f)
    }

    /** The index of the item that goes to the top of the list for a place [fraction]. The end of the track is the last item. */
    fun targetItem(fraction: Float, visible: Int, total: Int): Int {
        if (total <= 0) return 0
        if (fraction >= 1f) return total - 1
        return (fraction.coerceAtLeast(0f) * (total - visible).coerceAtLeast(0)).roundToInt().coerceIn(0, total - 1)
    }
}
