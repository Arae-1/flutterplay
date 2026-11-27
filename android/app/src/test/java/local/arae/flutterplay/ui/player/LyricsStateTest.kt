// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.player

import local.arae.flutterplay.core.LyricLineView
import local.arae.flutterplay.core.LyricWordView
import local.arae.flutterplay.core.LyricsView
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class LyricsStateTest {
    private fun line(start: Long, text: String = "", words: List<LyricWordView> = emptyList()) =
        LyricLineView(start, text, words)

    private fun word(start: Long, end: Long = 0L, text: String = "") =
        LyricWordView(start, end, text)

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

    @Test
    fun theCurrentWordIsTheLastWordThatStarted() {
        val words = listOf(word(1000, 1400, "one "), word(1400, 1800, "two "), word(2000, 2500, "three"))
        assertNull(currentWordIndex(words, 999))
        assertEquals(0, currentWordIndex(words, 1000))
        assertEquals(0, currentWordIndex(words, 1399))
        assertEquals(1, currentWordIndex(words, 1400))
        assertEquals(2, currentWordIndex(words, 2500))
        assertNull(currentWordIndex(emptyList(), 1000))
    }

    @Test
    fun wordFillProgressInterpolatesFromExplicitEndOrNextStart() {
        val explicit = word(1000, 1400, "one ")
        assertEquals(0f, wordFillProgress(explicit, 1500, 3000, 999), 1e-4f)
        assertEquals(0f, wordFillProgress(explicit, 1500, 3000, 1000), 1e-4f)
        assertEquals(0.5f, wordFillProgress(explicit, 1500, 3000, 1200), 1e-4f)
        assertEquals(1f, wordFillProgress(explicit, 1500, 3000, 1400), 1e-4f)
        assertEquals(1f, wordFillProgress(explicit, 1500, 3000, 1600), 1e-4f)

        val inferredFromNext = word(1000, 0, "one ")
        assertEquals(0.5f, wordFillProgress(inferredFromNext, 1600, 3000, 1300), 1e-4f)
        assertEquals(1f, wordFillProgress(inferredFromNext, 1600, 3000, 1600), 1e-4f)

        val inferredFromLine = word(2000, 0, "last")
        assertEquals(0.5f, wordFillProgress(inferredFromLine, null, 3000, 2500), 1e-4f)

        val noEndKnown = word(2000, 0, "last")
        assertEquals(0f, wordFillProgress(noEndKnown, null, null, 1999), 1e-4f)
        assertEquals(1f, wordFillProgress(noEndKnown, null, null, 2000), 1e-4f)
    }
}
