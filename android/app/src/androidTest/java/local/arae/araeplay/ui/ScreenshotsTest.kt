// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay.ui

import androidx.compose.ui.test.click
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTouchInput
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import kotlinx.coroutines.runBlocking
import local.arae.araeplay.AraeplayApplication
import local.arae.araeplay.MainActivity
import local.arae.araeplay.data.ColorSourceKind
import local.arae.araeplay.ui.theme.ThemeMode
import local.arae.araeplay.data.FakeServerSession
import local.arae.araeplay.ui.player.PILL_TAG
import local.arae.araeplay.ui.player.PlayerTags
import org.junit.After
import org.junit.Assume.assumeNotNull
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Takes the screenshots of the player screens in the light and the dark mode (MOBILE_TESTING.md, "Screenshots").
 * The test runs only with `-e screenshots true`, and it needs the fake server as the other tests do.
 * The pictures go to the folder `screenshots` in the external files of the app. Pull them with `adb pull`.
 */
@RunWith(AndroidJUnit4::class)
class ScreenshotsTest {
    @get:Rule
    val compose = createEmptyComposeRule()

    private var scenario: ActivityScenario<MainActivity>? = null
    private val core get() = FakeServerSession.core

    @Before
    fun setUp() {
        assumeNotNull(FakeServerSession.serverUrl)
        assumeTrue(InstrumentationRegistry.getArguments().getString("screenshots") == "true")
        // The question for the notification permission comes before the first playback and would stop the test.
        androidx.test.platform.app.InstrumentationRegistry.getInstrumentation().let {
            it.uiAutomation.grantRuntimePermission(it.targetContext.packageName, "android.permission.POST_NOTIFICATIONS")
        }
        FakeServerSession.signInAndSync()
    }

    @After
    fun tearDown() {
        scenario?.close()
        if (FakeServerSession.serverUrl != null) {
            core.library.queueClear()
            FakeServerSession.resetSettings()
            FakeServerSession.forget()
        }
    }

    @Test
    fun light() = shoot("light")

    @Test
    fun dark() = shoot("dark")

    @Test
    fun settingsLight() = shootSettings("light")

    @Test
    fun settingsDark() = shootSettings("dark")

    private fun setTheme(mode: String) {
        val themeMode = if (mode == "dark") ThemeMode.Dark else ThemeMode.Light
        runBlocking { app.settings.update { it.copy(themeMode = themeMode, colorSource = ColorSourceKind.Seed) }.join() }
    }

    private val app get() = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as AraeplayApplication

    private fun folder() =
        File(InstrumentationRegistry.getInstrumentation().targetContext.getExternalFilesDir(null), "screenshots").apply { mkdirs() }

    private fun click(text: String) {
        compose.waitUntil(WAIT_MS) { shown(text) }
        compose.onAllNodesWithText(text)[0].performClick()
    }

    /** The root list and each page of Settings. The pages that the design draws are Appearance, Bottom bar, and Home grid. */
    private fun shootSettings(mode: String) {
        val folder = folder()
        setTheme(mode)
        scenario = ActivityScenario.launch(MainActivity::class.java)
        compose.waitUntil(WAIT_MS) { shown("Albums") }
        compose.onAllNodesWithContentDescription("Settings")[0].performClick()
        compose.waitUntil(WAIT_MS) { shown("Home grid") }
        compose.waitForIdle()
        shot(folder, "$mode-settings-root")
        for ((card, name) in listOf(
            "Appearance" to "appearance", "Now playing" to "now-playing", "Bottom bar" to "bottom-bar", "Home grid" to "home-grid",
            "Playback" to "playback", "Data and storage" to "data", "Server" to "server", "About" to "about",
        )) {
            click(card)
            compose.waitUntil(WAIT_MS) { described("Back") }
            compose.waitForIdle()
            shot(folder, "$mode-settings-$name")
            compose.onAllNodesWithContentDescription("Back")[0].performClick()
            compose.waitUntil(WAIT_MS) { shown("Home grid") }
        }
    }

    private fun shoot(mode: String) {
        val folder = folder()
        setTheme(mode)
        scenario = ActivityScenario.launch(MainActivity::class.java)
        compose.waitUntil(WAIT_MS) { shown("Albums") }
        // Twelve songs of the first artist: the queue has rows to show.
        val ids = (0 until 4).flatMap { album -> (0 until 3).map { song -> "s0-$album-$song" } }
        core.library.playSongs(ids, 3u)
        compose.waitUntil(WAIT_MS) { described("Pause") }
        compose.waitUntil(WAIT_MS) { (core.player.value?.positionMs ?: 0L) > POSITION_MS }
        core.library.seek(14_000)
        shot(folder, "$mode-pill")

        compose.onNodeWithTag(PILL_TAG).performTouchInput { click(percentOffset(0.35f, 0.5f)) }
        compose.waitUntil(WAIT_MS) { tagged(PlayerTags.Screen) }
        compose.waitForIdle()
        shot(folder, "$mode-player")

        compose.onAllNodes(hasText(" of 12", substring = true))[0].performClick()
        compose.waitUntil(WAIT_MS) { tagged(PlayerTags.Queue) }
        compose.waitForIdle()
        shot(folder, "$mode-player-queue")

        compose.onAllNodes(hasText(" of 12", substring = true))[0].performClick()
        compose.waitForIdle()
        compose.onAllNodesWithContentDescription("More options")[0].performClick()
        compose.waitUntil(WAIT_MS) { shown("Rating") }
        compose.waitForIdle()
        shot(folder, "$mode-overflow")
        instrumentation().uiAutomation.performGlobalAction(android.accessibilityservice.AccessibilityService.GLOBAL_ACTION_BACK)
        compose.waitUntil(WAIT_MS) { !shown("Rating") }
        compose.onAllNodesWithContentDescription("Close the player")[0].performClick()
        compose.waitUntil(WAIT_MS) { !tagged(PlayerTags.Screen) }

        compose.onAllNodesWithContentDescription("Queue")[0].performClick()
        compose.waitUntil(WAIT_MS) { shown("Up next") }
        compose.waitForIdle()
        shot(folder, "$mode-queue")
    }

    private fun instrumentation() = InstrumentationRegistry.getInstrumentation()

    private fun shown(text: String) = compose.onAllNodesWithText(text).fetchSemanticsNodes().isNotEmpty()

    private fun described(description: String) =
        compose.onAllNodes(hasContentDescription(description)).fetchSemanticsNodes().isNotEmpty()

    private fun tagged(tag: String) =
        compose.onAllNodes(androidx.compose.ui.test.hasTestTag(tag)).fetchSemanticsNodes().isNotEmpty()

    private fun shot(folder: File, name: String) {
        Thread.sleep(SETTLE_MS)
        val bitmap = instrumentation().uiAutomation.takeScreenshot()
        File(folder, "$name.png").outputStream().use { bitmap.compress(android.graphics.Bitmap.CompressFormat.PNG, 100, it) }
    }

    private companion object {
        const val WAIT_MS = 60_000L
        const val POSITION_MS = 1_500L
        const val SETTLE_MS = 700L
    }
}
