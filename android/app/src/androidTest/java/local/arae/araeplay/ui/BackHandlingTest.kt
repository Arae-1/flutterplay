// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay.ui

import android.accessibilityservice.AccessibilityService
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.click
import androidx.compose.ui.test.percentOffset
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import local.arae.araeplay.MainActivity
import local.arae.araeplay.data.FakeServerSession
import local.arae.araeplay.ui.player.PILL_TAG
import local.arae.araeplay.ui.player.PlayerTags
import org.junit.After
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeNotNull
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The system back gesture (ANDROID_DESIGN.md, section 5; ANDROID_ARCHITECTURE.md, section 9). The player is a layer over the screens, so a back
 * closes the layer and leaves the screen below. The expanded queue closes first. The tests press back with the accessibility action of the
 * system (the same path as the gesture). They need the server of the playback tests (MOBILE_TESTING.md).
 */
@RunWith(AndroidJUnit4::class)
class BackHandlingTest {
    @get:Rule
    val compose = createEmptyComposeRule()

    private var scenario: ActivityScenario<MainActivity>? = null

    @Before
    fun setUp() {
        assumeNotNull(FakeServerSession.serverUrl)
        InstrumentationRegistry.getInstrumentation().let {
            it.uiAutomation.grantRuntimePermission(it.targetContext.packageName, "android.permission.POST_NOTIFICATIONS")
        }
        FakeServerSession.control("""{"starredIds":[]}""")
        FakeServerSession.signInAndSync()
        scenario = ActivityScenario.launch(MainActivity::class.java)
        waitForText("Albums")
    }

    @After
    fun tearDown() {
        scenario?.close()
        if (FakeServerSession.serverUrl != null) {
            FakeServerSession.core.library.queueClear()
            FakeServerSession.resetSettings()
            FakeServerSession.forget()
        }
    }

    private fun shown(text: String) = compose.onAllNodesWithText(text).fetchSemanticsNodes().isNotEmpty()

    private fun waitForText(text: String) = compose.waitUntil(WAIT_MS) { shown(text) }

    private fun waitForGone(text: String) = compose.waitUntil(WAIT_MS) { !shown(text) }

    private fun tagged(tag: String) = compose.onAllNodes(hasTestTag(tag)).fetchSemanticsNodes().isNotEmpty()

    private fun click(text: String) {
        waitForText(text)
        compose.onAllNodesWithText(text)[0].performClick()
    }

    private fun back() {
        InstrumentationRegistry.getInstrumentation().uiAutomation.performGlobalAction(AccessibilityService.GLOBAL_ACTION_BACK)
        compose.waitForIdle()
    }

    private fun openPlayerOnAlbum() {
        click("Albums")
        click("Album 0000-0")
        waitForText("Song 0000-0-00")
        click("Play")
        compose.waitUntil(WAIT_MS) { compose.onAllNodes(hasContentDescription("Pause")).fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithTag(PILL_TAG).performTouchInput { click(percentOffset(0.35f, 0.5f)) }
        compose.waitUntil(WAIT_MS) { tagged(PlayerTags.Screen) }
    }

    @Test
    fun backClosesThePlayerAndKeepsTheAlbum() {
        openPlayerOnAlbum()
        back()
        compose.waitUntil(WAIT_MS) { !tagged(PlayerTags.Screen) }
        assertTrue("The album shall stay", shown("Song 0000-0-01"))
    }

    @Test
    fun backCollapsesTheQueueFirst() {
        openPlayerOnAlbum()
        compose.onAllNodes(hasText(" of 3", substring = true))[0].performClick()
        compose.waitUntil(WAIT_MS) { tagged(PlayerTags.Queue) }
        back()
        compose.waitUntil(WAIT_MS) { !tagged(PlayerTags.Queue) }
        assertTrue("The player shall stay open", tagged(PlayerTags.Screen))
        back()
        compose.waitUntil(WAIT_MS) { !tagged(PlayerTags.Screen) }
    }

    @Test
    fun backClosesTheSheetAndKeepsThePlayer() {
        openPlayerOnAlbum()
        compose.onAllNodesWithContentDescription("More options")[0].performClick()
        waitForText("Rating")
        back()
        waitForGone("Rating")
        assertTrue("The player shall stay open", tagged(PlayerTags.Screen))
    }

    @Test
    fun backLeavesTheSettingsPagesOneByOne() {
        compose.onAllNodesWithContentDescription("Settings")[0].performClick()
        waitForText("Home grid")
        click("Appearance")
        waitForText("Colour source")
        back()
        waitForText("Home grid")
        assertTrue("The root list of Settings shall show", shown("Data and storage"))
        back()
        waitForText("Albums")
    }

    @Test
    fun backFromATabShowsHome() {
        compose.onAllNodesWithContentDescription("Queue")[0].performClick()
        waitForText("Queue")
        back()
        waitForText("Albums")
        assertTrue("Home shall show its tiles", shown("Artists"))
    }

    private companion object {
        const val WAIT_MS = 60_000L
    }
}
