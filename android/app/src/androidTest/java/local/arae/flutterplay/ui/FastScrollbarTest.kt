// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui

import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToIndex
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import local.arae.flutterplay.MainActivity
import local.arae.flutterplay.data.FakeServerSession
import local.arae.flutterplay.ui.common.FastScrollThumbTag
import local.arae.flutterplay.ui.common.ListTag
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeNotNull
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The fast scroller on the lists of the fake server (MOBILE_TESTING.md, "Fast scroller tests"). The server needs 100 artists,
 * 1000 albums, 3000 songs, and `--spread-titles`: the titles of the songs start with the letters A to Z in blocks, so a list sorted
 * by title has 26 sections. Pass the address with `-e serverUrl http://127.0.0.1:<port>`. The tests are skipped without it.
 */
@RunWith(AndroidJUnit4::class)
class FastScrollbarTest {
    @get:Rule
    val compose = createEmptyComposeRule()

    private var scenario: ActivityScenario<MainActivity>? = null
    private val driver by lazy { FastScrollDriver(compose) }

    @Before
    fun setUp() {
        assumeNotNull(FakeServerSession.serverUrl)
        FakeServerSession.signInAndSync()
        scenario = ActivityScenario.launch(MainActivity::class.java)
        waitForText("Albums")
    }

    @After
    fun tearDown() {
        scenario?.close()
        if (FakeServerSession.serverUrl != null) FakeServerSession.forget()
    }

    private fun shown(text: String) = compose.onAllNodesWithText(text).fetchSemanticsNodes().isNotEmpty()

    private fun waitForText(text: String) = compose.waitUntil(WAIT_MS) { shown(text) }

    private fun click(text: String) {
        waitForText(text)
        compose.onAllNodesWithText(text)[0].performClick()
    }

    @Test
    fun theArtistListScrollsToItsEndWithoutACrash() {
        click("Artists")
        waitForText("100 artists")
        val list = compose.onNodeWithTag(ListTag)
        // The list has the full length at once. The last valid index is found by a search, as the library tests do.
        var valid = 0
        var refused = LARGEST_INDEX
        while (refused - valid > 1) {
            val middle = (valid + refused) / 2
            if (runCatching { list.performScrollToIndex(middle) }.isSuccess) valid = middle else refused = middle
        }
        list.performScrollToIndex(valid)
        waitForText("Artist 0099")
        compose.waitForIdle()
    }

    @Test
    fun aDragOfTheThumbToEightyPercentShowsRealRowsAndTheBubbleHasTheLetterOfTheFirstRow() {
        click("Songs")
        waitForText("3000 songs")
        driver.showThumb()
        driver.grab()
        driver.dragTo(0.2f)
        val early = driver.bubbleLetter()
        assertNotNull("The bubble shows while the thumb is held.", early)
        driver.dragTo(0.8f)
        // A row that is not loaded shows as a placeholder. The page of the rows arrives from the core.
        compose.waitUntil(WAIT_MS) { !driver.placeholderShown() && driver.firstShownLetter() != null }
        val late = driver.bubbleLetter()
        assertNotNull(late)
        assertEquals("The bubble has the letter of the first item that shows.", driver.firstShownLetter(), late)
        assertNotEquals("The fake server needs --spread-titles: the letters of the sections differ.", early, late)
        driver.release()
        // The rows stay real after the finger lifts.
        compose.waitForIdle()
        assertFalse(driver.placeholderShown())
        assertTrue(driver.position() > 0.7f)
    }

    @Test
    fun theThumbFadesOutWhenTheListIsIdle() {
        click("Songs")
        waitForText("3000 songs")
        assertFalse("The thumb is hidden while the list rests.", driver.thumbShown())
        driver.showThumb()
        assertTrue(driver.thumbShown())
        // The thumb stays about 1.5 s after the last scroll, then it fades out and leaves the composition.
        compose.waitUntil(WAIT_MS) { !driver.thumbShown() }
        compose.onAllNodes(hasTestTag(FastScrollThumbTag)).assertCountEquals(0)
    }

    private companion object {
        const val WAIT_MS = 60_000L
        const val LARGEST_INDEX = 65_536
    }
}
