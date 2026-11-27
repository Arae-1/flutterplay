// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui

import android.view.accessibility.AccessibilityNodeInfo
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.performClick
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import local.arae.flutterplay.MainActivity
import local.arae.flutterplay.data.FakeServerSession
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeNotNull
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The question for the permission to show notifications comes before the first playback, and the playback starts after the answer,
 * also after a refusal. The tests press the buttons of the system dialog through the accessibility service of the instrumentation.
 * Run with the server of `PlaybackTest` (MOBILE_TESTING.md). The permission is revoked at the start of each test (this kills the app,
 * so the tests run `pm revoke` first through `adb`: `-e permission revoked` tells the test that the script did it).
 */
@RunWith(AndroidJUnit4::class)
class NotificationPermissionTest {
    @get:Rule
    val compose = createEmptyComposeRule()

    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val packageName = instrumentation.targetContext.packageName
    private val core get() = FakeServerSession.core
    private var scenario: ActivityScenario<MainActivity>? = null

    @Before
    fun setUp() {
        assumeNotNull(FakeServerSession.serverUrl)
        assumeNotNull(InstrumentationRegistry.getArguments().getString("permission"))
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

    private fun press(text: String) {
        compose.waitUntil(WAIT_MS) { compose.onAllNodesWithText(text).fetchSemanticsNodes().isNotEmpty() }
        compose.onAllNodesWithText(text)[0].performClick()
    }

    /** Find the button of the system dialog by its text and click it. The text of "Allow" is part of the text of "Don't allow". */
    private fun pressDialogButton(allow: Boolean) {
        val end = System.currentTimeMillis() + WAIT_MS
        while (System.currentTimeMillis() < end) {
            val button = instrumentation.uiAutomation.rootInActiveWindow?.findAccessibilityNodeInfosByText("allow")
                ?.firstOrNull { it.isClickable && it.packageName != packageName && it.text?.startsWith("Allow") == allow }
            if (button != null) {
                button.performAction(AccessibilityNodeInfo.ACTION_CLICK)
                return
            }
            Thread.sleep(POLL_MS)
        }
        error("The system dialog has no button (allow: $allow).")
    }

    private fun playFirstAlbum() {
        press("Albums")
        press("Album 0000-0")
        compose.waitUntil(WAIT_MS) { compose.onAllNodesWithText("Song 0000-0-00").fetchSemanticsNodes().isNotEmpty() }
        press("Play")
    }

    private fun waitUntil(condition: () -> Boolean) = compose.waitUntil(WAIT_MS, condition)

    @Test
    fun theQuestionComesBeforeThePlaybackAndAllowStartsIt() {
        playFirstAlbum()
        // Nothing plays while the dialog waits for the answer.
        assertTrue(core.player.value?.playing != true)
        pressDialogButton(allow = true)
        waitUntil { core.player.value?.playing == true }
        assertEquals(3, core.queue.value.size)
    }

    @Test
    fun theRefusalStartsThePlaybackToo() {
        playFirstAlbum()
        assertTrue(core.player.value?.playing != true)
        pressDialogButton(allow = false)
        waitUntil { core.player.value?.playing == true }
        assertEquals(3, core.queue.value.size)
    }

    private companion object {
        const val WAIT_MS = 60_000L
        const val POLL_MS = 200L
    }
}
