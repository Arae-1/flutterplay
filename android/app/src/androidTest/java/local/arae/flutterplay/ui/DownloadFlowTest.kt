// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui

import android.app.NotificationManager
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasStateDescription
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.performClick
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import local.arae.flutterplay.FlutterplayApplication
import local.arae.flutterplay.MainActivity
import local.arae.flutterplay.core.ListFilter
import local.arae.flutterplay.core.PinKindView
import local.arae.flutterplay.core.StopReasonView
import local.arae.flutterplay.data.FakeServerSession
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeNotNull
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The first download that works from end to end (OFFLINE_DESIGN.md, milestone O4). One process cannot lose its server, so the test has two phases
 * that `tools/mobile/check-offline-download.sh` runs one after the other. The script stops the fake server between them:
 *
 * - `-e phase pin`: the user opens an album and taps "Available offline". The downloads wait on a metered network (the rule "Download only on Wi-Fi";
 *   the emulator has a mobile network), until the test turns the rule off. The notification of the download job shows the progress,
 *   the toggle shows the state, and all files come to the device. The test does not sign out at the end.
 * - `-e phase play` (a new process, no server): the core plays a song of the album from the file.
 *
 * The test needs the permission `POST_NOTIFICATIONS`. It is skipped without the argument `phase`.
 */
@RunWith(AndroidJUnit4::class)
class DownloadFlowTest {
    @get:Rule
    val compose = createEmptyComposeRule()

    private val phase get() = InstrumentationRegistry.getArguments().getString("phase")
    private val core get() = FakeServerSession.core
    private val context get() = InstrumentationRegistry.getInstrumentation().targetContext

    private fun shown(text: String) = compose.onAllNodesWithText(text).fetchSemanticsNodes().isNotEmpty()

    private fun waitForText(text: String) = compose.waitUntil(WAIT_MS) { shown(text) }

    private fun click(text: String) {
        waitForText(text)
        compose.onAllNodesWithText(text)[0].performClick()
    }

    /** The titles of the notifications of the app that show now. */
    private fun notificationTitles(): List<String> =
        context.getSystemService(NotificationManager::class.java).activeNotifications
            .mapNotNull { it.notification.extras.getCharSequence("android.title")?.toString() }

    @Test
    fun pin() {
        assumeNotNull(FakeServerSession.serverUrl)
        assumeTrue(phase == "pin")
        FakeServerSession.signInAndSync()
        // Each file takes a moment, so the job and its notification are there to see.
        FakeServerSession.control("""{"latencyMs":1500}""")
        val scenario = ActivityScenario.launch(MainActivity::class.java)
        try {
            waitForText("Albums")
            compose.onAllNodesWithContentDescription("Library")[0].performClick()
            click("Albums")
            click("Album 0000-0")
            waitForText("Song 0000-0-00")
            compose.onAllNodes(hasContentDescription("Available offline"))[0].performClick()

            // The emulator has a mobile network that costs data. The rule "Download only on Wi-Fi" is on by default, so the downloads wait.
            val app = context.applicationContext as FlutterplayApplication
            assumeTrue(app.networkMeter.metered.value)
            compose.waitUntil(WAIT_MS) { core.downloads.value?.stopReason == StopReasonView.METERED }
            assertTrue(notificationTitles().none { it.startsWith("Downloading ") })
            runBlocking { app.settings.update { it.copy(downloadWifiOnly = false) }.join() }

            // The notification of the job shows "Downloading 1 of 3" or a later count, with the action "Pause".
            compose.waitUntil(WAIT_MS) { notificationTitles().any { it.startsWith("Downloading ") } }
            val manager = context.getSystemService(NotificationManager::class.java)
            val notification = manager.activeNotifications.first { it.notification.extras.getCharSequence("android.title").toString().startsWith("Downloading ") }
            assertEquals("Pause", notification.notification.actions.single().title.toString())
            FakeServerSession.control("""{"latencyMs":0}""")

            // The toggle ends in the state "ready", and the notification goes with the job.
            compose.waitUntil(WAIT_MS) { compose.onAllNodes(hasStateDescription("Available offline")).fetchSemanticsNodes().isNotEmpty() }
            compose.waitUntil(WAIT_MS) { notificationTitles().none { it.startsWith("Downloading ") } }
            val pin = core.pins.value.single()
            assertEquals(PinKindView.ALBUM, pin.kind)
            assertEquals(pin.songCount, pin.playableCount)
            assertTrue(pin.songCount > 0)
        } finally {
            FakeServerSession.control("""{"latencyMs":0}""")
            scenario.close()
        }
    }

    @Test
    fun play() = runBlocking {
        assumeNotNull(FakeServerSession.serverUrl)
        assumeTrue(phase == "play")
        try {
            // The server is gone. The core opens the saved profile and its library cache.
            withTimeout(TIMEOUT_MS) { while (core.pins.value.isEmpty()) delay(POLL_MS) }
            val pin = core.pins.value.single()
            assertEquals(pin.songCount, pin.playableCount)
            val songs = core.library.songs(ListFilter(albumId = pin.id, playableOnly = true), 0, 50).rows
            assertEquals(pin.songCount, songs.size)
            core.library.playSongs(listOf(songs.first().id), 0u)
            // The position moves while the song plays from the file.
            withTimeout(TIMEOUT_MS) { while ((core.player.value?.positionMs ?: 0L) < PLAYED_MS) delay(POLL_MS) }
            assertTrue(core.player.value?.playing == true)
        } finally {
            FakeServerSession.forget()
        }
    }

    private companion object {
        const val WAIT_MS = 120_000L
        const val TIMEOUT_MS = 120_000L
        const val POLL_MS = 250L
        const val PLAYED_MS = 2_000L
    }
}
