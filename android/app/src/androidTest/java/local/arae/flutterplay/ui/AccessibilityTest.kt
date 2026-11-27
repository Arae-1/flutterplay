// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui

import android.accessibilityservice.AccessibilityService
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assertContentDescriptionEquals
import androidx.compose.ui.test.assertHeightIsAtLeast
import androidx.compose.ui.test.assertWidthIsAtLeast
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeDown
import androidx.compose.ui.test.click
import androidx.compose.ui.test.percentOffset
import androidx.compose.ui.unit.dp
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.google.android.apps.common.testing.accessibility.framework.integrations.espresso.AccessibilityValidator
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import local.arae.flutterplay.MainActivity
import local.arae.flutterplay.core.PhaseView
import local.arae.flutterplay.core.ListFilter
import local.arae.flutterplay.core.PinKindView
import local.arae.flutterplay.core.RepeatView
import local.arae.flutterplay.data.FakeServerSession
import local.arae.flutterplay.data.PlayModeSettings
import local.arae.flutterplay.data.ShuffleStyle
import local.arae.flutterplay.ui.player.PlayModeTags
import androidx.compose.ui.test.performScrollTo
import local.arae.flutterplay.ui.common.OfflineBarTags
import local.arae.flutterplay.ui.common.FastScrollBubbleTag
import local.arae.flutterplay.ui.common.FastScrollThumbTag
import local.arae.flutterplay.ui.player.PILL_TAG
import local.arae.flutterplay.ui.player.LyricsTags
import local.arae.flutterplay.ui.player.PlayerTags
import org.junit.After
import org.junit.Assert.fail
import org.junit.Assume.assumeNotNull
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The accessibility check of every screen (ANDROID_DESIGN.md, section 10). Each screen goes through two checks:
 *
 * - The Accessibility Test Framework (the checks of Accessibility Scanner: labels, touch target size, duplicate bounds, contrast, and others),
 *   run on the root view with `AccessibilityValidator`.
 * - The semantics of Compose: each node that has an action shall have a text or a description, and its touch bounds shall be 48 dp
 *   at least in both directions.
 *
 * The test collects the problems of all screens and fails once at the end, with the list. It needs the fake server of the library tests
 * (MOBILE_TESTING.md). It is skipped without `-e serverUrl`.
 */
@RunWith(AndroidJUnit4::class)
class AccessibilityTest {
    @get:Rule
    val compose = createEmptyComposeRule()

    private var scenario: ActivityScenario<MainActivity>? = null
    private val problems = mutableListOf<String>()
    private val density get() = compose.density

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
            FakeServerSession.control("""{"recentAlbumIds":[],"frequentAlbumIds":[],"starredIds":[]}""")
            FakeServerSession.core.library.queueClear()
            FakeServerSession.resetSettings()
            FakeServerSession.forget()
        }
    }

    @Test
    fun theSignInScreenPasses() {
        runBlocking {
            val core = FakeServerSession.core
            core.forgetServer()
            withTimeout(WAIT_MS) { core.session.first { it?.phase == PhaseView.NO_SERVER } }
        }
        scenario = ActivityScenario.launch(MainActivity::class.java)
        waitForText("Sign in")
        check("sign-in")
        // The address of a plain HTTP server shows the warning card with its check box.
        compose.onAllNodes(hasSetTextAction())[0].performTextInput("http://example.invalid")
        waitForText("Connect anyway")
        // The keyboard covers the card. Back closes the keyboard.
        InstrumentationRegistry.getInstrumentation().uiAutomation.performGlobalAction(AccessibilityService.GLOBAL_ACTION_BACK)
        compose.waitForIdle()
        check("sign-in-plain-http")
        report()
    }

    @Test
    fun theScreensOfTheAppPass() {
        FakeServerSession.signInAndSync(SERVER_STATE)
        FakeServerSession.setLyrics("s0-0-0", synced = true, lines = (0..40).map { it * 3_000L to "Lyric line $it" })
        scenario = ActivityScenario.launch(MainActivity::class.java)
        waitForText("Albums")
        check("home")

        compose.onAllNodesWithContentDescription("Library")[0].performClick()
        waitForText("Genres")
        check("library")

        click("Albums")
        waitForText("1000 albums")
        check("albums")
        click("Album 0000-0")
        waitForText("Song 0000-0-00")
        check("album")

        // Start the music: the pill shows.
        click("Play")
        waitForDescription("Pause")
        check("album-with-pill")

        // Back from the player closes the layer only. The album stays.
        compose.onNodeWithTag(PILL_TAG).performTouchInput { click(percentOffset(0.35f, 0.5f)) }
        compose.waitUntil(WAIT_MS) { tagged(PlayerTags.Screen) }
        compose.waitForIdle()
        check("player")

        // The lyrics view with the button "Follow": a scroll by hand shows the button.
        compose.onAllNodesWithContentDescription("Show lyrics")[0].performClick()
        compose.waitUntil(WAIT_MS) { tagged(LyricsTags.Current) }
        compose.onNodeWithTag(LyricsTags.List).performTouchInput { swipeDown() }
        compose.waitUntil(WAIT_MS) { tagged(LyricsTags.Follow) }
        check("player-lyrics")
        compose.onNodeWithTag(LyricsTags.Follow).performClick()
        compose.onAllNodesWithContentDescription("Show the cover")[0].performClick()
        compose.waitUntil(WAIT_MS) { !tagged(LyricsTags.Panel) }

        compose.onAllNodes(hasText(" of 3", substring = true))[0].performClick()
        compose.waitUntil(WAIT_MS) { tagged(PlayerTags.Queue) }
        compose.waitForIdle()
        check("player-queue")
        compose.onAllNodes(hasText(" of 3", substring = true))[0].performClick()
        compose.waitForIdle()

        compose.onAllNodesWithContentDescription("More options")[0].performClick()
        waitForText("Rating")
        compose.waitForIdle()
        check("player-overflow")
        InstrumentationRegistry.getInstrumentation().uiAutomation
            .performGlobalAction(android.accessibilityservice.AccessibilityService.GLOBAL_ACTION_BACK)
        compose.waitUntil(WAIT_MS) { !shown("Rating") }

        // The play modes: with each mode on, the chips of the player and the rows of the sheet show their states.
        val core = FakeServerSession.core
        core.library.setShuffle(true)
        core.library.setRepeat(RepeatView.ONE)
        core.library.setStopAfterCurrent(true)
        runBlocking {
            FakeServerSession.app.settings.update {
                it.copy(playModes = PlayModeSettings(ShuffleStyle.ByAlbum, repeatCount = 3, autoContinue = true))
            }.join()
        }
        compose.waitUntil(WAIT_MS) { tagged(PlayModeTags.StopChip) && tagged(PlayModeTags.ShuffleChip) && tagged(PlayModeTags.RepeatChip) }
        compose.waitForIdle()
        check("player-mode-chips")
        compose.onAllNodesWithContentDescription("More options")[0].performClick()
        waitForText("Rating")
        compose.onNodeWithTag(PlayModeTags.AutoContinue).performScrollTo()
        compose.waitForIdle()
        check("player-overflow-modes")
        InstrumentationRegistry.getInstrumentation().uiAutomation
            .performGlobalAction(android.accessibilityservice.AccessibilityService.GLOBAL_ACTION_BACK)
        compose.waitUntil(WAIT_MS) { !shown("Rating") }
        compose.onAllNodesWithContentDescription("Close the player")[0].performClick()
        compose.waitUntil(WAIT_MS) { !tagged(PlayerTags.Screen) }

        compose.onAllNodesWithContentDescription("Queue")[0].performClick()
        waitForText("Up next")
        compose.waitForIdle()
        check("queue")
        // The Queue screen with the chips of the modes, and its sheet of the modes.
        compose.waitUntil(WAIT_MS) { tagged(PlayModeTags.StopChip) }
        check("queue-mode-chips")
        compose.onNodeWithTag(PlayModeTags.QueueButton).performClick()
        compose.waitUntil(WAIT_MS) { tagged(PlayModeTags.Sheet) }
        compose.waitForIdle()
        check("queue-modes-sheet")
        InstrumentationRegistry.getInstrumentation().uiAutomation
            .performGlobalAction(android.accessibilityservice.AccessibilityService.GLOBAL_ACTION_BACK)
        compose.waitUntil(WAIT_MS) { !tagged(PlayModeTags.Sheet) }

        compose.onAllNodesWithContentDescription("Search")[0].performClick()
        compose.waitUntil(WAIT_MS) { compose.onAllNodes(hasSetTextAction()).fetchSemanticsNodes().isNotEmpty() }
        compose.onNode(hasSetTextAction()).performTextInput("Album 0001")
        waitForText("Album 0001-0")
        compose.waitForIdle()
        check("search")

        // Settings is a hidden tab. The top row of Home has its button.
        compose.onAllNodesWithContentDescription("Home")[0].performClick()
        waitForText("Albums")
        compose.onAllNodesWithContentDescription("Settings")[0].performClick()
        waitForText("Home grid")
        compose.waitForIdle()
        check("settings-root")
        for (card in listOf("Appearance", "Now playing", "Bottom bar", "Home grid", "Playback", "Downloads", "Data and storage", "Server", "About")) {
            click(card)
            compose.waitUntil(WAIT_MS) { described("Back") }
            compose.waitForIdle()
            check("settings-$card")
            compose.onAllNodesWithContentDescription("Back")[0].performClick()
            waitForText("Home grid")
        }
        report()
    }

    /**
     * The screen "Downloads" with a run held by the network rule, the offline bar, and the two dialogs (OFFLINE_DESIGN.md, sections 4.3 to 4.5).
     * The pin of an album goes first, so the list has a row with the state icon and the progress bar.
     */
    @Test
    fun theOfflineScreensPass() {
        val app = FakeServerSession.app
        val core = FakeServerSession.core
        FakeServerSession.signInAndSync(SERVER_STATE)
        scenario = ActivityScenario.launch(MainActivity::class.java)
        waitForText("Albums")
        runBlocking { app.settings.update { it.copy(downloadWifiOnly = true) }.join() }
        app.networkMeter.forceMetered(true)
        val albumId = runBlocking { core.library.albums(ListFilter(), 0, 1).rows.first().id }
        core.library.pin(PinKindView.ALBUM, albumId)
        app.downloadsRequested.value = true
        waitForText("Waits for Wi-Fi")
        compose.waitForIdle()
        check("downloads")
        compose.onAllNodesWithContentDescription("More options")[0].performClick()
        waitForText("Download all again…")
        compose.waitForIdle()
        check("downloads-menu")
        click("Download all again…")
        waitForText("Download")
        compose.waitForIdle()
        check("redownload-dialog")
        click("Cancel")
        compose.onAllNodesWithContentDescription("Remove from offline")[0].performClick()
        waitForText("Remove “Album 0000-0” from offline? The downloaded files are deleted.")
        compose.waitForIdle()
        check("remove-dialog")
        click("Cancel")
        app.setWorkOffline(true)
        compose.waitUntil(WAIT_MS) { tagged(OfflineBarTags.Bar) }
        compose.waitForIdle()
        check("offline-bar")
        app.setWorkOffline(false)
        app.networkMeter.forceMetered(null)
        report()
    }

    /** The fast scroller: the thumb has a label and a 48 dp touch target while the finger holds it, and the bubble shows. */
    @Test
    fun theFastScrollerPasses() {
        FakeServerSession.signInAndSync(SERVER_STATE)
        scenario = ActivityScenario.launch(MainActivity::class.java)
        waitForText("Albums")
        click("Songs")
        waitForText("3000 songs")
        val driver = FastScrollDriver(compose)
        driver.showThumb()
        driver.grab()
        // A list that is scrolled has rows that the edge cuts, and the check of the touch size refuses them. So check at the start of the list.
        driver.dragBackTo(0f)
        check("songs-with-thumb")
        driver.dragTo(0.5f)
        compose.onNodeWithTag(FastScrollThumbTag).assertContentDescriptionEquals("Scroll position")
            .assertWidthIsAtLeast(48.dp).assertHeightIsAtLeast(48.dp).assert(SemanticsMatcher.keyIsDefined(SemanticsActions.SetProgress))
        compose.onNodeWithTag(FastScrollBubbleTag).assertExists()
        driver.release()
        report()
    }

    /** Lists, detail screens, menus, dialogs, and the sheet of the playlist picker that the first test does not reach. */
    @Test
    fun theOtherScreensAndMenusPass() {
        FakeServerSession.signInAndSync(SERVER_STATE)
        scenario = ActivityScenario.launch(MainActivity::class.java)
        waitForText("Albums")

        waitForText("See all")
        compose.onAllNodesWithText("See all")[0].performClick()
        waitForDescription("Back")
        compose.waitForIdle()
        check("see-all-list")
        goBack()

        compose.onAllNodesWithContentDescription("Account")[0].performClick()
        waitForText("ann")
        check("account-menu")
        systemBack()

        compose.onAllNodesWithContentDescription("More")[0].performClick()
        waitForText("Favourites")
        check("more-menu")
        systemBack()

        compose.onAllNodesWithContentDescription("Library")[0].performClick()
        waitForText("Genres")
        click("Songs")
        waitForText("3000 songs")
        check("songs")
        compose.onAllNodesWithContentDescription("Sort")[0].performClick()
        waitForText("Title")
        check("sort-menu")
        systemBack()
        goBack()

        click("Genres")
        waitForText("2 genres")
        check("genres")
        goBack()

        click("Playlists")
        waitForText("Favourites mix")
        check("playlists")
        click("Favourites mix")
        waitForText("Song 0000-0-01")
        check("playlist")
        goBack()
        goBack()

        click("Favourites")
        waitForText("Album 0000-0")
        check("favourites")
        goBack()

        click("Artists")
        waitForText("Artist 0000")
        click("Artist 0000")
        waitForText("10 albums")
        check("artist")
        goBack()
        goBack()

        click("Albums")
        click("Album 0000-0")
        waitForText("Song 0000-0-00")
        // The first "More options" is the menu on the cover. The song rows follow it.
        compose.onAllNodesWithContentDescription("More options")[1].performClick()
        waitForText("Add to queue")
        check("song-menu")
        click("Add to playlist")
        waitForText("New playlist")
        compose.waitForIdle()
        check("playlist-picker")
        click("New playlist")
        waitForText("Create")
        check("name-dialog")
        click("Cancel")
        systemBack()
        goBack()
        goBack()

        compose.onAllNodesWithContentDescription("Home")[0].performClick()
        waitForText("Albums")
        compose.onAllNodesWithContentDescription("Settings")[0].performClick()
        waitForText("Home grid")
        click("Appearance")
        waitForText("Colour source")
        compose.onAllNodesWithContentDescription("Custom colour")[0].performClick()
        waitForDescription("Hue")
        check("colour-dialog")
        report()
    }

    private fun goBack() {
        compose.onAllNodesWithContentDescription("Back")[0].performClick()
        compose.waitForIdle()
    }

    private fun systemBack() {
        InstrumentationRegistry.getInstrumentation().uiAutomation.performGlobalAction(AccessibilityService.GLOBAL_ACTION_BACK)
        compose.waitForIdle()
    }

    private fun shown(text: String) = compose.onAllNodesWithText(text).fetchSemanticsNodes().isNotEmpty()

    private fun waitForText(text: String) = compose.waitUntil(WAIT_MS) { shown(text) }

    private fun described(description: String) =
        compose.onAllNodes(hasContentDescription(description)).fetchSemanticsNodes().isNotEmpty()

    private fun waitForDescription(description: String) = compose.waitUntil(WAIT_MS) { described(description) }

    private fun tagged(tag: String) = compose.onAllNodes(hasTestTag(tag)).fetchSemanticsNodes().isNotEmpty()

    private fun click(text: String) {
        waitForText(text)
        compose.onAllNodesWithText(text)[0].performClick()
    }

    /** Run the two checks on the screen that shows now. [screen] names the screen in the list of problems. */
    private fun check(screen: String) {
        // Animations that expand a card or fade a screen run beyond the idle check of Compose. A node that is not laid out has empty bounds.
        Thread.sleep(SETTLE_MS)
        compose.waitForIdle()
        atfCheck(screen)
        semanticsCheck(screen)
    }

    private fun atfCheck(screen: String) {
        var failure: Throwable? = null
        scenario!!.onActivity { activity ->
            try {
                AccessibilityValidator().setRunChecksFromRootView(true).check(activity.window.decorView)
            } catch (error: Throwable) {
                failure = error
            }
        }
        failure?.let { problems += "[$screen] ATF: ${it.message?.lineSequence()?.take(MAX_LINES)?.joinToString("\n")}" }
    }

    private fun semanticsCheck(screen: String) {
        val minimum = with(density) { 48.dp.toPx() } - 1f
        val actionable = SemanticsMatcher("has an action of the user") { node ->
            val config = node.config
            config.contains(SemanticsActions.OnClick) || config.contains(SemanticsActions.SetProgress) ||
                config.contains(SemanticsActions.SetText) || config.contains(SemanticsActions.OnLongClick)
        }
        for (node in compose.onAllNodes(actionable).fetchSemanticsNodes()) {
            val name = describe(node)
            val bounds = node.touchBoundsInRoot
            // A node outside the visible area of a scrolling parent has empty bounds. A screen reader cannot reach it, and the user scrolls to it.
            if (bounds.isEmpty) continue
            if (bounds.width < minimum || bounds.height < minimum) {
                val size = with(density) { "${bounds.width.toDp()} by ${bounds.height.toDp()}" }
                problems += "[$screen] touch target $size: $name"
            }
            val hasLabel = node.config.getOrNull(SemanticsProperties.Text).orEmpty().isNotEmpty() ||
                node.config.getOrNull(SemanticsProperties.ContentDescription).orEmpty().isNotEmpty() ||
                node.config.getOrNull(SemanticsProperties.EditableText) != null
            if (!hasLabel) problems += "[$screen] no label: $name"
        }
    }

    private fun describe(node: SemanticsNode): String {
        val text = node.config.getOrNull(SemanticsProperties.Text)?.joinToString { it.text }
        val description = node.config.getOrNull(SemanticsProperties.ContentDescription)?.joinToString()
        val role = node.config.getOrNull(SemanticsProperties.Role)
        return "text=$text description=$description role=$role bounds=${node.boundsInRoot}"
    }

    private fun report() {
        if (problems.isNotEmpty()) fail(problems.joinToString("\n"))
    }

    private companion object {
        /** The server state that the screens of the test need: Home shows two lists and the Favourites have items. */
        const val SERVER_STATE = """{"recentAlbumIds":["al0-0","al0-1"],"frequentAlbumIds":["al1-0"],"starredIds":["s0-0-0","al0-0"]}"""
        const val WAIT_MS = 60_000L
        const val MAX_LINES = 40
        const val SETTLE_MS = 700L
    }
}
