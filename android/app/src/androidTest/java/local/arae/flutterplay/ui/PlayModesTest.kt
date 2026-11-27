// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui

import android.accessibilityservice.AccessibilityService
import androidx.compose.ui.test.click
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isPopup
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.percentOffset
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTouchInput
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import local.arae.flutterplay.MainActivity
import local.arae.flutterplay.core.RepeatView
import local.arae.flutterplay.core.ShuffleStyleView
import local.arae.flutterplay.data.FakeServerSession
import local.arae.flutterplay.ui.player.PILL_TAG
import local.arae.flutterplay.ui.player.PlayModeTags
import local.arae.flutterplay.ui.player.PlayerTags
import local.arae.flutterplay.ui.settings.PlayModeSettingsTags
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
 * The play modes through the screens (ANDROID_DESIGN.md, section 7.10.1): each control changes the core, and the core changes the next song as
 * its rules say. The server shall run as for `PlaybackTest` (`--stream-seconds 30`). A song ends when the test seeks to its end: the fake songs
 * have a longer length in the library than the stream has, so a seek to the end of the length ends the stream (as in `ReplayGainTest`).
 *
 * The fake server answers "random songs" with the last songs of its library, last first (`s99-9-2`, `s99-9-1`, ...). It answers
 * "similar songs" the same way while the control field `similarSongsAvailable` is true, and with an empty list otherwise.
 */
@RunWith(AndroidJUnit4::class)
class PlayModesTest {
    @get:Rule
    val compose = createEmptyComposeRule()

    private var scenario: ActivityScenario<MainActivity>? = null
    private val core get() = FakeServerSession.core
    private val app get() = FakeServerSession.app
    private val settings get() = app.settings.settings.value!!

    @Before
    fun setUp() {
        assumeNotNull(FakeServerSession.serverUrl)
        InstrumentationRegistry.getInstrumentation().let {
            it.uiAutomation.grantRuntimePermission(it.targetContext.packageName, "android.permission.POST_NOTIFICATIONS")
        }
        FakeServerSession.signInAndSync()
        scenario = ActivityScenario.launch(MainActivity::class.java)
        waitUntil { shown("Albums") }
    }

    @After
    fun tearDown() {
        scenario?.close()
        if (FakeServerSession.serverUrl != null) {
            core.library.queueClear()
            FakeServerSession.resetSettings()
            FakeServerSession.resetPlayerModes()
            FakeServerSession.forget()
        }
    }

    private fun shown(text: String) = compose.onAllNodesWithText(text).fetchSemanticsNodes().isNotEmpty()

    private fun tagged(tag: String) = compose.onAllNodes(hasTestTag(tag)).fetchSemanticsNodes().isNotEmpty()

    /** Wait for the condition. A time-out names the state of the player, so that a failure shows what the core did. */
    private fun waitUntil(condition: () -> Boolean) {
        try {
            compose.waitUntil(WAIT_MS, condition)
        } catch (e: Throwable) {
            throw AssertionError("${e.message}; player ${core.player.value}; queue ${core.queue.value.map { it.song.id }}", e)
        }
    }

    private fun click(text: String) {
        waitUntil { shown(text) }
        compose.onAllNodesWithText(text)[0].performClick()
    }

    /** An entry of a menu. The text can also be on the screen below (Home has the section "Random albums"), so the entry is the one in the popup. */
    private fun clickMenu(text: String) {
        val entry = hasText(text) and hasAnyAncestor(isPopup())
        waitUntil { compose.onAllNodes(entry).fetchSemanticsNodes().isNotEmpty() }
        compose.onAllNodes(entry)[0].performClick()
    }

    private fun clickTag(tag: String) {
        waitUntil { tagged(tag) }
        compose.onNodeWithTag(tag).performScrollTo().performClick()
    }

    private fun systemBack() {
        InstrumentationRegistry.getInstrumentation().uiAutomation.performGlobalAction(AccessibilityService.GLOBAL_ACTION_BACK)
        compose.waitForIdle()
    }

    private fun play(vararg songIds: String) {
        core.library.playSongs(songIds.toList(), 0u)
        waitUntil { core.queue.value.size == songIds.size && core.player.value?.playing == true }
    }

    private fun openPlayer() {
        compose.onNodeWithTag(PILL_TAG).performTouchInput { click(percentOffset(0.35f, 0.5f)) }
        waitUntil { tagged(PlayerTags.Screen) }
    }

    private fun openSheet() {
        openPlayer()
        waitUntil { compose.onAllNodes(hasContentDescription("More options")).fetchSemanticsNodes().isNotEmpty() }
        compose.onAllNodesWithContentDescription("More options")[0].performClick()
        waitUntil { shown("Rating") }
    }

    private fun closeSheet() {
        // A menu that is open takes the first back.
        repeat(CLOSE_TRIES) { if (shown("Rating")) systemBack() }
        waitUntil { !shown("Rating") }
    }

    /** Let the song that plays end: seek to the end of its length. The stream is shorter, so the player ends the song. */
    private fun endSong() {
        waitUntil { (core.player.value?.durationMs ?: 0L) >= MIN_DURATION_MS }
        core.seek(checkNotNull(core.player.value).durationMs - END_MARGIN_MS)
    }

    private fun nowPlayingCalls(songId: String) = FakeServerSession.serverScrobbles().count { !it.submission && it.songId == songId }

    private fun orderedSongIds(): List<String> {
        val byEntry = core.queue.value.associate { it.entryId to it.song.id }
        val order = listOf(checkNotNull(core.player.value).currentEntryId) + core.upNext.value
        return order.map { checkNotNull(byEntry[it]) }
    }

    private fun albumOf(songId: String) = songId.substringBeforeLast('-')

    @Test
    fun stopAfterSongStopsAtTheEndOfTheSongAndTheNextSongWaits() {
        play("s0-0-0", "s0-0-1", "s0-0-2")
        // The songs of the fake server are 30 seconds long. A paused song cannot end while the test works on the screens.
        core.library.pause()
        waitUntil { core.player.value?.playing == false }
        openSheet()
        clickTag(PlayModeTags.StopAfterSong)
        waitUntil { core.player.value?.stopAfterCurrent == true }
        closeSheet()
        // The mode shows as a chip. A tap on the chip turns it off, and a tap on the row turns it on again.
        waitUntil { tagged(PlayModeTags.StopChip) }
        compose.onNodeWithTag(PlayModeTags.StopChip).performScrollTo().performClick()
        waitUntil { core.player.value?.stopAfterCurrent == false && !tagged(PlayModeTags.StopChip) }
        core.library.setStopAfterCurrent(true)
        waitUntil { core.player.value?.stopAfterCurrent == true && tagged(PlayModeTags.StopChip) }

        core.library.resume()
        waitUntil { core.player.value?.playing == true }
        endSong()
        // The playback stops, the flag ends, and the queue moves to the next song without a play of it.
        waitUntil { core.player.value?.playing == false && core.player.value?.queueIndex == 1u && core.player.value?.stopAfterCurrent == false }
        waitUntil { !tagged(PlayModeTags.StopChip) }
        Thread.sleep(SETTLE_MS)
        assertFalse(core.player.value?.playing == true)
        assertEquals(1u, core.player.value?.queueIndex)
        assertEquals(0, nowPlayingCalls("s0-0-1"))
        // The play key plays the next song.
        core.library.resume()
        waitUntil { core.player.value?.playing == true && core.player.value?.queueIndex == 1u }
    }

    @Test
    fun theRepeatCountPlaysTheSongAgainThatManyTimesAndThenGoesOn() {
        play("s0-0-0", "s0-0-1")
        openSheet()
        // Off, All, One.
        compose.onAllNodesWithText("Repeat")[0].performClick()
        compose.onAllNodesWithText("Repeat")[0].performClick()
        waitUntil { core.player.value?.repeat == RepeatView.ONE }
        clickTag(PlayModeTags.RepeatCount)
        clickMenu("2 times")
        waitUntil { core.player.value?.repeatCount == 2 && settings.playModes.repeatCount == 2 }
        closeSheet()
        waitUntil { shown("Repeat 2x") }

        // The song plays 3 times: the first play and 2 repeats. Then the queue goes on, and the mode "One" ends.
        var plays = 1
        waitUntil { nowPlayingCalls("s0-0-0") == plays }
        while (core.player.value?.queueIndex == 0u && plays < MAX_PLAYS) {
            endSong()
            waitUntil { core.player.value?.queueIndex == 1u || nowPlayingCalls("s0-0-0") > plays }
            if (core.player.value?.queueIndex == 0u) plays++
        }
        assertEquals(3, plays)
        waitUntil { core.player.value?.queueIndex == 1u && core.player.value?.repeat == RepeatView.OFF }
        assertEquals(3, nowPlayingCalls("s0-0-0"))
        waitUntil { !shown("Repeat 2x") }
    }

    @Test
    fun randomAlbumsKeepTheSongsOfAnAlbumTogether() {
        val ids = (0 until 4).flatMap { album -> (0 until 3).map { song -> "s0-$album-$song" } }
        play(*ids.toTypedArray())
        openSheet()
        click("Shuffle")
        waitUntil { core.player.value?.shuffle == true }
        clickTag(PlayModeTags.ShuffleStyle)
        clickMenu("Random albums")
        waitUntil { core.player.value?.shuffleStyle == ShuffleStyleView.BY_ALBUM && settings.playModes.shuffleStyle.name == "ByAlbum" }
        waitUntil { core.upNext.value.size == ids.size - 1 }
        val order = orderedSongIds()
        assertEquals(ids.sorted(), order.sorted())
        // Each album is one run, and the songs of an album keep the album order.
        // The core plays the current song first. The rest of its album comes with the albums that follow.
        val runs = order.drop(1).fold(emptyList<String>()) { runs, id -> if (runs.lastOrNull() == albumOf(id)) runs else runs + albumOf(id) }
        assertEquals("each album is one run: $order", 4, runs.size)
        for (album in runs) {
            val songs = order.drop(1).filter { albumOf(it) == album }
            assertEquals(songs.sorted(), songs)
        }
        closeSheet()
        waitUntil { shown("Albums shuffle") }

        core.library.next()
        waitUntil { orderedSongIds().first() == order[1] }
    }

    @Test
    fun weightedShuffleKeepsAllSongsAndShowsItsChip() {
        val ids = (0 until 12).map { "s0-${it / 3}-${it % 3}" }
        play(*ids.toTypedArray())
        openSheet()
        click("Shuffle")
        waitUntil { core.player.value?.shuffle == true }
        clickTag(PlayModeTags.ShuffleStyle)
        clickMenu("Weighted")
        waitUntil { core.player.value?.shuffleStyle == ShuffleStyleView.WEIGHTED && core.upNext.value.size == ids.size - 1 }
        assertEquals(ids.sorted(), orderedSongIds().sorted())
        closeSheet()
        waitUntil { shown("Weighted shuffle") }
        // The chip opens a menu of the styles. The style "Random songs" has no chip.
        compose.onNodeWithTag(PlayModeTags.ShuffleChip).performScrollTo().performClick()
        clickMenu("Random songs")
        waitUntil { core.player.value?.shuffleStyle == ShuffleStyleView.RANDOM && !tagged(PlayModeTags.ShuffleChip) }
    }

    @Test
    fun addSimilarAtTheEndContinuesWithSongsOfTheServer() {
        play("s0-0-0", "s0-0-1")
        core.library.pause()
        waitUntil { core.player.value?.playing == false }
        openSheet()
        clickTag(PlayModeTags.AutoContinue)
        waitUntil { core.player.value?.autoContinue == true && settings.playModes.autoContinue }
        closeSheet()
        waitUntil { tagged(PlayModeTags.AutoContinueChip) }

        core.library.resume()
        waitUntil { core.player.value?.playing == true }
        endSong()
        waitUntil { core.player.value?.queueIndex == 1u }
        waitUntil { (core.player.value?.durationMs ?: 0L) >= MIN_DURATION_MS && (core.player.value?.positionMs ?: 0L) < SETTLE_MS }
        endSong()
        // The core adds the songs that the server gives (here: the last songs of the library) and plays the first of them.
        waitUntil { core.queue.value.size > 2 && (core.player.value?.queueIndex ?: 0u) >= 2u && core.player.value?.playing == true }
        assertEquals("s99-9-2", core.queue.value[2].song.id)

        compose.onNodeWithTag(PlayModeTags.AutoContinueChip).performScrollTo().performClick()
        waitUntil { core.player.value?.autoContinue == false && !settings.playModes.autoContinue }
    }

    @Test
    fun playSimilarReplacesTheQueueWithTheSongFirst() {
        FakeServerSession.control("""{"similarSongsAvailable":true}""")
        play("s0-0-1")
        openSheet()
        clickTag(PlayModeTags.PlaySimilar)
        waitUntil { core.queue.value.size > 2 && core.player.value?.playing == true }
        assertEquals("s0-0-1", core.queue.value[0].song.id)
        assertEquals("s99-9-2", core.queue.value[1].song.id)
        assertEquals(0u, core.player.value?.queueIndex)
    }

    @Test
    fun playSimilarWithNoSimilarSongsGivesAMessageAndKeepsTheQueue() {
        play("s0-0-1", "s0-0-2")
        openSheet()
        clickTag(PlayModeTags.PlaySimilar)
        waitUntil { shown("No similar songs") }
        assertEquals(listOf("s0-0-1", "s0-0-2"), core.queue.value.map { it.song.id })
    }

    @Test
    fun theMenuOfASongHasPlaySimilar() {
        FakeServerSession.control("""{"similarSongsAvailable":true}""")
        click("Albums")
        click("Album 0000-0")
        waitUntil { shown("Song 0000-0-00") }
        // The first "More options" is the menu on the cover. The song rows follow it.
        waitUntil { compose.onAllNodesWithContentDescription("More options").fetchSemanticsNodes().size > 1 }
        compose.onAllNodesWithContentDescription("More options")[1].performClick()
        click("Play similar")
        waitUntil { core.queue.value.size > 2 && core.player.value?.playing == true }
        assertEquals("s0-0-0", core.queue.value[0].song.id)
        assertEquals("s99-9-2", core.queue.value[1].song.id)
    }

    @Test
    fun theQueueScreenShowsTheModesAndOpensTheSheet() {
        play("s0-0-0", "s0-0-1", "s0-0-2")
        compose.onAllNodesWithContentDescription("Queue")[0].performClick()
        waitUntil { shown("Up next") }
        // No mode is on, so there is no chip.
        assertFalse(tagged(PlayModeTags.StopChip) || tagged(PlayModeTags.AutoContinueChip) || tagged(PlayModeTags.RepeatChip))
        clickTag(PlayModeTags.QueueButton)
        waitUntil { tagged(PlayModeTags.Sheet) }
        clickTag(PlayModeTags.StopAfterSong)
        clickTag(PlayModeTags.AutoContinue)
        waitUntil { core.player.value?.stopAfterCurrent == true && core.player.value?.autoContinue == true }
        systemBack()
        waitUntil { !tagged(PlayModeTags.Sheet) && tagged(PlayModeTags.StopChip) && tagged(PlayModeTags.AutoContinueChip) }
        // The chips turn the modes off.
        compose.onNodeWithTag(PlayModeTags.StopChip).performScrollTo().performClick()
        compose.onNodeWithTag(PlayModeTags.AutoContinueChip).performScrollTo().performClick()
        waitUntil { core.player.value?.stopAfterCurrent == false && core.player.value?.autoContinue == false }
        waitUntil { !tagged(PlayModeTags.StopChip) && !tagged(PlayModeTags.AutoContinueChip) }
    }

    @Test
    fun pitchCorrectionOffMakesThePitchFollowTheSpeed() {
        play("s0-0-0")
        core.library.setSpeed(1.5)
        waitUntil { core.player.value?.speed == 1.5 }
        assertEquals(1f, exoPitch(), 0f)
        assertTrue(core.player.value?.pitchCorrection == true)
        compose.onAllNodesWithContentDescription("Settings")[0].performClick()
        click("Playback")
        clickTag(PlayModeSettingsTags.PitchCorrection)
        waitUntil { core.player.value?.pitchCorrection == false && !settings.playModes.pitchCorrection }
        waitUntil { exoPitch() == 1.5f }
        clickTag(PlayModeSettingsTags.PitchCorrection)
        waitUntil { core.player.value?.pitchCorrection == true && exoPitch() == 1f }
    }

    /** The pitch of the player. The player lives on the main thread. */
    private fun exoPitch(): Float {
        var pitch = 0f
        InstrumentationRegistry.getInstrumentation().runOnMainSync { pitch = app.audio.player().playbackParameters.pitch }
        return pitch
    }

    @Test
    fun theSettingsRowsSetTheModesOfTheCore() {
        compose.onAllNodesWithContentDescription("Settings")[0].performClick()
        click("Playback")
        clickTag(PlayModeSettingsTags.ShuffleStyle)
        clickMenu("Random albums")
        clickTag(PlayModeSettingsTags.RepeatCount)
        click("5 times")
        clickTag(PlayModeSettingsTags.AutoContinue)
        waitUntil {
            core.player.value?.let { it.shuffleStyle == ShuffleStyleView.BY_ALBUM && it.repeatCount == 5 && it.autoContinue } == true
        }
        assertEquals(5, settings.playModes.repeatCount)
        assertTrue(settings.playModes.autoContinue)
    }

    private companion object {
        const val WAIT_MS = 60_000L
        const val MIN_DURATION_MS = 60_000L
        const val END_MARGIN_MS = 1_500L
        const val SETTLE_MS = 2_000L
        const val MAX_PLAYS = 6
        const val CLOSE_TRIES = 3
    }
}
