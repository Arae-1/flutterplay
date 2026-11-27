// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.player

import local.arae.flutterplay.core.LyricLineView
import local.arae.flutterplay.core.LyricsView
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class LyricsStateTest {
    private fun line(start: Long, text: String = "") = LyricLineView(start, text)

    // The vectors are the ones of `the_current_line_is_the_last_line_that_started` in the core (rust/crates/flutterplay-core/src/lyrics.rs).
    @Test
    fun theCurrentLineIsTheLastLineThatStarted() {
        val lines = listOf(line(1000), line(2000), line(2000), line(5000))
        assertNull(currentLineIndex(lines, 0))
        assertNull(currentLineIndex(lines, 999))
        assertEquals(0, currentLineIndex(lines, 1000))
        assertEquals(0, currentLineIndex(lines, 1999))
        assertEquals(2, currentLineIndex(lines, 2000))
        assertEquals(2, currentLineIndex(lines, 4999))
        assertEquals(3, currentLineIndex(lines, 5000))
        assertEquals(3, currentLineIndex(lines, 3_600_000))
    }

    @Test
    fun noLinesGiveNoCurrentLine() {
        assertNull(currentLineIndex(emptyList(), 5000))
    }

    @Test
    fun aSingleLineIsCurrentFromItsStart() {
        val lines = listOf(line(0))
        assertEquals(0, currentLineIndex(lines, 0))
        assertEquals(0, currentLineIndex(lines, 10))
    }

    @Test
    fun aNegativePositionIsBeforeTheFirstLine() {
        assertNull(currentLineIndex(listOf(line(0)), -1))
    }

    @Test
    fun theAnswersOfTheCoreMapToTheStates() {
        val lines = listOf(line(1, "a"))
        assertEquals(LyricsState.Found(true, lines), LyricsView.Found(true, lines).toState())
        assertEquals(LyricsState.Found(false, lines), LyricsView.Found(false, lines).toState())
        assertEquals(LyricsState.None, LyricsView.NotFound.toState())
        assertEquals(LyricsState.Failed, LyricsView.Failed.toState())
    }
}
