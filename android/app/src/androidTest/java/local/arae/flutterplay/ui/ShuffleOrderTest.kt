// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui

import androidx.compose.ui.test.click
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.percentOffset
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTouchInput
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import kotlinx.coroutines.runBlocking
import local.arae.flutterplay.MainActivity
import local.arae.flutterplay.core.ListFilter
import local.arae.flutterplay.data.FakeServerSession
import local.arae.flutterplay.ui.player.PILL_TAG
import local.arae.flutterplay.ui.player.PlayerTags
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeNotNull
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The shuffle switch of the overflow sheet changes the order of the queue, not only the flag: the list "Up next" and the key "Next"
 * follow the new order, and the switch in the off position gives the list order back. The server shall run as for `PlaybackTest`.
 */
@RunWith(AndroidJUnit4::class)
class ShuffleOrderTest {
    @get:Rule
    val compose = createEmptyComposeRule()

    private var scenario: ActivityScenario<MainActivity>? = null
    private val core get() = FakeServerSession.core

    @Before
    fun setUp() {
        assumeNotNull(FakeServerSession.serverUrl)
        androidx.test.platform.app.InstrumentationRegistry.getInstrumentation().let {
            it.uiAutomation.grantRuntimePermission(it.targetContext.packageName, "android.permission.POST_NOTIFICATIONS")
        }
        FakeServerSession.signInAndSync()
        scenario = ActivityScenario.launch(MainActivity::class.java)
        compose.waitUntil(WAIT_MS) { compose.onAllNodesWithText("Albums").fetchSemanticsNodes().isNotEmpty() }
    }

    @After
    fun tearDown() {
        scenario?.close()
        if (FakeServerSession.serverUrl != null) {
            core.library.queueClear()
            FakeServerSession.forget()
        }
    }

    private fun waitUntil(condition: () -> Boolean) = compose.waitUntil(WAIT_MS, condition)

    private fun openSheet() {
        compose.onNodeWithTag(PILL_TAG).performTouchInput { click(percentOffset(0.35f, 0.5f)) }
        waitUntil { compose.onAllNodes(hasTestTag(PlayerTags.Screen)).fetchSemanticsNodes().isNotEmpty() }
        waitUntil { compose.onAllNodes(hasContentDescription("More options")).fetchSemanticsNodes().isNotEmpty() }
        compose.onAllNodesWithContentDescription("More options")[0].performClick()
        waitUntil { compose.onAllNodesWithText("Shuffle").fetchSemanticsNodes().isNotEmpty() }
    }

    @Test
    fun theSwitchShufflesTheUpNextListAndTheNextSongAndTheOffPositionRestoresTheOrder() {
        val ids = runBlocking { core.library.songs(ListFilter(), 0, SONGS).rows.map { it.id } }
        core.library.playSongs(ids, 0u)
        waitUntil { core.queue.value.size == SONGS && core.player.value?.playing == true && core.upNext.value.size == SONGS - 1 }
        val listOrder = core.upNext.value
        assertEquals(core.queue.value.drop(1).map { it.entryId }, listOrder)

        openSheet()
        compose.onAllNodesWithText("Shuffle")[0].performClick()
        waitUntil { core.player.value?.shuffle == true && core.upNext.value != listOrder }
        val shuffled = core.upNext.value
        assertEquals(listOrder.sorted(), shuffled.sorted())
        assertNotEquals(listOrder, shuffled)

        core.library.next()
        waitUntil { core.player.value?.currentEntryId == shuffled.first() }
        assertEquals(shuffled.drop(1), core.upNext.value)

        compose.onAllNodesWithText("Shuffle")[0].performClick()
        waitUntil { core.player.value?.shuffle == false }
        val after = core.queue.value.map { it.entryId }
        val currentRow = after.indexOf(core.player.value?.currentEntryId)
        waitUntil { core.upNext.value == after.drop(currentRow + 1) }
    }

    @Test
    fun theShuffleButtonOfAnAlbumTurnsTheShuffleOnAndPlaysOneSong() {
        compose.onAllNodesWithText("Albums")[0].performClick()
        compose.waitUntil(WAIT_MS) { compose.onAllNodesWithText("Album 0000-0").fetchSemanticsNodes().isNotEmpty() }
        compose.onAllNodesWithText("Album 0000-0")[0].performClick()
        compose.waitUntil(WAIT_MS) { compose.onAllNodes(hasContentDescription("Shuffle")).fetchSemanticsNodes().isNotEmpty() }
        compose.onAllNodesWithContentDescription("Shuffle")[0].performClick()
        waitUntil { core.player.value?.shuffle == true && core.player.value?.playing == true && core.queue.value.size == ALBUM_SONGS }
        val entries = core.queue.value.map { it.entryId }
        val current = core.player.value?.currentEntryId
        assertTrue(current in entries)
        assertEquals(entries.filter { it != current }.sorted(), core.upNext.value.sorted())
    }

    private companion object {
        const val ALBUM_SONGS = 3
        const val SONGS = 12
        const val WAIT_MS = 60_000L
    }
}
