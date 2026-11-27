// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.test.click
import androidx.compose.ui.test.percentOffset
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextReplacement
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.onNodeWithText
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import local.arae.flutterplay.FlutterplayApplication
import local.arae.flutterplay.MainActivity
import local.arae.flutterplay.core.PhaseView
import local.arae.flutterplay.data.AppSettings
import local.arae.flutterplay.data.ColorSourceKind
import local.arae.flutterplay.data.FakeServerSession
import local.arae.flutterplay.data.ReplayGainMode
import local.arae.flutterplay.data.PlayModeSettings
import local.arae.flutterplay.data.ReplayGainSettings
import local.arae.flutterplay.data.ShuffleStyle
import local.arae.flutterplay.core.ShuffleStyleView
import local.arae.flutterplay.ui.settings.PlayModeSettingsTags
import local.arae.flutterplay.data.StreamQuality
import local.arae.flutterplay.ui.settings.LyricsSettingsTags
import local.arae.flutterplay.ui.settings.ReplayGainTags
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.performSemanticsAction
import local.arae.flutterplay.data.TranscodeFormat
import local.arae.flutterplay.navigation.Tab
import local.arae.flutterplay.ui.home.Tile
import local.arae.flutterplay.ui.player.PILL_TAG
import local.arae.flutterplay.ui.settings.CUSTOM_SWATCH
import local.arae.flutterplay.ui.settings.swatchTag
import local.arae.flutterplay.ui.theme.SeedPresets
import local.arae.flutterplay.ui.theme.ThemeMode
import okhttp3.HttpUrl.Companion.toHttpUrl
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
 * The Settings screens against `flutterplay-fakeserver` (MOBILE_TESTING.md, "Settings tests"). The tests change a setting through the
 * screen and check that Home, the bottom bar, the player, and DataStore show the change at once. Pass the address with
 * `-e serverUrl http://127.0.0.1:<port>`. The server of the playback tests (`--stream-seconds 30`) fits.
 */
@RunWith(AndroidJUnit4::class)
class SettingsTest {
    @get:Rule
    val compose = createEmptyComposeRule()

    private var scenario: ActivityScenario<MainActivity>? = null
    private val core get() = FakeServerSession.core
    private val app get() = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as FlutterplayApplication
    private val settings get() = app.settings.settings.value!!

    @Before
    fun setUp() {
        assumeNotNull(FakeServerSession.serverUrl)
        InstrumentationRegistry.getInstrumentation().let {
            it.uiAutomation.grantRuntimePermission(it.targetContext.packageName, "android.permission.POST_NOTIFICATIONS")
        }
        // The emulator has no fixed network. The tests choose the network: Wi-Fi unless a test says otherwise.
        app.networkMeter.forceMetered(false)
        FakeServerSession.signInAndSync()
        scenario = ActivityScenario.launch(MainActivity::class.java)
        waitForText("Albums")
    }

    @After
    fun tearDown() {
        scenario?.close()
        if (FakeServerSession.serverUrl != null) {
            app.networkMeter.forceMetered(null)
            core.library.queueClear()
            FakeServerSession.resetSettings()
            FakeServerSession.forget()
        }
    }

    private fun shown(text: String) = compose.onAllNodesWithText(text).fetchSemanticsNodes().isNotEmpty()

    private fun waitForText(text: String) = compose.waitUntil(WAIT_MS) { shown(text) }

    private fun waitUntil(condition: () -> Boolean) = compose.waitUntil(WAIT_MS, condition)

    private fun click(text: String) {
        waitForText(text)
        compose.onAllNodesWithText(text)[0].performClick()
    }

    private fun clickDescription(description: String) {
        waitUntil { compose.onAllNodesWithContentDescription(description).fetchSemanticsNodes().isNotEmpty() }
        compose.onAllNodesWithContentDescription(description)[0].performClick()
    }

    private fun clickTag(tag: String) {
        waitUntil { compose.onAllNodes(hasTestTag(tag)).fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithTag(tag).performScrollTo().performClick()
    }

    /** A button of a dialog. The dialog is not inside the scrolling column. */
    private fun clickDialogTag(tag: String) {
        waitUntil { compose.onAllNodes(hasTestTag(tag)).fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithTag(tag).performClick()
    }

    private fun openSettingsPage(card: String) {
        clickDescription("Settings")
        click(card)
    }

    /** Press the back arrow until Home shows. Only Home has the account button (and Library, which this test does not open). */
    private fun backToHome() {
        while (compose.onAllNodesWithContentDescription("Account").fetchSemanticsNodes().isEmpty()) clickDescription("Back")
        compose.waitForIdle()
    }

    @Test
    fun theHomeGridShowsTheChangesAtOnce() {
        openSettingsPage("Home grid")
        clickTag("columns-4")
        clickTag("switch-Artists")
        waitUntil { settings.homeColumns == 4 && Tile.Artists !in settings.shownTiles }
        backToHome()
        assertFalse(shown("Artists"))
        // Five tiles in four columns: the fifth tile starts the second row, under the first tile.
        val albumsX = compose.onNodeWithText("Albums").fetchSemanticsNode().positionInRoot.x
        val randomX = compose.onNodeWithText("Random").fetchSemanticsNode().positionInRoot.x
        assertEquals(albumsX, randomX, 1f)
    }

    @Test
    fun aSectionThatIsOffLeavesHome() {
        waitForText("Random albums")
        openSettingsPage("Home grid")
        clickTag("switch-Random albums")
        waitUntil { settings.shownSections.size == 2 }
        backToHome()
        assertFalse(shown("Random albums"))
    }

    @Test
    fun theBarEditorChangesTheBarAtOnce() {
        openSettingsPage("Bottom bar")
        // The bar has four tabs: a tab that is off cannot go on before another goes off.
        compose.onNodeWithTag("switch-Playlists").performScrollTo().assertIsNotEnabled()
        clickTag("switch-Queue")
        clickTag("switch-Playlists")
        waitUntil { settings.barTabs.map { it.name } == listOf("Home", "Library", "Search", "Playlists") }
        backToHome()
        waitUntil { compose.onAllNodesWithContentDescription("Playlists").fetchSemanticsNodes().isNotEmpty() }
        assertTrue(compose.onAllNodesWithContentDescription("Queue").fetchSemanticsNodes().isEmpty())
    }

    @Test
    fun aDragOnTheHandleMovesATile() {
        openSettingsPage("Home grid")
        val rowPx = 64f * InstrumentationRegistry.getInstrumentation().targetContext.resources.displayMetrics.density
        waitUntil { compose.onAllNodesWithContentDescription("Move Songs").fetchSemanticsNodes().isNotEmpty() }
        compose.onAllNodesWithContentDescription("Move Songs")[0].performScrollTo().performTouchInput {
            down(center)
            moveBy(Offset(0f, rowPx * 1.1f))
            moveBy(Offset(0f, rowPx * 1.1f))
            up()
        }
        waitUntil { settings.homeTiles.map { it.item }.indexOf(Tile.Songs) == 4 }
    }

    @Test
    fun theAppearanceKeepsTheModeThePresetAndTheCustomColour() {
        openSettingsPage("Appearance")
        clickTag("mode-Dark")
        waitUntil { settings.themeMode == ThemeMode.Dark }
        clickTag(swatchTag(2))
        waitUntil { settings.colorSource == ColorSourceKind.Seed && settings.seedArgb == SeedPresets.all[2] }
        clickTag(swatchTag(CUSTOM_SWATCH))
        compose.waitUntil(WAIT_MS) { compose.onAllNodes(hasTestTag("hex")).fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithTag("hex").performTextReplacement("#112233")
        click("OK")
        waitUntil { settings.seedArgb == 0xFF112233.toInt() }
        clickTag(swatchTag(0))
        waitUntil { settings.seedArgb == SeedPresets.all[0] }
    }

    @Test
    fun theLimitOfTheBitRateGivesTheTranscodedChip() {
        openSettingsPage("Playback")
        clickTag("wifi-bit-rate")
        click("128 kbps")
        waitUntil { settings.wifi.maxBitRate == 128 }
        backToHome()
        core.library.playSongs(listOf("s0-0-0"), 0u)
        waitUntil { core.player.value?.playing == true }
        clickDescription("Pause")
        compose.onNodeWithTag(PILL_TAG).performTouchInput { click(percentOffset(0.35f, 0.5f)) }
        waitUntil { compose.onAllNodes(hasText("(transcoded)", substring = true)).fetchSemanticsNodes().isNotEmpty() }
    }

    @Test
    fun theChosenFormatGoesToTheServerAndGivesTheTranscodedChip() {
        openSettingsPage("Playback")
        clickTag("wifi-format")
        click("MP3")
        waitUntil { settings.wifi.format == TranscodeFormat.Mp3 }
        backToHome()
        core.library.playSongs(listOf("s0-0-0"), 0u)
        waitUntil { "mp3" in FakeServerSession.streamFormats() }
        waitUntil { core.player.value?.playing == true }
        clickDescription("Pause")
        compose.onNodeWithTag(PILL_TAG).performTouchInput { click(percentOffset(0.35f, 0.5f)) }
        waitUntil { compose.onAllNodes(hasText("MP3", substring = true) and hasText("(transcoded)", substring = true)).fetchSemanticsNodes().isNotEmpty() }
    }

    @Test
    fun theServerDefaultAsksForTheOriginalFileWithoutALimitAndForNoFormatWithALimit() {
        core.library.playSongs(listOf("s0-0-0"), 0u)
        waitUntil { FakeServerSession.streamFormats().isNotEmpty() }
        assertEquals(listOf("raw"), FakeServerSession.streamFormats().distinct())
        runBlocking { app.settings.update { it.copy(wifi = StreamQuality(maxBitRate = 128)) }.join() }
        FakeServerSession.control("""{"clearStreamCalls":true}""")
        core.library.playSongs(listOf("s0-0-1"), 0u)
        waitUntil { FakeServerSession.streamFormats().isNotEmpty() }
        assertEquals(listOf(""), FakeServerSession.streamFormats().distinct())
    }

    @Test
    fun theSetOfTheActiveNetworkGoesToTheNextStreamAndAChangeDoesNotStopTheSong() {
        val wifi = StreamQuality()
        val mobile = StreamQuality(128, TranscodeFormat.Mp3)
        runBlocking { app.settings.update { it.copy(wifi = wifi, mobile = mobile) }.join() }
        waitUntil { app.streamQuality.value == wifi }
        core.library.playSongs(listOf("s0-0-0", "s0-0-1", "s0-0-2"), 0u)
        waitUntil { FakeServerSession.streamCalls().any { it.songId == "s0-0-0" } }
        waitUntil { core.player.value?.playing == true }
        assertEquals(setOf("raw"), FakeServerSession.streamFormats().toSet())
        val entry = core.player.value?.currentEntryId

        // The network changes while the song plays. The song goes on and loads no new stream.
        FakeServerSession.control("""{"clearStreamCalls":true}""")
        app.networkMeter.forceMetered(true)
        waitUntil { app.streamQuality.value == mobile }
        assertEquals(true, core.player.value?.playing)
        assertEquals(entry, core.player.value?.currentEntryId)
        assertTrue(FakeServerSession.streamCalls().none { it.songId == "s0-0-0" })

        // The next song starts with the new set, with the limit and the format together.
        core.library.next()
        waitUntil { FakeServerSession.streamCalls().any { it.songId == "s0-0-1" } }
        val second = FakeServerSession.streamCalls().filter { it.songId == "s0-0-1" }
        assertTrue(second.toString(), second.all { it.format == "mp3" && it.maxBitRate == 128 })

        // The network changes back: the following song uses the set of Wi-Fi.
        app.networkMeter.forceMetered(false)
        waitUntil { app.streamQuality.value == wifi }
        FakeServerSession.control("""{"clearStreamCalls":true}""")
        core.library.next()
        // The core can have prefetched this song with the set of mobile data before the change, and the server can log that request late.
        // The request that the key "Next" causes is the last one, and it uses the set of Wi-Fi.
        waitUntil { FakeServerSession.streamCalls().any { it.songId == "s0-0-2" && it.format == "raw" } }
        val third = FakeServerSession.streamCalls().filter { it.songId == "s0-0-2" }
        assertTrue(third.toString(), third.last().let { it.format == "raw" && it.maxBitRate == 0 })
    }

    @Test
    fun theReplayGainRowsChangeTheOptionsAndTheyWorkOnlyWhileTheModeIsOn() {
        openSettingsPage("Playback")
        val on = ReplayGainSettings(ReplayGainMode.Track, preampDb = 3.5f, fallbackDb = -2f, preventClipping = false)
        // The mode "Off" is the default. The three other controls are off.
        compose.waitUntil(WAIT_MS) { compose.onAllNodes(hasTestTag(ReplayGainTags.Preamp)).fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithTag(ReplayGainTags.Preamp).performScrollTo().assertIsNotEnabled()
        compose.onNodeWithTag(ReplayGainTags.Fallback).assertIsNotEnabled()
        assertEquals(ReplayGainSettings(), settings.replayGain)

        clickTag(ReplayGainTags.Mode)
        click("Track")
        waitUntil { settings.replayGain.mode == ReplayGainMode.Track }
        compose.onNodeWithTag(ReplayGainTags.Preamp).performScrollTo().assertIsEnabled()
        compose.onNodeWithTag(ReplayGainTags.Preamp).performSemanticsAction(SemanticsActions.SetProgress) { it(3.5f) }
        compose.onNodeWithTag(ReplayGainTags.Fallback).performScrollTo().performSemanticsAction(SemanticsActions.SetProgress) { it(-2f) }
        clickTag(ReplayGainTags.Clipping)
        waitUntil { settings.replayGain == on }
        waitForText("+3.5 dB")
        waitForText("\u22122.0 dB")

        clickTag(ReplayGainTags.Mode)
        click("Album in order, else track")
        waitUntil { settings.replayGain.mode == ReplayGainMode.Auto }
        clickTag(ReplayGainTags.Mode)
        click("Off")
        waitUntil { settings.replayGain.mode == ReplayGainMode.Off }
        compose.onNodeWithTag(ReplayGainTags.Preamp).performScrollTo().assertIsNotEnabled()
        // The values stay for the next time that the mode is on.
        assertEquals(on.copy(mode = ReplayGainMode.Off), settings.replayGain)
    }

    @Test
    fun thePlayModeRowsWriteTheSettingsAndTheCoreFollows() {
        openSettingsPage("Playback")
        clickTag(PlayModeSettingsTags.ShuffleStyle)
        click("Weighted")
        clickTag(PlayModeSettingsTags.RepeatCount)
        click("10 times")
        clickTag(PlayModeSettingsTags.AutoContinue)
        clickTag(PlayModeSettingsTags.PitchCorrection)
        waitUntil {
            settings.playModes == PlayModeSettings(ShuffleStyle.Weighted, repeatCount = 10, autoContinue = true, pitchCorrection = false)
        }
        // The app sends the values to the core, and the player state shows them.
        waitUntil {
            core.player.value?.let {
                it.shuffleStyle == ShuffleStyleView.WEIGHTED && it.repeatCount == 10 && it.autoContinue && !it.pitchCorrection
            } == true
        }
        // The values of the page are the chosen values.
        assertTrue(shown("Weighted"))
        assertTrue(shown("10 times"))
    }

    @Test
    fun theLyricsSwitchSetsTheLookupOnLrclib() {
        openSettingsPage("Playback")
        assertFalse(settings.lookupOnLrclib)
        clickTag(LyricsSettingsTags.Lrclib)
        waitUntil { settings.lookupOnLrclib }
        clickTag(LyricsSettingsTags.Lrclib)
        waitUntil { !settings.lookupOnLrclib }
    }

    @Test
    fun theMobileDataRowsChangeTheSetOfMobileDataOnly() {
        openSettingsPage("Playback")
        clickTag("mobile-bit-rate")
        click("96 kbps")
        waitUntil { settings.mobile.maxBitRate == 96 }
        clickTag("mobile-format")
        click("Opus")
        waitUntil { settings.mobile.format == TranscodeFormat.Opus }
        assertEquals(StreamQuality(), settings.wifi)
    }

    @Test
    fun theCacheShowsItsSizeAndClears() {
        waitUntil { app.coverCache.size > 0L }
        openSettingsPage("Data and storage")
        click("Clear cover cache")
        waitUntil { app.coverCache.size == 0L }
    }

    @Test
    fun theAudioCacheRowsChangeTheLimitAndClearTheCache() {
        // A song that plays stores its bytes in the audio cache.
        app.audioCache.clear()
        core.library.playSongs(listOf("s0-0-0"), 0u)
        waitUntil { app.audioCache.usedBytes > 0L }
        core.library.queueClear()
        openSettingsPage("Data and storage")
        waitUntil { compose.onAllNodes(hasTestTag("audio-cache-used")).fetchSemanticsNodes().isNotEmpty() }
        assertEquals(AppSettings.DEFAULT_AUDIO_CACHE_MIB, settings.audioCacheLimitMib)
        compose.onNodeWithText("Off").performScrollTo().performClick()
        waitUntil { settings.audioCacheLimitMib == 0 }
        clickTag("clear-audio-cache")
        waitUntil { app.audioCache.usedBytes == 0L && app.audioCache.keys.isEmpty() }
    }

    @Test
    fun theConfirmationOfPlainHttpCanBeRemoved() {
        val url = checkNotNull(FakeServerSession.serverUrl)
        assertTrue(core.requestPolicy.allows(url.toHttpUrl()))
        openSettingsPage("Server")
        clickTag("revoke-plain-http")
        awaitPhase(PhaseView.NO_SERVER)
        assertFalse(core.requestPolicy.allows(url.toHttpUrl()))
        // The address asks for the confirmation again: no connection opens without it.
        core.signIn(url, "ann", "correct horse", plainHttpConfirmed = false)
        Thread.sleep(SETTLE_MS)
        assertEquals(PhaseView.NO_SERVER, core.session.value?.phase)
    }

    @Test
    fun signOutEndsTheSessionAndEmptiesTheAudioCache() {
        core.library.playSongs(listOf("s0-0-0"), 0u)
        waitUntil { app.audioCache.usedBytes > 0L }
        core.library.queueClear()
        openSettingsPage("Server")
        clickTag("sign-out")
        clickDialogTag("sign-out-confirm")
        awaitPhase(PhaseView.NO_SERVER)
        waitUntil { app.audioCache.usedBytes == 0L && app.audioCache.keys.isEmpty() }
    }

    private fun awaitPhase(phase: PhaseView) = runBlocking {
        withTimeout(WAIT_MS) { core.session.first { it?.phase == phase } }
    }

    private companion object {
        const val WAIT_MS = 60_000L
        const val SETTLE_MS = 3_000L
    }
}
