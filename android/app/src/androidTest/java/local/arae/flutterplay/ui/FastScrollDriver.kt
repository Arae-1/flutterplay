// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.ComposeTestRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeUp
import local.arae.flutterplay.ui.common.FastScrollBubbleTag
import local.arae.flutterplay.ui.common.FastScrollThumbTag
import local.arae.flutterplay.ui.common.ListTag
import local.arae.flutterplay.ui.common.PlaceholderTag

/**
 * Drives the fast scroller of a list screen in the tests: it shows the thumb with a swipe, holds the thumb with a finger, drags it to a
 * place of the list, and reads the bubble and the first row that shows.
 */
class FastScrollDriver(private val compose: ComposeTestRule) {
    fun thumbShown() = compose.onAllNodes(hasTestTag(FastScrollThumbTag)).fetchSemanticsNodes().isNotEmpty()

    /** Swipe the list, so that the thumb shows. */
    fun showThumb() {
        compose.onNodeWithTag(ListTag).performTouchInput { swipeUp() }
        compose.waitUntil(WAIT_MS) { thumbShown() }
    }

    /** Put a finger on the thumb and keep it there. */
    fun grab() {
        compose.onNodeWithTag(FastScrollThumbTag).performTouchInput { down(center) }
    }

    /** Move the finger down until the list is at [fraction] of its length. */
    fun dragTo(fraction: Float) {
        var steps = 0
        while (position() < fraction && steps++ < MAX_STEPS) {
            compose.onNodeWithTag(FastScrollThumbTag).performTouchInput { moveBy(Offset(0f, STEP_PX)) }
        }
        compose.waitForIdle()
    }

    /** Move the finger up until the list is at [fraction] of its length. */
    fun dragBackTo(fraction: Float) {
        var steps = 0
        while (position() > fraction && steps++ < MAX_STEPS) {
            compose.onNodeWithTag(FastScrollThumbTag).performTouchInput { moveBy(Offset(0f, -STEP_PX)) }
        }
        compose.waitForIdle()
    }

    fun release() {
        compose.onNodeWithTag(FastScrollThumbTag).performTouchInput { up() }
    }

    /** The place of the list from 0 to 1, as the thumb reports it. */
    fun position(): Float =
        compose.onNodeWithTag(FastScrollThumbTag).fetchSemanticsNode().config.getOrNull(SemanticsProperties.ProgressBarRangeInfo)?.current ?: 0f

    /** The letter that the bubble shows, or `null` when the bubble is not there. */
    fun bubbleLetter(): String? =
        compose.onAllNodes(hasTestTag(FastScrollBubbleTag)).fetchSemanticsNodes().firstOrNull()
            ?.config?.getOrNull(SemanticsProperties.ContentDescription)?.firstOrNull()

    /** True when a row that is on the screen is a placeholder. */
    fun placeholderShown(): Boolean {
        val list = listBounds() ?: return false
        return compose.onAllNodes(hasTestTag(PlaceholderTag)).fetchSemanticsNodes().any { it.boundsInRoot.bottom > list.top && it.boundsInRoot.top < list.bottom }
    }

    /**
     * The letter of the first item of the list that shows: the letter of a header, or the first letter of a title in the form `K - Song ...`
     * (the fake server with `--spread-titles`). The bubble letter shall be equal to it.
     */
    fun firstShownLetter(): String? {
        val list = listBounds() ?: return null
        val half = list.width / 2
        return compose.onAllNodes(androidx.compose.ui.test.SemanticsMatcher("has text") { it.config.contains(SemanticsProperties.Text) }).fetchSemanticsNodes()
            .mapNotNull { node -> letterOf(node)?.let { node to it } }
            .filter { (node, _) -> node.boundsInRoot.bottom > list.top + 1f && node.boundsInRoot.left < list.left + half }
            .minByOrNull { (node, _) -> node.boundsInRoot.top }
            ?.second
    }

    private fun letterOf(node: SemanticsNode): String? {
        val text = node.config.getOrNull(SemanticsProperties.Text)?.joinToString("") { it.text } ?: return null
        return when {
            text.length == 1 && text[0] in 'A'..'Z' -> text
            TITLE.matches(text) -> text.substring(0, 1)
            else -> null
        }
    }

    private fun listBounds() = compose.onAllNodes(hasTestTag(ListTag)).fetchSemanticsNodes().firstOrNull()?.boundsInRoot

    private companion object {
        const val WAIT_MS = 30_000L
        const val STEP_PX = 40f
        const val MAX_STEPS = 400
        val TITLE = Regex("[A-Z] - Song .*")
    }
}
