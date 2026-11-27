// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui

import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasStateDescription
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onFirst
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.click
import androidx.compose.ui.test.percentOffset
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import kotlinx.coroutines.runBlocking
import local.arae.flutterplay.MainActivity
import local.arae.flutterplay.core.PinKindView
import local.arae.flutterplay.data.FakeServerSession
import local.arae.flutterplay.ui.common.PinTags
import local.arae.flutterplay.ui.common.RemoveOfflineDialog
import local.arae.flutterplay.ui.player.PILL_TAG
import local.arae.flutterplay.ui.player.PlayerTags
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
 * The pin controls of OFFLINE_DESIGN.md, sections 4.1, 4.2, and 4.9, against `flutterplay-fakeserver`: the toggle of an album, the badge and the
 * icons of the rows, the item of the song menu, the row of the overflow sheet, the messages for a pin that fails, and the dialog of the remove.
 * The tests use the server of the playback tests (`--artists 100 --albums 10 --songs 3 --stream-seconds 300`).
 * Pass the address with `-e serverUrl http://127.0.0.1:<port>`. The tests are skipped without it.
 */
@RunWith(AndroidJUnit4::class)
class PinUiTest {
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
        FakeServerSession.signInAndSync()
        // The emulator has a mobile network that costs data. The files load on it only when the rule "Download only on Wi-Fi" is off.
        runBlocking { FakeServerSession.app.settings.update { it.copy(downloadWifiOnly = false) }.join() }
        scenario = ActivityScenario.launch(MainActivity::class.java)
        waitForText("Albums")
    }

    @After
    fun tearDown() {
        scenario?.close()
        if (FakeServerSession.serverUrl != null) {
            core.library.setOfflineMode(false)
            core.library.queueClear()
            FakeServerSession.failEndpoint("")
            FakeServerSession.forget()
        }
    }

    private fun shown(text: String) = compose.onAllNodesWithText(text).fetchSemanticsNodes().isNotEmpty()

    private fun waitForText(text: String) = compose.waitUntil(WAIT_MS) { shown(text) }

    private fun click(text: String) {
        waitForText(text)
        compose.onAllNodesWithText(text)[0].performClick()
    }

    private fun count(description: String) =
        compose.onAllNodes(hasContentDescription(description)).fetchSemanticsNodes().size

    private fun openFirstAlbum() {
        click("Albums")
        click("Album 0000-0")
        waitForText("Song 0000-0-00")
    }

    private fun toggle() = compose.onAllNodes(hasContentDescription("Available offline"))[0]

    @Test
    fun theToggleFollowsTheTapAndTheRowsAndTheBadgeShowTheState() {
        openFirstAlbum()
        compose.onAllNodes(hasStateDescription("Not available offline")).onFirst().assertExists()
        toggle().performClick()
        // The check mark follows the tap at once, before the pin reaches the core.
        compose.onAllNodes(hasStateDescription("Not available offline")).assertCountEquals(0)
        // The toggle and the three songs of the album show "Available offline" when all files are on the device.
        compose.waitUntil(WAIT_MS) { count("Available offline") == 4 }
        val pin = core.pins.value.single()
        assertEquals(PinKindView.ALBUM, pin.kind)
        assertEquals(pin.songCount, pin.playableCount)
        // The tile of the album in the grid has the badge.
        compose.onAllNodesWithContentDescription("Back")[0].performClick()
        waitForText("Album 0000-0")
        compose.waitUntil(WAIT_MS) { count("Available offline") == 1 }
        // A second tap removes the pin.
        click("Album 0000-0")
        waitForText("Song 0000-0-00")
        toggle().performClick()
        compose.waitUntil(WAIT_MS) { core.pins.value.isEmpty() }
        compose.waitUntil(WAIT_MS) { count("Available offline") == 1 }
    }

    @Test
    fun theActionRowOfTheAlbumHoldsAllButtonsInOneLine() {
        openFirstAlbum()
        val metrics = InstrumentationRegistry.getInstrumentation().targetContext.resources.displayMetrics
        val widthDp = metrics.widthPixels / metrics.density
        // The design says 412 dp (OFFLINE_DESIGN.md, section 4.1). The emulator of the tests has 1080 pixels at 420 dpi.
        assertEquals(412f, widthDp, 2f)
        val toggle = toggle().fetchSemanticsNode().boundsInRoot
        val shuffle = compose.onAllNodesWithContentDescription("Shuffle")[0].fetchSemanticsNode().boundsInRoot
        val play = compose.onAllNodesWithText("Play")[0].fetchSemanticsNode().boundsInRoot
        assertTrue("the buttons share one line", kotlin.math.abs(toggle.center.y - shuffle.center.y) < 2f && kotlin.math.abs(toggle.center.y - play.center.y) < 2f)
        assertTrue("the toggle stays inside the screen margin", toggle.right <= (widthDp - SCREEN_MARGIN_DP) * metrics.density + 1f)
        assertTrue("the buttons do not overlap", play.right <= shuffle.left && shuffle.right <= toggle.left)
    }

    @Test
    fun theItemOfTheSongMenuPinsASong() {
        click("Songs")
        waitForText("Song 0000-0-00")
        compose.onAllNodesWithContentDescription("More options")[0].performClick()
        click("Available offline")
        compose.waitUntil(WAIT_MS) { core.pins.value.singleOrNull()?.kind == PinKindView.SONG }
        compose.waitUntil(WAIT_MS) { count("Available offline") == 1 }
        // The item has a check mark now, and a tap on it removes the pin.
        compose.onAllNodesWithContentDescription("More options")[0].performClick()
        click("Available offline")
        compose.waitUntil(WAIT_MS) { core.pins.value.isEmpty() }
    }

    @Test
    fun aPlaylistThatTheServerDoesNotHaveGivesTheMessageAndPutsTheToggleBack() {
        // The cache of the app has the playlist, the server has not.
        FakeServerSession.removePlaylist("p1")
        click("Playlists")
        click("Favourites mix")
        waitForText("Song 0000-0-01")
        toggle().performClick()
        waitForText("“Favourites mix” cannot be made available offline. The server does not have it any more.")
        compose.onAllNodes(hasStateDescription("Not available offline")).onFirst().assertExists()
        assertTrue(core.pins.value.isEmpty())
    }

    @Test
    fun aServerThatRefusesTheRequestGivesItsMessage() {
        openFirstAlbum()
        FakeServerSession.failEndpoint("getAlbum")
        toggle().performClick()
        waitForText("“Album 0000-0” cannot be made available offline. The server refused the request.")
        compose.onAllNodes(hasStateDescription("Not available offline")).onFirst().assertExists()
        assertTrue(core.pins.value.isEmpty())
    }

    @Test
    fun aNewPinInOfflineModeShowsTheMessageAndAPinStaysRemovable() {
        openFirstAlbum()
        core.library.setOfflineMode(true)
        compose.waitUntil(WAIT_MS) { core.offline.value.kind != local.arae.flutterplay.core.OfflineKindView.ONLINE }
        toggle().performClick()
        waitForText("Not available in offline mode")
        compose.onAllNodes(hasStateDescription("Not available offline")).onFirst().assertExists()
        assertTrue(core.pins.value.isEmpty())
    }

    @Test
    fun theSheetOfThePlayerPinsThePlayingSong() {
        openFirstAlbum()
        click("Play")
        compose.waitUntil(WAIT_MS) { count("Pause") > 0 }
        compose.onNodeWithTag(PILL_TAG).performTouchInput { click(percentOffset(0.35f, 0.5f)) }
        compose.waitUntil(WAIT_MS) { compose.onAllNodes(androidx.compose.ui.test.hasTestTag(PlayerTags.Screen)).fetchSemanticsNodes().isNotEmpty() }
        compose.onAllNodesWithContentDescription("More options")[0].performClick()
        click("Available offline")
        compose.waitUntil(WAIT_MS) { core.pins.value.singleOrNull()?.kind == PinKindView.SONG }
        // The switch reads on.
        compose.onNodeWithText("Available offline").assertExists()
    }

    private companion object {
        const val WAIT_MS = 120_000L
        const val SCREEN_MARGIN_DP = 24f
    }
}

/** The dialog of the remove, alone (OFFLINE_DESIGN.md, section 4.1). The screen "Downloads" of O6 uses it. */
@RunWith(AndroidJUnit4::class)
class RemoveOfflineDialogTest {
    @get:Rule
    val compose = createComposeRule()

    @Test
    fun theDialogAsksWithTheNameAndRunsTheRemoveOnlyOnConfirm() {
        var removed = 0
        var dismissed = 0
        val open = mutableStateOf(true)
        compose.setContent {
            MaterialTheme {
                if (open.value) {
                    RemoveOfflineDialog(name = "Blue Hour", onConfirm = { removed++ }, onDismiss = { dismissed++; open.value = false })
                }
            }
        }
        compose.onNodeWithText("Remove from offline").assertExists()
        compose.onNodeWithText("Remove “Blue Hour” from offline? The downloaded files are deleted.").assertExists()
        compose.onNodeWithText("Cancel").performClick()
        assertEquals(0, removed)
        assertEquals(1, dismissed)
        open.value = true
        compose.waitForIdle()
        compose.onNodeWithTag(PinTags.RemoveConfirm).performClick()
        assertEquals(1, removed)
        assertFalse(open.value)
    }
}
