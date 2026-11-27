// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui

import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import kotlinx.coroutines.runBlocking
import local.arae.flutterplay.MainActivity
import local.arae.flutterplay.core.ListFilter
import local.arae.flutterplay.core.OfflineKindView
import local.arae.flutterplay.core.PinKindView
import local.arae.flutterplay.data.DownloadFormat
import local.arae.flutterplay.data.FakeServerSession
import local.arae.flutterplay.navigation.SettingsPage
import local.arae.flutterplay.ui.common.OfflineBarTags
import local.arae.flutterplay.ui.common.PinTags
import local.arae.flutterplay.ui.downloads.DownloadsTags
import local.arae.flutterplay.ui.lists.PlaylistsTags
import local.arae.flutterplay.ui.settings.DownloadSettingsTags
import local.arae.flutterplay.ui.settings.settingsCardTag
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
 * The screens of OFFLINE_DESIGN.md, sections 4.3 to 4.7 and 11, against `flutterplay-fakeserver`: the screen "Downloads", the settings page,
 * the offline bar, the lists in offline mode, and the controls that need the server. The tests use the server of the playback tests
 * (`--artists 100 --albums 10 --songs 3 --stream-seconds 300`). Pass the address with `-e serverUrl http://127.0.0.1:<port>`.
 * The tests force the network to metered or not (`NetworkMeter.forceMetered`), so they do not depend on the network of the emulator.
 */
@RunWith(AndroidJUnit4::class)
class OfflineScreensTest {
    @get:Rule
    val compose = createEmptyComposeRule()

    private var scenario: ActivityScenario<MainActivity>? = null
    private val core get() = FakeServerSession.core
    private val app get() = FakeServerSession.app

    @Before
    fun setUp() {
        assumeNotNull(FakeServerSession.serverUrl)
        InstrumentationRegistry.getInstrumentation().let {
            it.uiAutomation.grantRuntimePermission(it.targetContext.packageName, "android.permission.POST_NOTIFICATIONS")
        }
        FakeServerSession.signInAndSync()
        app.networkMeter.forceMetered(false)
        scenario = ActivityScenario.launch(MainActivity::class.java)
        waitForText("Albums")
    }

    @After
    fun tearDown() {
        scenario?.close()
        if (FakeServerSession.serverUrl != null) {
            app.setWorkOffline(false)
            core.library.queueClear()
            app.networkMeter.forceMetered(null)
            runBlocking { app.settings.update { it.copy(downloadWifiOnly = true) }.join() }
            FakeServerSession.forget()
        }
    }

    private fun shown(text: String) = compose.onAllNodesWithText(text).fetchSemanticsNodes().isNotEmpty()

    private fun waitForText(text: String) = compose.waitUntil(WAIT_MS) { shown(text) }

    private fun waitForTag(tag: String) = compose.waitUntil(WAIT_MS) { compose.onAllNodes(hasTestTag(tag)).fetchSemanticsNodes().isNotEmpty() }

    private fun click(text: String) {
        waitForText(text)
        compose.onAllNodesWithText(text)[0].performClick()
    }

    private fun clickTag(tag: String) {
        waitForTag(tag)
        // A node in a scrolling page needs the scroll. A node outside a scrolling container has none.
        try {
            compose.onNodeWithTag(tag).performScrollTo()
        } catch (_: AssertionError) {
        }
        compose.onNodeWithTag(tag).performClick()
    }

    private fun firstAlbumId() = runBlocking { core.library.albums(ListFilter(), 0, 1).rows.first().id }

    private fun pinFirstAlbumAndWait(): String {
        val id = firstAlbumId()
        core.library.pin(PinKindView.ALBUM, id)
        compose.waitUntil(WAIT_MS) { core.pins.value.singleOrNull()?.let { it.songCount > 0 && it.playableCount == it.songCount } == true }
        return id
    }

    private fun openDownloads() {
        app.downloadsRequested.value = true
        waitForTag(DownloadsTags.Screen)
    }

    private fun setWifiOnly(on: Boolean) = runBlocking { app.settings.update { it.copy(downloadWifiOnly = on) }.join() }

    private fun useWifiRule() {
        setWifiOnly(true)
        app.networkMeter.forceMetered(true)
    }

    @Test
    fun theScreenListsThePinsAndRemovesThem() {
        val albumId = pinFirstAlbumAndWait()
        core.library.pin(PinKindView.SONG, "s0-1-0")
        compose.waitUntil(WAIT_MS) { core.pins.value.size == 2 && core.pins.value.all { it.pendingCount == 0 } }
        openDownloads()
        waitForText("Album 0000-0")
        compose.onNode(hasText("Album · 3 songs", substring = true)).assertExists()
        compose.onNode(hasText("Song · ", substring = true)).assertExists()
        compose.onNode(hasText(" used", substring = true) and hasTestTag(DownloadsTags.Footer)).assertExists()
        // The layout at 412 by 915 dp: the remove button of a row stays inside the screen, and a row is 72 dp high at least.
        val metrics = InstrumentationRegistry.getInstrumentation().targetContext.resources.displayMetrics
        val remove = compose.onNodeWithTag(DownloadsTags.remove(PinKindView.ALBUM, albumId)).fetchSemanticsNode().boundsInRoot
        assertTrue("the remove button is inside the screen", remove.right <= metrics.widthPixels && remove.left >= 0f)
        val row = compose.onNodeWithTag(DownloadsTags.row(PinKindView.ALBUM, albumId)).fetchSemanticsNode().boundsInRoot
        assertTrue("a row is 72 dp high at least", row.height >= 72 * metrics.density - 1f)
        // An album asks before it goes.
        clickTag(DownloadsTags.remove(PinKindView.ALBUM, albumId))
        waitForText("Remove from offline")
        compose.onNodeWithText("Cancel").performClick()
        assertEquals(2, core.pins.value.size)
        clickTag(DownloadsTags.remove(PinKindView.ALBUM, albumId))
        clickTag(PinTags.RemoveConfirm)
        compose.waitUntil(WAIT_MS) { core.pins.value.size == 1 }
        // A song goes at once.
        val song = core.pins.value.single()
        clickTag(DownloadsTags.remove(PinKindView.SONG, song.id))
        compose.waitUntil(WAIT_MS) { core.pins.value.isEmpty() }
        waitForText("Nothing is available offline")
    }

    @Test
    fun theNetworkRuleHoldsTheFilesAndDownloadNowReleasesThem() {
        useWifiRule()
        core.library.pin(PinKindView.ALBUM, firstAlbumId())
        openDownloads()
        waitForText("Waits for Wi-Fi")
        assertTrue(core.pins.value.single().playableCount == 0)
        clickTag(DownloadsTags.StatusAction)
        compose.waitUntil(WAIT_MS) { core.pins.value.singleOrNull()?.let { it.playableCount == it.songCount && it.songCount > 0 } == true }
        // The setting stays on. The release holds for this network only.
        assertTrue(app.settings.settings.value!!.downloadWifiOnly)
        compose.onAllNodesWithText("Waits for Wi-Fi").assertCountEquals(0)
    }

    @Test
    fun aPauseWinsOverTheNetworkRuleAndResumeGivesItBack() {
        useWifiRule()
        core.library.pin(PinKindView.ALBUM, firstAlbumId())
        openDownloads()
        waitForText("Waits for Wi-Fi")
        clickTag(DownloadsTags.Pause)
        waitForText("Paused: 3 songs wait")
        clickTag(DownloadsTags.Pause)
        waitForText("Waits for Wi-Fi")
    }

    @Test
    fun theDialogDownloadAllAgainQueuesNothingForTheSameQuality() {
        pinFirstAlbumAndWait()
        openDownloads()
        clickTag(DownloadsTags.More)
        click("Download all again…")
        waitForText("Download all songs again that have another quality? The files stay available until the new files are ready.")
        clickTag(DownloadsTags.AgainConfirm)
        waitForText("All songs have this quality already.")
    }

    @Test
    fun theSettingsPageWritesTheQualityAndTheCoreUsesIt() {
        compose.onAllNodesWithContentDescription("Settings")[0].performClick()
        clickTag(settingsCardTag(SettingsPage.Downloads))
        waitForText("Used for new downloads.")
        compose.onAllNodes(hasTestTag(DownloadSettingsTags.BitRate)).assertCountEquals(0)
        clickTag(DownloadSettingsTags.Format)
        click("MP3")
        compose.waitUntil(WAIT_MS) { app.settings.settings.value!!.downloadFormat == DownloadFormat.Mp3 }
        clickTag(DownloadSettingsTags.BitRate)
        click("256 kbps")
        clickTag(DownloadSettingsTags.Limit)
        click("2 GiB")
        clickTag(DownloadSettingsTags.WifiOnly)
        compose.waitUntil(WAIT_MS) {
            val saved = app.settings.settings.value!!
            saved.downloadBitRate == 256 && saved.downloadLimitGib == 2 && !saved.downloadWifiOnly
        }
        // The core downloads with the new quality: the fake server sees a stream request with the format.
        pinFirstAlbumAndWait()
        assertTrue("the downloads asked for mp3", FakeServerSession.streamFormats().contains("mp3"))
        compose.onNodeWithTag(DownloadSettingsTags.Used).assertExists()
        compose.waitUntil(WAIT_MS) { compose.onAllNodes(hasText("3 songs", substring = true)).fetchSemanticsNodes().isNotEmpty() }
    }

    @Test
    fun theManualOfflineModeShowsTheBarAndOnlyTheUserLeavesIt() {
        compose.onAllNodesWithContentDescription("Settings")[0].performClick()
        clickTag(settingsCardTag(SettingsPage.Downloads))
        clickTag(DownloadSettingsTags.WorkOffline)
        compose.waitUntil(WAIT_MS) { core.offline.value.kind == OfflineKindView.MANUAL }
        compose.waitUntil(WAIT_MS) { app.settings.settings.value!!.manualOffline }
        waitForText("Offline mode is on.")
        // A network that returns does not end the manual mode.
        app.networkMeter.emitReturned()
        Thread.sleep(1500)
        assertEquals(OfflineKindView.MANUAL, core.offline.value.kind)
        clickTag(OfflineBarTags.GoOnline)
        compose.waitUntil(WAIT_MS) { core.offline.value.kind == OfflineKindView.ONLINE }
        assertFalse(app.settings.settings.value!!.manualOffline)
        compose.waitUntil(WAIT_MS) { compose.onAllNodes(hasTestTag(OfflineBarTags.Bar)).fetchSemanticsNodes().isEmpty() }
    }

    @Test
    fun theListsShowTheReadySongsOnlyAndPlayQueuesOnlyThose() {
        pinFirstAlbumAndWait()
        app.setWorkOffline(true)
        compose.waitUntil(WAIT_MS) { core.offline.value.kind == OfflineKindView.MANUAL }
        click("Songs")
        waitForText("Song 0000-0-00")
        assertFalse(shown("Song 0000-1-00"))
        compose.onAllNodesWithText("Song 0000-0-00")[0].performClick()
        compose.waitUntil(WAIT_MS) { core.queue.value.size == 3 }
        compose.onAllNodesWithContentDescription("Back")[0].performClick()
        click("Albums")
        waitForText("Album 0000-0")
        assertFalse(shown("Album 0000-1"))
        compose.onAllNodesWithContentDescription("Back")[0].performClick()
        // The search shows the items that have songs on the device only (OFFLINE_DESIGN.md, section 4.6).
        compose.onAllNodesWithContentDescription("Search")[0].performClick()
        compose.waitUntil(WAIT_MS) { compose.onAllNodes(hasSetTextAction()).fetchSemanticsNodes().isNotEmpty() }
        compose.onNode(hasSetTextAction()).performTextInput("Album 0000")
        waitForText("Album 0000-0")
        assertFalse(shown("Album 0000-1"))
        compose.onAllNodesWithContentDescription("Home")[0].performClick()
        waitForText("Songs")
        // The pin goes, and the list says that nothing is available.
        core.library.unpin(PinKindView.ALBUM, core.pins.value.single().id)
        compose.waitUntil(WAIT_MS) { core.pins.value.isEmpty() }
        click("Songs")
        waitForText("No songs are available offline")
    }

    @Test
    fun aControlThatNeedsTheServerShowsTheMessageInOfflineMode() {
        pinFirstAlbumAndWait()
        app.setWorkOffline(true)
        compose.waitUntil(WAIT_MS) { core.offline.value.kind == OfflineKindView.MANUAL }
        click("Playlists")
        clickTag(PlaylistsTags.New)
        waitForText("Not available in offline mode")
        compose.onAllNodesWithText("New playlist").assertCountEquals(0)
        openDownloads()
        clickTag(DownloadsTags.More)
        click("Download all again…")
        waitForText("Not available in offline mode")
        compose.onAllNodesWithText("Download all songs again that have another quality?", substring = true).assertCountEquals(0)
    }

    private companion object {
        const val WAIT_MS = 120_000L
    }
}
