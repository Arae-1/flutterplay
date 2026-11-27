// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui

import androidx.compose.ui.test.click
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeLeft
import androidx.compose.ui.test.percentOffset
import kotlinx.coroutines.flow.first
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import kotlinx.coroutines.runBlocking
import local.arae.flutterplay.FlutterplayApplication
import local.arae.flutterplay.MainActivity
import local.arae.flutterplay.data.ColorSourceKind
import local.arae.flutterplay.ui.theme.ThemeMode
import local.arae.flutterplay.data.FakeServerSession
import local.arae.flutterplay.ui.player.PILL_TAG
import local.arae.flutterplay.ui.player.PlayerTags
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

    @Test
    fun screensLight() = shootScreens("light")

    @Test
    fun screensDark() = shootScreens("dark")

    @Test
    fun fastScrollLight() = shootFastScroll("light")

    @Test
    fun fastScrollDark() = shootFastScroll("dark")

    @Test
    fun popupsLight() = shootPopups("light")

    @Test
    fun popupsDark() = shootPopups("dark")

    @Test
    fun signInLight() = shootSignIn("light")

    @Test
    fun signInDark() = shootSignIn("dark")

    /** Home and the player in the dark mode with the other colour sources and with the pure black background. */
    @Test
    fun schemesDark() {
        val folder = folder()
        val ids = (0 until 4).flatMap { album -> (0 until 3).map { song -> "s0-$album-$song" } }
        for ((name, source, pureBlack) in listOf(
            Triple("wallpaper", ColorSourceKind.Wallpaper, false),
            Triple("album-art", ColorSourceKind.AlbumArt, false),
            Triple("pure-black", ColorSourceKind.Seed, true),
        )) {
            runBlocking {
                app.settings.update { it.copy(themeMode = ThemeMode.Dark, colorSource = source, pureBlack = pureBlack) }.join()
            }
            scenario = ActivityScenario.launch(MainActivity::class.java)
            compose.waitUntil(WAIT_MS) { shown("Albums") }
            core.library.playSongs(ids, 3u)
            compose.waitUntil(WAIT_MS) { described("Pause") }
            // The colours of the album art need the cover of the song.
            Thread.sleep(2_000)
            shot(folder, "dark-home-$name")
            compose.onNodeWithTag(PILL_TAG).performTouchInput { click(percentOffset(0.35f, 0.5f)) }
            compose.waitUntil(WAIT_MS) { tagged(PlayerTags.Screen) }
            compose.waitForIdle()
            shot(folder, "dark-player-$name")
            scenario?.close()
            core.library.queueClear()
        }
    }

    /** The menus, the sheet, and the dialog: the More menu, a song menu, the sort menu, the speed and sleep menus, the overflow sheet, and the new playlist dialog. */
    private fun shootPopups(mode: String) {
        val folder = folder()
        setTheme(mode)
        scenario = ActivityScenario.launch(MainActivity::class.java)
        compose.waitUntil(WAIT_MS) { shown("Albums") }
        val ids = (0 until 4).flatMap { album -> (0 until 3).map { song -> "s0-$album-$song" } }
        core.library.playSongs(ids, 3u)
        compose.waitUntil(WAIT_MS) { described("Pause") }
        compose.onAllNodesWithContentDescription("More")[0].performClick()
        compose.waitUntil(WAIT_MS) { shown("Playlists") }
        shot(folder, "$mode-popup-more")
        closePopup()

        click("Artists")
        compose.waitUntil(WAIT_MS) { shown("100 artists") }
        compose.onAllNodesWithContentDescription("Sort")[0].performClick()
        compose.waitUntil(WAIT_MS) { shown("Name") }
        shot(folder, "$mode-popup-sort")
        closePopup()
        compose.onAllNodesWithContentDescription("Back")[0].performClick()
        compose.waitUntil(WAIT_MS) { shown("Albums") }
        click("Albums")
        compose.waitUntil(WAIT_MS) { shown("1000 albums") }
        click("Album 0000-0")
        compose.waitUntil(WAIT_MS) { shown("Song 0000-0-00") }
        compose.onAllNodesWithContentDescription("More options")[1].performClick()
        compose.waitUntil(WAIT_MS) { shown("Play next") }
        shot(folder, "$mode-popup-song")
        closePopup()
        compose.onAllNodesWithContentDescription("Play options")[0].performClick()
        compose.waitUntil(WAIT_MS) { shown("Add to queue") }
        shot(folder, "$mode-popup-split")
        closePopup()

        compose.onNodeWithTag(PILL_TAG).performTouchInput { click(percentOffset(0.35f, 0.5f)) }
        compose.waitUntil(WAIT_MS) { tagged(PlayerTags.Screen) }
        compose.onAllNodes(hasText("x", substring = true) and hasText("1.0", substring = true))[0].performClick()
        compose.waitUntil(WAIT_MS) { shown("2.0x") }
        shot(folder, "$mode-popup-speed")
        closePopup()
        // The chip of the sleep timer lies behind the right edge of the row.
        compose.onAllNodesWithText("Phone")[0].performTouchInput { swipeLeft() }
        compose.waitForIdle()
        compose.onAllNodesWithText("Sleep off")[0].performClick()
        compose.waitUntil(WAIT_MS) { shown("End of song") }
        shot(folder, "$mode-popup-sleep")
        closePopup()
        compose.onAllNodesWithContentDescription("More options")[0].performClick()
        compose.waitUntil(WAIT_MS) { shown("Rating") }
        compose.waitForIdle()
        shot(folder, "$mode-popup-sheet")
        compose.onAllNodesWithText("Add to playlist")[0].performClick()
        compose.waitUntil(WAIT_MS) { shown("New playlist") }
        compose.waitForIdle()
        shot(folder, "$mode-popup-picker")
        click("New playlist")
        compose.waitUntil(WAIT_MS) { shown("Create") }
        shot(folder, "$mode-popup-dialog")
    }

    private fun closePopup() {
        instrumentation().uiAutomation.performGlobalAction(android.accessibilityservice.AccessibilityService.GLOBAL_ACTION_BACK)
        Thread.sleep(SETTLE_MS)
        compose.waitForIdle()
    }

    private fun shootSignIn(mode: String) {
        val folder = folder()
        setTheme(mode)
        runBlocking {
            core.forgetServer()
            kotlinx.coroutines.withTimeout(WAIT_MS) { core.session.first { it?.phase == local.arae.flutterplay.core.PhaseView.NO_SERVER } }
        }
        scenario = ActivityScenario.launch(MainActivity::class.java)
        compose.waitUntil(WAIT_MS) { shown("Sign in") }
        compose.waitForIdle()
        shot(folder, "$mode-sign-in")
    }

    /** Home, Library, the lists, an album, and Search. */
    private fun shootScreens(mode: String) {
        val folder = folder()
        setTheme(mode)
        scenario = ActivityScenario.launch(MainActivity::class.java)
        compose.waitUntil(WAIT_MS) { shown("Albums") }
        compose.waitForIdle()
        shot(folder, "$mode-home")
        compose.onAllNodesWithContentDescription("Library")[0].performClick()
        compose.waitUntil(WAIT_MS) { shown("Genres") }
        compose.waitForIdle()
        shot(folder, "$mode-library")
        click("Artists")
        compose.waitUntil(WAIT_MS) { shown("100 artists") }
        compose.waitForIdle()
        shot(folder, "$mode-artists")
        compose.onAllNodesWithContentDescription("Back")[0].performClick()
        compose.waitUntil(WAIT_MS) { shown("Genres") }
        click("Albums")
        compose.waitUntil(WAIT_MS) { shown("1000 albums") }
        compose.waitForIdle()
        shot(folder, "$mode-albums")
        click("Album 0000-0")
        compose.waitUntil(WAIT_MS) { shown("Song 0000-0-00") }
        compose.waitForIdle()
        shot(folder, "$mode-album")
        compose.onAllNodesWithContentDescription("Search")[0].performClick()
        compose.waitUntil(WAIT_MS) { compose.onAllNodes(androidx.compose.ui.test.hasSetTextAction()).fetchSemanticsNodes().isNotEmpty() }
        compose.waitForIdle()
        shot(folder, "$mode-search")
        compose.onAllNodes(androidx.compose.ui.test.hasSetTextAction())[0].performTextInput("Album 0001")
        compose.waitUntil(WAIT_MS) { shown("Album 0001-0") }
        compose.waitForIdle()
        shot(folder, "$mode-search-results")
    }

    /** The Artists list with the thumb, and the Songs list while the thumb is dragged (the bubble, and a placeholder when it shows). */
    private fun shootFastScroll(mode: String) {
        val folder = folder()
        setTheme(mode)
        scenario = ActivityScenario.launch(MainActivity::class.java)
        compose.waitUntil(WAIT_MS) { shown("Albums") }
        val driver = FastScrollDriver(compose)
        click("Artists")
        compose.waitUntil(WAIT_MS) { shown("100 artists") }
        driver.showThumb()
        shot(folder, "$mode-fast-scroll-artists")
        compose.onAllNodesWithContentDescription("Back")[0].performClick()
        compose.waitUntil(WAIT_MS) { shown("Songs") }
        click("Songs")
        compose.waitUntil(WAIT_MS) { shown("3000 songs") }
        driver.showThumb()
        driver.grab()
        driver.dragTo(0.55f)
        // The page of the new place may not be loaded yet: take the picture at once, without the pause of `shot`.
        if (driver.placeholderShown()) {
            val bitmap = instrumentation().uiAutomation.takeScreenshot()
            File(folder, "$mode-fast-scroll-placeholders.png").outputStream().use { bitmap.compress(android.graphics.Bitmap.CompressFormat.PNG, 100, it) }
        }
        compose.waitUntil(WAIT_MS) { !driver.placeholderShown() }
        shot(folder, "$mode-fast-scroll-bubble")
        driver.release()
    }

    private fun setTheme(mode: String) {
        val themeMode = if (mode == "dark") ThemeMode.Dark else ThemeMode.Light
        runBlocking { app.settings.update { it.copy(themeMode = themeMode, colorSource = ColorSourceKind.Seed) }.join() }
    }

    private val app get() = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as FlutterplayApplication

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
