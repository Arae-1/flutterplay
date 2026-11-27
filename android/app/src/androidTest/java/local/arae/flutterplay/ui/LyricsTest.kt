// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui

import androidx.compose.ui.test.assertTextContains
import androidx.compose.ui.test.click
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.assertHasNoClickAction
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.percentOffset
import androidx.compose.ui.test.swipeDown
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import local.arae.flutterplay.MainActivity
import local.arae.flutterplay.data.FakeServerSession
import local.arae.flutterplay.ui.player.LyricsTags
import local.arae.flutterplay.ui.player.PILL_TAG
import local.arae.flutterplay.ui.player.PlayerTags
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeNotNull
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The lyrics view of the full-screen player (ANDROID_DESIGN.md, section 7.8.1) against `flutterplay-fakeserver`. The server of the playback
 * service tests (`--stream-seconds 300`) serves the lyrics through its control path. Pass the address with `-e serverUrl`.
 */
@RunWith(AndroidJUnit4::class)
class LyricsTest {
    @get:Rule
    val compose = createEmptyComposeRule()

    private var scenario: ActivityScenario<MainActivity>? = null
    private val core get() = FakeServerSession.core

    @Before
    fun setUp() {
        assumeNotNull(FakeServerSession.serverUrl)
        InstrumentationRegistry.getInstrumentation().let {
            it.uiAutomation.grantRuntimePermission(it.targetContext.packageName, "android.permission.POST_NOTIFICATIONS")
        }
    }

    @After
    fun tearDown() {
        scenario?.close()
        if (FakeServerSession.serverUrl != null) {
            FakeServerSession.control("""{"failingEndpoint":""}""")
            core.library.queueClear()
            FakeServerSession.forget()
        }
    }

    private fun tagged(tag: String) = compose.onAllNodes(hasTestTag(tag)).fetchSemanticsNodes().isNotEmpty()

    private fun shown(text: String) = compose.onAllNodesWithText(text).fetchSemanticsNodes().isNotEmpty()

    private fun waitFor(condition: () -> Boolean) = compose.waitUntil(WAIT_MS, condition)

    /** Start the first album, open the player, and open the lyrics. The lyrics of the server shall be set before the call. */
    private fun openLyrics() {
        scenario = ActivityScenario.launch(MainActivity::class.java)
        waitFor { shown("Albums") }
        compose.onAllNodesWithText("Albums")[0].performClick()
        waitFor { shown("Album 0000-0") }
        compose.onAllNodesWithText("Album 0000-0")[0].performClick()
        waitFor { shown("Song 0000-0-00") }
        compose.onAllNodesWithText("Play")[0].performClick()
        waitFor { compose.onAllNodes(hasContentDescription("Pause")).fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithTag(PILL_TAG).performTouchInput { click(percentOffset(0.35f, 0.5f)) }
        waitFor { tagged(PlayerTags.Screen) }
        compose.onNodeWithTag(PlayerTags.Lyrics).performClick()
        waitFor { tagged(LyricsTags.Panel) }
    }

    private fun currentLine() = compose.onNodeWithTag(LyricsTags.Current)

    @Test
    fun theCurrentLineFollowsThePositionAndATapSeeks() {
        FakeServerSession.signInAndSync()
        FakeServerSession.setLyrics("s0-0-0", synced = true, lines = SYNCED)
        openLyrics()
        // The song starts at 0: the first line is current. The lines come from the server through the core.
        waitFor { tagged(LyricsTags.Current) }
        currentLine().assertTextContains("First line")

        core.seek(65_000)
        waitFor { compose.onAllNodes(hasTestTag(LyricsTags.Current) and hasText("Line 33")).fetchSemanticsNodes().isNotEmpty() }
        // The view follows the line: it scrolls the current line into the list.
        assertTrue(compose.onNodeWithTag(LyricsTags.Current).fetchSemanticsNode().layoutInfo.isPlaced)

        // A tap on a line seeks to its start. The song goes on from there.
        compose.onNodeWithText("Line 35").performClick()
        waitFor { (core.player.value?.positionMs ?: 0L) in 68_000L..80_000L }
        waitFor { compose.onAllNodes(hasTestTag(LyricsTags.Current) and hasText("Line 35")).fetchSemanticsNodes().isNotEmpty() }
    }

    @Test
    fun aScrollByHandStopsTheFollowAndTheButtonBringsItBack() {
        FakeServerSession.signInAndSync()
        FakeServerSession.setLyrics("s0-0-0", synced = true, lines = SYNCED)
        openLyrics()
        waitFor { tagged(LyricsTags.Current) }
        assertEquals(0, compose.onAllNodes(hasTestTag(LyricsTags.Follow)).fetchSemanticsNodes().size)

        compose.onNodeWithTag(LyricsTags.List).performTouchInput { swipeDown() }
        waitFor { tagged(LyricsTags.Follow) }
        compose.onNodeWithTag(LyricsTags.Follow).performClick()
        waitFor { !tagged(LyricsTags.Follow) }
    }

    @Test
    fun plainLyricsScrollAndNoLineSeeks() {
        FakeServerSession.signInAndSync()
        FakeServerSession.setLyrics("s0-0-0", synced = false, lines = listOf(0L to "Plain one", 0L to "Plain two"))
        openLyrics()
        waitFor { shown("Plain one") }
        compose.onNodeWithText("Plain two").assertHasNoClickAction()
        assertEquals(0, compose.onAllNodes(hasTestTag(LyricsTags.Current)).fetchSemanticsNodes().size)
        assertEquals(0, compose.onAllNodes(hasTestTag(LyricsTags.Follow)).fetchSemanticsNodes().size)
    }

    @Test
    fun aSongWithoutLyricsShowsTheEmptyText() {
        FakeServerSession.signInAndSync()
        openLyrics()
        waitFor { tagged(LyricsTags.None) }
        compose.onNodeWithText("No lyrics").assertHasNoClickAction()
    }

    @Test
    fun aFailedLookupShowsTheErrorAndTryAgainLoadsTheLyrics() {
        FakeServerSession.signInAndSync()
        FakeServerSession.setLyrics("s0-0-0", synced = true, lines = SYNCED)
        FakeServerSession.control("""{"failingEndpoint":"getLyricsBySongId"}""")
        openLyrics()
        waitFor { shown("The lyrics did not load.") }
        FakeServerSession.control("""{"failingEndpoint":""}""")
        compose.onNodeWithText("Try again").performClick()
        waitFor { tagged(LyricsTags.Current) }
        currentLine().assertTextContains("First line")
    }

    @Test
    fun theCoverButtonBringsTheCoverBack() {
        FakeServerSession.signInAndSync()
        openLyrics()
        compose.onAllNodesWithContentDescription("Show the cover")[0].performClick()
        waitFor { !tagged(LyricsTags.Panel) }
        waitFor { compose.onAllNodes(hasContentDescription("Show lyrics")).fetchSemanticsNodes().isNotEmpty() }
    }

    private companion object {
        const val WAIT_MS = 60_000L

        /** 60 lines, one each two seconds, so the song of 300 seconds has a current line at each position of the tests. */
        val SYNCED: List<Pair<Long, String>> = listOf(0L to "First line") + (1..60).map { it * 2_000L to "Line ${it + 1}" }
    }
}
