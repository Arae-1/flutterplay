// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.playback

import androidx.test.ext.junit.runners.AndroidJUnit4
import kotlin.math.log10
import kotlinx.coroutines.runBlocking
import local.arae.flutterplay.data.FakeServerSession
import local.arae.flutterplay.data.ReplayGainMode
import local.arae.flutterplay.data.ReplayGainSettings
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeNotNull
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith

/**
 * ReplayGain from the tags of the fake server to the audio that ExoPlayer plays (ANDROID_ARCHITECTURE.md, section 6.4). The settings go
 * through the app (DataStore, then the core), as the screens do. The core chooses the gain of the song, and `ExoAudioPlayer` applies it.
 * The test reads `appliedGainDb` of the player.
 *
 * The fake server gives the song `s<artist>-<album>-<song>` the track gain `-4.5 - song`, the album gain `-6.0 - album`, the track peak
 * `0.8 + 0.05 * song`, and the album peak `0.95` (`FakeNavidrome::replayGainOf`). The server shall run with `--stream-seconds 30` (the songs of the playback tests).
 */
@RunWith(AndroidJUnit4::class)
class ReplayGainTest {
    private val app get() = FakeServerSession.app
    private val core get() = FakeServerSession.core

    @Before
    fun setUp() {
        assumeNotNull(FakeServerSession.serverUrl)
        FakeServerSession.signInAndSync()
    }

    @After
    fun tearDown() {
        if (FakeServerSession.serverUrl != null) {
            core.library.queueClear()
            FakeServerSession.resetSettings()
            FakeServerSession.forget()
        }
    }

    private fun options(settings: ReplayGainSettings) = runBlocking { app.settings.update { it.copy(replayGain = settings) }.join() }

    private fun trackGain(song: Int) = -4.5 - song

    private fun trackPeak(song: Int) = 0.8 + 0.05 * song

    private fun limit(peak: Double) = -20.0 * log10(peak)

    private fun waitForGain(expected: Double) {
        val end = System.currentTimeMillis() + WAIT_MS
        while (System.currentTimeMillis() < end) {
            if (kotlin.math.abs(app.audio.appliedGainDb - expected) < TOLERANCE) return
            Thread.sleep(POLL_MS)
        }
        assertEquals("the gain that the player applies", expected, app.audio.appliedGainDb, TOLERANCE)
    }

    private fun play(vararg songIds: String) {
        core.library.playSongs(songIds.toList(), 0u)
        val end = System.currentTimeMillis() + WAIT_MS
        while (core.player.value?.playing != true && System.currentTimeMillis() < end) Thread.sleep(POLL_MS)
        assertTrue("the song plays", core.player.value?.playing == true)
    }

    @Test
    fun theGainOfThePlayerFollowsTheModeAndTheTagsOfTheSong() {
        options(ReplayGainSettings(ReplayGainMode.Off))
        play("s0-0-1")
        waitForGain(0.0)

        // The mode changes while the song plays: the core sets the gain of the file that plays, with no new load.
        options(ReplayGainSettings(ReplayGainMode.Track))
        waitForGain(trackGain(1))

        options(ReplayGainSettings(ReplayGainMode.Album))
        waitForGain(-6.0)

        // The preamp raises the gain, and the peak holds it back while the clipping rule is on.
        options(ReplayGainSettings(ReplayGainMode.Track, preampDb = 10f))
        waitForGain(limit(trackPeak(1)))
        options(ReplayGainSettings(ReplayGainMode.Track, preampDb = 10f, preventClipping = false))
        waitForGain(trackGain(1) + 10.0)

        options(ReplayGainSettings(ReplayGainMode.Off))
        waitForGain(0.0)
    }

    @Test
    fun theGainChangesWithTheSongAtAGaplessTransition() {
        options(ReplayGainSettings(ReplayGainMode.Track))
        play("s0-0-0", "s0-0-1")
        waitForGain(trackGain(0))
        // Skip to 3 seconds before the end. The next file starts without a gap, and the gain follows it.
        val end = System.currentTimeMillis() + WAIT_MS
        while ((core.player.value?.durationMs ?: 0L) < MIN_DURATION_MS && System.currentTimeMillis() < end) Thread.sleep(POLL_MS)
        val duration = checkNotNull(core.player.value).durationMs
        assertTrue("the duration of the song is known", duration >= MIN_DURATION_MS)
        core.seek(duration - 3_000)
        waitForGain(trackGain(1))
        assertEquals(1u, core.player.value?.queueIndex)
    }

    @Test
    fun theAudioPassesThroughTheGainProcessor() {
        options(ReplayGainSettings(ReplayGainMode.Track))
        val before = app.audio.gainProcessedBytes
        play("s0-0-0")
        val end = System.currentTimeMillis() + WAIT_MS
        while (app.audio.gainProcessedBytes - before < MIN_BYTES && System.currentTimeMillis() < end) Thread.sleep(POLL_MS)
        assertTrue("the audio goes through the processor", app.audio.gainProcessedBytes - before >= MIN_BYTES)
    }

    private companion object {
        const val WAIT_MS = 30_000L
        const val POLL_MS = 50L
        const val TOLERANCE = 1e-6
        const val MIN_BYTES = 100_000L
        const val MIN_DURATION_MS = 60_000L
    }
}
