// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay.ui

import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.isOff
import androidx.compose.ui.test.isOn
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.click
import androidx.compose.ui.test.percentOffset
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import local.arae.araeplay.MainActivity
import local.arae.araeplay.data.FakeServerSession
import local.arae.araeplay.ui.player.PILL_TAG
import local.arae.araeplay.ui.player.PlayerTags
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeNotNull
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The playback against `araeplay-fakeserver`: the app plays a stream of the server through ExoPlayer, the keys of the pill and of the
 * player change the state, and the edits of the queue reach the core. The server shall run with `--stream-seconds 30`
 * (see MOBILE_TESTING.md). Pass the address with `-e serverUrl http://127.0.0.1:<port>`. The tests are skipped without it.
 */
@RunWith(AndroidJUnit4::class)
class PlaybackTest {
    @get:Rule
    val compose = createEmptyComposeRule()

    private var scenario: ActivityScenario<MainActivity>? = null
    private val core get() = FakeServerSession.core

    @Before
    fun setUp() {
        assumeNotNull(FakeServerSession.serverUrl)
        // The question for the notification permission comes before the first playback and would stop the test.
        androidx.test.platform.app.InstrumentationRegistry.getInstrumentation().let {
            it.uiAutomation.grantRuntimePermission(it.targetContext.packageName, "android.permission.POST_NOTIFICATIONS")
        }
        // An interrupted run leaves songs starred on the server. The sync reads the marks, so the reset comes first.
        FakeServerSession.control("""{"starredIds":[]}""")
        FakeServerSession.signInAndSync()
        scenario = ActivityScenario.launch(MainActivity::class.java)
        waitForText("Albums")
    }

    @After
    fun tearDown() {
        scenario?.close()
        if (FakeServerSession.serverUrl != null) {
            core.library.queueClear()
            FakeServerSession.forget()
        }
    }

    private fun shown(text: String) = compose.onAllNodesWithText(text).fetchSemanticsNodes().isNotEmpty()

    private fun waitForText(text: String) = compose.waitUntil(WAIT_MS) { shown(text) }

    private fun waitForDescription(description: String) =
        compose.waitUntil(WAIT_MS) { compose.onAllNodes(hasContentDescription(description)).fetchSemanticsNodes().isNotEmpty() }

    private fun click(text: String) {
        waitForText(text)
        compose.onAllNodesWithText(text)[0].performClick()
    }

    private fun clickKey(description: String) {
        waitForDescription(description)
        compose.onAllNodesWithContentDescription(description)[0].performClick()
    }

    /** The queue entry that plays now. */
    private fun current() = core.queue.value.first { it.entryId == core.player.value?.currentEntryId }

    private fun waitUntil(condition: () -> Boolean) = compose.waitUntil(WAIT_MS, condition)

    /** Open the first album and press "Play". The song plays until the pill shows the pause key. */
    private fun playFirstAlbum() {
        click("Albums")
        click("Album 0000-0")
        waitForText("Song 0000-0-00")
        click("Play")
        waitForDescription("Pause")
    }

    @Test
    fun theStreamPlaysAndThePositionMoves() {
        playFirstAlbum()
        assertEquals("Song 0000-0-00", core.queue.value.first().song.title)
        assertEquals(3, core.queue.value.size)
        waitUntil { (core.player.value?.positionMs ?: 0L) > POSITION_MS }
        assertTrue(core.player.value?.playing == true)
    }

    @Test
    fun thePlayKeyAndTheNextKeyChangeTheState() {
        playFirstAlbum()
        clickKey("Pause")
        waitForDescription("Play")
        waitUntil { core.player.value?.playing == false }
        clickKey("Play")
        waitForDescription("Pause")
        waitUntil { core.player.value?.playing == true }
        clickKey("Next")
        waitUntil { core.player.value?.queueIndex == 1u }
        waitUntil { (core.player.value?.positionMs ?: 0L) > 0L && core.player.value?.playing == true }
    }

    @Test
    fun theHeartOfThePillMarksTheSong() {
        playFirstAlbum()
        // The album screen has a toggle with the same label. Only the heart of the pill marks the song.
        val heart = hasContentDescription("Favourite") and hasAnyAncestor(hasTestTag(PILL_TAG))
        val on = heart and isOn()
        val off = heart and isOff()
        waitUntil { compose.onAllNodes(off).fetchSemanticsNodes().isNotEmpty() }
        compose.onAllNodes(off)[0].performClick()
        waitUntil { compose.onAllNodes(on).fetchSemanticsNodes().isNotEmpty() }
        waitUntil { current().song.starred }
        compose.onAllNodes(on)[0].performClick()
        waitUntil { compose.onAllNodes(off).fetchSemanticsNodes().isNotEmpty() }
        waitUntil { !current().song.starred }
    }

    @Test
    fun thePlayerHasTheKeysAndTheSheet() {
        playFirstAlbum()
        compose.onNodeWithTag(PILL_TAG).performTouchInput { click(percentOffset(0.35f, 0.5f)) }
        compose.waitUntil(WAIT_MS) { compose.onAllNodes(androidx.compose.ui.test.hasTestTag(PlayerTags.Screen)).fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithTag(PlayerTags.Play).performClick()
        waitUntil { core.player.value?.playing == false }
        compose.onNodeWithTag(PlayerTags.Play).performClick()
        waitUntil { core.player.value?.playing == true }
        clickKey("More options")
        waitForText("Rating")
        compose.onAllNodesWithContentDescription("4 stars")[0].performClick()
        waitUntil { current().rating == 4 }
        compose.onAllNodesWithContentDescription("4 stars")[0].performClick()
        waitUntil { current().rating == 0 }
        compose.onAllNodesWithText("Shuffle")[0].performClick()
        waitUntil { core.player.value?.shuffle == true }
    }

    @Test
    fun theEditsOfTheQueueReachTheCore() {
        playFirstAlbum()
        val ids = core.queue.value.map { it.song.id }
        assertEquals(3, ids.size)
        // Add and remove through the core commands that the menus use.
        core.library.queueAppend(listOf(ids[0]))
        waitUntil { core.queue.value.size == 4 }
        core.library.queuePlayNext(listOf(ids[2]))
        waitUntil { core.queue.value.size == 5 && core.queue.value[1].song.id == ids[2] }
        val moved = core.queue.value[1].entryId
        core.library.queueMove(moved, 3u)
        waitUntil { core.queue.value[3].entryId == moved }
        // The Queue screen removes a song with its button and clears the queue.
        compose.onAllNodesWithContentDescription("Queue")[0].performClick()
        waitForText("Up next")
        clickKey("Remove from the queue")
        waitUntil { core.queue.value.size == 4 }
        click("Clear")
        waitUntil { core.queue.value.isEmpty() }
        waitUntil { core.player.value?.playing != true }
        assertFalse(compose.onAllNodes(hasContentDescription("Pause")).fetchSemanticsNodes().isNotEmpty())
    }

    private companion object {
        const val WAIT_MS = 60_000L
        const val POSITION_MS = 1_500L
    }
}
