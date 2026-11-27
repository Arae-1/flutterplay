// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.player

/**
 * The places of the parts of the progress line, in pixels. The handle sits in a gap of the line. The gap has the same size on both
 * sides of the handle. The played part ends at the start of the gap and never goes past the handle. The track starts at the end of
 * the gap.
 *
 * The wavy indicator draws the played part from the start to its `progress` position and adds half a stroke width for the round
 * end. So the end of the played part is at `progress * width + capRadius`. The indicator keeps its own gap, but it makes the gap
 * smaller near the start of the line. The caller therefore also cuts the gap out of the drawing ([gapStart], [gapEnd]).
 *
 * @param width the width of the line.
 * @param capRadius the radius of the round end of the played part (half the stroke width).
 * @param gap the width of the gap, handle included.
 * @param handleWidth the width of the handle that sets the travel of the handle. A thinner handle (while the finger drags) stays at
 *   the same centre.
 */
internal class SeekGeometry(
    private val width: Float,
    private val capRadius: Float,
    private val gap: Float,
    private val handleWidth: Float,
) {
    /** The centre of the handle and of the gap. The handle is at the left edge at 0 and at the right edge at 1. */
    fun handleCentre(share: Float): Float = handleWidth / 2 + share.coerceIn(0f, 1f) * (width - handleWidth)

    /** The left end of the gap. The played part ends here. */
    fun gapStart(share: Float): Float = handleCentre(share) - gap / 2

    /** The right end of the gap. The track starts here. */
    fun gapEnd(share: Float): Float = handleCentre(share) + gap / 2

    /** The `progress` of the wavy indicator that puts the round end of the played part at [gapStart]. */
    fun indicatorProgress(share: Float): Float =
        if (width <= 0f) 0f else ((gapStart(share) - capRadius) / width).coerceIn(0f, 1f)
}
