// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.playback

import androidx.media3.common.C
import androidx.media3.common.audio.AudioProcessor.AudioFormat
import androidx.media3.common.audio.AudioProcessor.StreamMetadata
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runTest
import local.arae.flutterplay.data.VisualiserSettings
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.math.PI
import kotlin.math.sin

@OptIn(ExperimentalCoroutinesApi::class)
class VisualiserControllerTest {
    @Test
    fun refcountedWatchersDoNotCancelEachOtherOut() = runTest {
        val processor = AnalysisAudioProcessor()
        val settingsFlow = MutableStateFlow(VisualiserSettings(enabled = true))
        val playingFlow = MutableStateFlow(true)
        val scope = TestScope(StandardTestDispatcher(testScheduler))
        val controller = VisualiserController(
            processors = listOf(processor),
            settingsFlow = settingsFlow,
            playingFlow = playingFlow,
            settingsRepo = null,
            scope = scope,
        )
        controller.start()
        scope.advanceUntilIdle()

        assertFalse(processor.enabled)
        assertFalse(controller.isActive.value)

        // Two overlapping surfaces attach (e.g. sheet backdrop + cover visualiser).
        controller.addWatcher()
        controller.addWatcher()
        scope.advanceUntilIdle()
        assertEquals(2, controller.watcherCount)
        assertTrue(processor.enabled)
        assertTrue(controller.isActive.value)

        // One surface disposes (e.g. AnimatedVisibility exit): processor must remain enabled!
        controller.removeWatcher()
        scope.advanceUntilIdle()
        assertEquals(1, controller.watcherCount)
        assertTrue(processor.enabled)
        assertTrue(controller.isActive.value)

        // Last surface disposes: processor turns off.
        controller.removeWatcher()
        scope.advanceUntilIdle()
        assertEquals(0, controller.watcherCount)
        assertFalse(processor.enabled)
        assertFalse(controller.isActive.value)

        // Extra removeWatcher never underflows.
        controller.removeWatcher()
        assertEquals(0, controller.watcherCount)
    }

    @Test
    fun syncOffsetDelaysAudioSnapshotsUntilOffsetElapses() = runTest {
        val processor = AnalysisAudioProcessor()
        processor.configure(AudioFormat(48_000, 1, C.ENCODING_PCM_FLOAT))
        processor.flush(StreamMetadata.DEFAULT)

        val settingsFlow = MutableStateFlow(
            VisualiserSettings(enabled = true, syncOffsetMs = 100, barCount = 32, highRefresh = true),
        )
        val playingFlow = MutableStateFlow(true)
        val scope = TestScope(StandardTestDispatcher(testScheduler))
        val controller = VisualiserController(
            processors = listOf(processor),
            settingsFlow = settingsFlow,
            playingFlow = playingFlow,
            settingsRepo = null,
            scope = scope,
        )
        controller.start()
        controller.addWatcher()
        scope.advanceUntilIdle()
        assertTrue(processor.enabled)

        // Feed a quiet 1 kHz sine wave into the audio processor.
        val frames = AnalysisAudioProcessor.HOP_SIZE * 2
        val quietBuf = ByteBuffer.allocateDirect(frames * Float.SIZE_BYTES).order(ByteOrder.nativeOrder())
        for (n in 0 until frames) {
            quietBuf.putFloat((0.02 * sin(2.0 * PI * 1000.0 * n / 48_000.0)).toFloat())
        }
        quietBuf.flip()
        processor.queueInput(quietBuf)

        // Step at t = 1_000 ms: fallback uses oldest buffered snapshot immediately on startup instead of dropping to zero.
        val t0 = 1_000_000_000L
        assertTrue(controller.stepFrame(t0))
        val tick0 = controller.frameTick.value
        assertTrue(tick0 > 0L)
        val initialMax = controller.renderState.bars.max()
        assertTrue("Expected non-zero bars on startup via oldest-slot fallback", initialMax > 0.05f)

        // At t = 1_020 ms, feed a much louder burst.
        val loudBuf = ByteBuffer.allocateDirect(frames * Float.SIZE_BYTES).order(ByteOrder.nativeOrder())
        for (n in 0 until frames) {
            loudBuf.putFloat((0.9 * sin(2.0 * PI * 1000.0 * n / 48_000.0)).toFloat())
        }
        loudBuf.flip()
        processor.queueInput(loudBuf)

        // Step at t = 1_050 ms (target = 950 ms < t0 + 20 ms): still holds oldest quiet snapshot, not the loud one.
        assertTrue(controller.stepFrame(t0 + 50_000_000L))
        val midMax = controller.renderState.bars.max()
        assertTrue("Loud burst should still be delayed at +50 ms (got $midMax)", midMax < initialMax + 0.15f)

        // Step at t = 1_120 ms (target = 1_020 ms): loud snapshot arrives!
        assertTrue(controller.stepFrame(t0 + 120_000_000L))
        assertTrue(controller.frameTick.value > tick0)
        assertTrue("Expected loud bars after syncOffsetMs (got ${controller.renderState.bars.max()})", controller.renderState.bars.max() > midMax + 0.25f)
    }

    @Test
    fun audioDelayRingFallsBackToOldestWhenAllSlotsNewer() {
        val ring = AudioDelayRing(capacity = 8)
        val outBandDb = FloatArray(SpectrumAnalyzer.BANDS)
        val outScope = FloatArray(AnalysisAudioProcessor.SCOPE_SAMPLES)
        val outMeta = AnalysisAudioProcessor.SnapshotMeta()

        assertEquals(AudioDelayRing.NO_SNAPSHOT, ring.readAtOrBefore(1_000_000_000L, outBandDb, outScope, outMeta))

        val band1 = FloatArray(SpectrumAnalyzer.BANDS) { -25f }
        val band2 = FloatArray(SpectrumAnalyzer.BANDS) { -8f }
        val scope = FloatArray(AnalysisAudioProcessor.SCOPE_SAMPLES)
        ring.push(1_000_000_000L, band1, scope, leftDb = -20f, rightDb = -20f, minSample = -0.1f, maxSample = 0.1f)
        ring.push(1_020_000_000L, band2, scope, leftDb = -6f, rightDb = -6f, minSample = -0.8f, maxSample = 0.8f)

        // Target before all buffered slots: falls back to oldest slot (1_000 ms).
        val fallbackTs = ring.readAtOrBefore(900_000_000L, outBandDb, outScope, outMeta)
        assertEquals(1_000_000_000L, fallbackTs)
        assertEquals(-20f, outMeta.leftDb, 1e-5f)
        assertEquals(-25f, outBandDb[0], 1e-5f)

        // Target at/after second slot: returns newest slot <= target (1_020 ms).
        val exactTs = ring.readAtOrBefore(1_020_000_000L, outBandDb, outScope, outMeta)
        assertEquals(1_020_000_000L, exactTs)
        assertEquals(-6f, outMeta.leftDb, 1e-5f)
        assertEquals(-8f, outBandDb[0], 1e-5f)
    }

    @Test
    fun controllerDrainsBurstHopsWithHopSpacedTimestamps() = runTest {
        val processor = AnalysisAudioProcessor()
        processor.configure(AudioFormat(48_000, 1, C.ENCODING_PCM_FLOAT))
        processor.flush(StreamMetadata.DEFAULT)

        val settingsFlow = MutableStateFlow(
            VisualiserSettings(enabled = true, syncOffsetMs = 40, barCount = 32, highRefresh = true),
        )
        val playingFlow = MutableStateFlow(true)
        val scope = TestScope(StandardTestDispatcher(testScheduler))
        val controller = VisualiserController(
            processors = listOf(processor),
            settingsFlow = settingsFlow,
            playingFlow = playingFlow,
            settingsRepo = null,
            scope = scope,
        )
        controller.start()
        controller.addWatcher()
        scope.advanceUntilIdle()

        // Queue 4 hops in one burst: first 3 quiet, 4th loud.
        val hop = AnalysisAudioProcessor.HOP_SIZE
        val buf = ByteBuffer.allocateDirect(hop * 4 * Float.SIZE_BYTES).order(ByteOrder.nativeOrder())
        for (h in 0 until 4) {
            val amp = if (h < 3) 0.02f else 0.85f
            for (n in 0 until hop) {
                buf.putFloat((amp * sin(2.0 * PI * 1000.0 * n / 48_000.0)).toFloat())
            }
        }
        buf.flip()
        processor.queueInput(buf)

        val t0 = 1_000_000_000L
        assertTrue(controller.stepFrame(t0))
        val atT0 = controller.renderState.bars.max()
        // At t0, target = t0 - 40ms. Burst spans [t0 - 3*10.67ms, t0] = [t0 - 32ms, t0], so oldest is quiet hop 0.
        assertTrue("Expected quiet oldest hop at t0, got $atT0", atT0 < 0.35f)

        // At t0 + 40ms, target = t0, which matches the 4th (loud) hop!
        assertTrue(controller.stepFrame(t0 + 40_000_000L))
        val atT40 = controller.renderState.bars.max()
        assertTrue("Expected loud 4th hop to arrive by t0 + 40ms (atT0=$atT0, atT40=$atT40)", atT40 > atT0 + 0.25f)
    }

    @Test
    fun previewWatcherAnimatesSyntheticDemoWhenPausedAndRespectsThrottling() = runTest {
        val processor = AnalysisAudioProcessor()
        val settingsFlow = MutableStateFlow(VisualiserSettings(enabled = false, highRefresh = false))
        val playingFlow = MutableStateFlow(false)
        val scope = TestScope(StandardTestDispatcher(testScheduler))
        val controller = VisualiserController(
            processors = listOf(processor),
            settingsFlow = settingsFlow,
            playingFlow = playingFlow,
            settingsRepo = null,
            scope = scope,
        )
        controller.start()
        controller.addPreviewWatcher()
        scope.advanceUntilIdle()

        assertTrue(controller.isActive.value)
        assertFalse("Processor stays off while paused", processor.enabled)

        val t0 = 1_000_000_000L
        assertTrue(controller.stepFrame(t0, isPreview = true))
        val tick1 = controller.frameTick.value
        assertTrue(controller.renderState.bars.max() > 0.05f)

        // Low refresh mode (~30 Hz = 33.3 ms): stepping 10 ms later is throttled.
        assertFalse(controller.stepFrame(t0 + 10_000_000L, isPreview = true))
        assertEquals(tick1, controller.frameTick.value)

        // Stepping 40 ms later advances.
        assertTrue(controller.stepFrame(t0 + 40_000_000L, isPreview = true))
        assertEquals(tick1 + 1L, controller.frameTick.value)

        // Reduced motion throttles to 250 ms (4 Hz).
        controller.setReducedMotion(true)
        assertFalse(controller.stepFrame(t0 + 140_000_000L, isPreview = true))
        assertTrue(controller.stepFrame(t0 + 300_000_000L, isPreview = true))

        controller.removePreviewWatcher()
        scope.advanceUntilIdle()
        assertFalse(controller.isActive.value)
    }
}
