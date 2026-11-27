// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui

import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import local.arae.flutterplay.FlutterplayApplication
import local.arae.flutterplay.MainActivity
import local.arae.flutterplay.data.ColorSourceKind
import local.arae.flutterplay.core.OfflineKindView
import local.arae.flutterplay.data.DownloadFormat
import local.arae.flutterplay.data.FakeServerSession
import local.arae.flutterplay.ui.settings.DownloadSettingsTags
import local.arae.flutterplay.ui.settings.LyricsSettingsTags
import local.arae.flutterplay.ui.settings.ReplayGainTags
import local.arae.flutterplay.data.PlayModeSettings
import local.arae.flutterplay.data.ReplayGainMode
import local.arae.flutterplay.data.ShuffleStyle
import local.arae.flutterplay.core.ShuffleStyleView
import local.arae.flutterplay.ui.settings.PlayModeSettingsTags
import local.arae.flutterplay.data.TranscodeFormat
import local.arae.flutterplay.navigation.Tab
import local.arae.flutterplay.ui.home.Tile
import local.arae.flutterplay.ui.settings.swatchTag
import local.arae.flutterplay.ui.theme.SeedPresets
import local.arae.flutterplay.ui.theme.ThemeMode
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeNotNull
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The settings survive a restart of the app. One process cannot restart itself, so the test has two phases that
 * `tools/mobile/check-settings-restart.sh` runs one after the other, with `adb shell am force-stop` between them:
 * `-e phase write` changes the settings through the screens, and `-e phase check` runs in the new process and checks them.
 * The test is skipped without the argument `phase`.
 */
@RunWith(AndroidJUnit4::class)
class SettingsRestartTest {
    @get:Rule
    val compose = createEmptyComposeRule()

    private val phase get() = InstrumentationRegistry.getArguments().getString("phase")
    private val app get() = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as FlutterplayApplication
    private val settings get() = app.settings.settings.value!!

    private fun shown(text: String) = compose.onAllNodesWithText(text).fetchSemanticsNodes().isNotEmpty()

    private fun waitForText(text: String) = compose.waitUntil(WAIT_MS) { shown(text) }

    private fun click(text: String) {
        waitForText(text)
        compose.onAllNodesWithText(text)[0].performClick()
    }

    private fun clickTag(tag: String) {
        compose.waitUntil(WAIT_MS) { compose.onAllNodes(hasTestTag(tag)).fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithTag(tag).performScrollTo().performClick()
    }

    private fun back() {
        compose.waitUntil(WAIT_MS) { compose.onAllNodesWithContentDescription("Back").fetchSemanticsNodes().isNotEmpty() }
        compose.onAllNodesWithContentDescription("Back")[0].performClick()
    }

    @Test
    fun write() {
        assumeNotNull(FakeServerSession.serverUrl)
        assumeTrue(phase == "write")
        FakeServerSession.signInAndSync()
        ActivityScenario.launch(MainActivity::class.java)
        waitForText("Albums")
        compose.onAllNodesWithContentDescription("Settings")[0].performClick()
        click("Home grid")
        clickTag("columns-4")
        clickTag("switch-Artists")
        back()
        click("Bottom bar")
        clickTag("switch-Queue")
        clickTag("switch-Playlists")
        click("Progress fill")
        back()
        click("Appearance")
        clickTag("mode-Dark")
        clickTag(swatchTag(4))
        back()
        click("Playback")
        clickTag("wifi-format")
        click("Opus")
        clickTag("mobile-bit-rate")
        click("96 kbps")
        clickTag(ReplayGainTags.Mode)
        click("Album")
        clickTag(LyricsSettingsTags.Lrclib)
        clickTag(PlayModeSettingsTags.ShuffleStyle)
        click("Random albums")
        clickTag(PlayModeSettingsTags.RepeatCount)
        click("5 times")
        clickTag(PlayModeSettingsTags.AutoContinue)
        clickTag(PlayModeSettingsTags.PitchCorrection)
        back()
        click("Downloads")
        clickTag(DownloadSettingsTags.Format)
        click("Opus")
        clickTag(DownloadSettingsTags.BitRate)
        click("128 kbps")
        clickTag(DownloadSettingsTags.WorkOffline)
        compose.waitUntil(WAIT_MS) {
            val saved = settings
            saved.homeColumns == 4 && Tile.Artists !in saved.shownTiles && Tab.Playlists in saved.barTabs && Tab.Queue !in saved.barTabs &&
                !saved.progressFill && saved.themeMode == ThemeMode.Dark && saved.colorSource == ColorSourceKind.Seed &&
                saved.wifi.format == TranscodeFormat.Opus && saved.mobile.maxBitRate == 96 &&
                saved.replayGain.mode == ReplayGainMode.Album && saved.lookupOnLrclib &&
                saved.playModes == PlayModeSettings(ShuffleStyle.ByAlbum, repeatCount = 5, autoContinue = true, pitchCorrection = false) &&
                saved.downloadFormat == DownloadFormat.Opus && saved.downloadBitRate == 128 && saved.manualOffline
        }
    }

    @Test
    fun check() {
        assumeNotNull(FakeServerSession.serverUrl)
        assumeTrue(phase == "check")
        try {
            ActivityScenario.launch(MainActivity::class.java)
            waitForText("Albums")
            val saved = settings
            assertEquals(4, saved.homeColumns)
            assertFalse(Tile.Artists in saved.shownTiles)
            assertEquals(listOf(Tab.Home, Tab.Library, Tab.Search, Tab.Playlists), saved.barTabs)
            assertFalse(saved.progressFill)
            assertEquals(ThemeMode.Dark, saved.themeMode)
            assertEquals(ColorSourceKind.Seed, saved.colorSource)
            assertEquals(SeedPresets.all[4], saved.seedArgb)
            assertEquals(TranscodeFormat.Opus, saved.wifi.format)
            assertEquals(96, saved.mobile.maxBitRate)
            assertEquals(ReplayGainMode.Album, saved.replayGain.mode)
            assertTrue(saved.lookupOnLrclib)
            assertEquals(PlayModeSettings(ShuffleStyle.ByAlbum, repeatCount = 5, autoContinue = true, pitchCorrection = false), saved.playModes)
            // The core does not keep the modes: the app sends them at the start of the new process.
            compose.waitUntil(WAIT_MS) {
                app.core.player.value?.let {
                    it.shuffleStyle == ShuffleStyleView.BY_ALBUM && it.repeatCount == 5 && it.autoContinue && !it.pitchCorrection
                } == true
            }
            assertEquals(DownloadFormat.Opus, saved.downloadFormat)
            assertEquals(128, saved.downloadBitRate)
            // The manual offline mode comes back in the new process: the core does not store it, the app sends it at the start.
            assertTrue(saved.manualOffline)
            compose.waitUntil(WAIT_MS) { app.core.offline.value.kind == OfflineKindView.MANUAL }
            waitForText("Offline mode is on.")
            // The screens use the saved values: no tile "Artists", four columns, and the bar has Playlists and no Queue.
            assertFalse(shown("Artists"))
            val albumsX = compose.onNodeWithText("Albums").fetchSemanticsNode().positionInRoot.x
            val randomX = compose.onNodeWithText("Random").fetchSemanticsNode().positionInRoot.x
            assertEquals(albumsX, randomX, 1f)
            compose.waitUntil(WAIT_MS) { compose.onAllNodesWithContentDescription("Playlists").fetchSemanticsNodes().isNotEmpty() }
            assertTrue(compose.onAllNodesWithContentDescription("Queue").fetchSemanticsNodes().isEmpty())
        } finally {
            app.setWorkOffline(false)
            FakeServerSession.resetSettings()
            FakeServerSession.forget()
        }
    }

    private companion object {
        const val WAIT_MS = 60_000L
    }
}
