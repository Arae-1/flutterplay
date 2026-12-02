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

        // Feed a loud 1 kHz sine wave into the audio processor.
        val frames = 2048
        val buf = ByteBuffer.allocateDirect(frames * Float.SIZE_BYTES).order(ByteOrder.nativeOrder())
        for (n in 0 until frames) {
            buf.putFloat((0.8 * sin(2.0 * PI * 1000.0 * n / 48_000.0)).toFloat())
        }
        buf.flip()
        processor.queueInput(buf)

        // Step at t = 1_000 ms: snapshot is ingested at 1_000 ms, delayed by 100 ms -> not visible yet.
        val t0 = 1_000_000_000L
        assertTrue(controller.stepFrame(t0))
        val tick0 = controller.frameTick.value
        assertTrue(tick0 > 0L)
        assertEquals(0f, controller.renderState.bars.max(), 1e-5f)

        // Step at t = 1_050 ms (only 50 ms elapsed < 100 ms syncOffset): still waiting.
        assertTrue(controller.stepFrame(t0 + 50_000_000L))
        assertEquals(0f, controller.renderState.bars.max(), 1e-5f)

        // Step at t = 1_100 ms (100 ms elapsed == syncOffset): delayed snapshot arrives!
        assertTrue(controller.stepFrame(t0 + 100_000_000L))
        assertTrue(controller.frameTick.value > tick0)
        assertTrue("Expected non-zero bars after syncOffsetMs", controller.renderState.bars.max() > 0.2f)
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
