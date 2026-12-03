// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.playback

import androidx.media3.common.C
import androidx.media3.common.audio.AudioProcessor.AudioFormat
import androidx.media3.common.audio.AudioProcessor.StreamMetadata
import local.arae.flutterplay.data.VisualiserPresets
import local.arae.flutterplay.data.VisualiserSettings
import local.arae.flutterplay.data.VisualiserStyle
import local.arae.flutterplay.data.VisualiserSymmetry
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.math.PI
import kotlin.math.sin

class SpectrumAnalyzerTest {
    @Test
    fun bandFrequenciesAreLogarithmicallySpacedAcross64Bands() {
        assertEquals(64, SpectrumAnalyzer.BANDS)
        assertTrue(SpectrumAnalyzer.bandFrequency(0) > SpectrumAnalyzer.LOW_HZ)
        assertTrue(SpectrumAnalyzer.bandFrequency(SpectrumAnalyzer.BANDS - 1) < SpectrumAnalyzer.HIGH_HZ)
        val ratio0 = SpectrumAnalyzer.bandFrequency(1) / SpectrumAnalyzer.bandFrequency(0)
        val ratio30 = SpectrumAnalyzer.bandFrequency(31) / SpectrumAnalyzer.bandFrequency(30)
        assertEquals(ratio0, ratio30, 1e-6)
    }

    @Test
    fun heightFromDbMapsFloorCeilingSensitivityAndTilt() {
        assertEquals(0f, SpectrumAnalyzer.heightFromDb(SpectrumAnalyzer.FLOOR_DB), 1e-6f)
        assertEquals(1f, SpectrumAnalyzer.heightFromDb(SpectrumAnalyzer.CEILING_DB), 1e-6f)
        assertEquals(
            0.5f,
            SpectrumAnalyzer.heightFromDb((SpectrumAnalyzer.FLOOR_DB + SpectrumAnalyzer.CEILING_DB) / 2f),
            1e-6f,
        )
        assertEquals(0f, SpectrumAnalyzer.heightFromDb(Float.NaN), 1e-6f)
        assertEquals(1f, SpectrumAnalyzer.heightFromDb(-10f, sensitivityDb = 10f), 1e-6f)
        assertEquals(1f, SpectrumAnalyzer.heightFromDb(-10f, sensitivityDb = 0f, tiltDb = 6f), 1e-6f)
        assertTrue("Signals at -12 dB should leave headroom below 1.0", SpectrumAnalyzer.heightFromDb(-12f) < 0.95f)
    }

    @Test
    fun analyzerDetects1kHzTonePeakInExpectedBand() {
        val sampleRate = 48_000
        val analyzer = SpectrumAnalyzer(2048)
        analyzer.configure(sampleRate)

        val samples = FloatArray(2048) { n ->
            (0.5 * sin(2.0 * PI * 1000.0 * n / sampleRate)).toFloat()
        }
        val bandDb = FloatArray(SpectrumAnalyzer.BANDS)
        analyzer.analyze(samples, bandDb)

        val peakBand = bandDb.indices.maxBy { bandDb[it] }
        val peakFreq = SpectrumAnalyzer.bandFrequency(peakBand)
        assertTrue("Expected peak near 1000 Hz, got $peakFreq Hz (band $peakBand)", peakFreq in 850.0..1180.0)
        assertTrue("Expected peak > -15 dB, got ${bandDb[peakBand]}", bandDb[peakBand] > -15f)
        assertTrue("Expected distant band quieter than peak", bandDb[0] < bandDb[peakBand] - 20f)
    }

    @Test
    fun barSmootherAttacksReleasesPeakHoldsAndSnapsToZero() {
        val smoother = BarSmoother()
        assertTrue(smoother.isSilent())

        val loud = FloatArray(SpectrumAnalyzer.BANDS) { SpectrumAnalyzer.CEILING_DB }
        smoother.update(
            bandDb = loud,
            seconds = 0.05,
            attackMs = 20,
            releaseMs = 200,
            peakHoldMs = 400,
            peakFallSpeed = 1.0f,
            leftDb = SpectrumAnalyzer.CEILING_DB,
            rightDb = -40f,
        )
        val afterAttack = smoother.toList()
        val peakAfterAttack = smoother.peaksToList()[0]
        assertTrue(afterAttack[0] > 0.7f)
        assertEquals(afterAttack[0], peakAfterAttack, 1e-5f)
        assertTrue(smoother.leftLevel > smoother.rightLevel)

        // Release briefly: bar falls, but peak holds during peakHoldMs.
        val silent = FloatArray(SpectrumAnalyzer.BANDS) { SpectrumAnalyzer.SILENCE_DB }
        smoother.update(silent, seconds = 0.1, peakHoldMs = 400, peakFallSpeed = 1.0f)
        assertTrue(smoother.toList()[0] < afterAttack[0])
        assertEquals(peakAfterAttack, smoother.peaksToList()[0], 1e-5f)

        // After hold expires, peak falls and eventually snaps to zero.
        repeat(40) { smoother.fall(0.1, releaseMs = 150, peakHoldMs = 400, peakFallSpeed = 2.0f) }
        assertTrue(smoother.isSilent())
    }

    @Test
    fun barSmootherAppliesFrequencyTiltAndSymmetryAndResampling() {
        val smoother = BarSmoother()
        val flatMid = FloatArray(SpectrumAnalyzer.BANDS) { -42f }
        smoother.update(flatMid, seconds = 0.2, frequencyTiltDb = 10f, attackMs = 10)
        val tilted = smoother.toList()
        assertTrue("High band should be taller than low band with positive tilt", tilted.last() > tilted.first() + 0.1f)

        // Resample 64 -> 16 with each symmetry mode
        val outBars = FloatArray(16)
        val outPeaks = FloatArray(16)
        smoother.copyTo(outBars, outPeaks, 16, VisualiserSymmetry.None)
        assertTrue(outBars[15] > outBars[0])

        smoother.copyTo(outBars, outPeaks, 16, VisualiserSymmetry.Reversed)
        assertTrue(outBars[0] > outBars[15])

        smoother.copyTo(outBars, outPeaks, 16, VisualiserSymmetry.CenterOut)
        assertEquals(outBars[0], outBars[15], 1e-5f)
        assertTrue("Outer edges (treble) should be taller than center (bass)", outBars[0] > outBars[7])

        smoother.copyTo(outBars, outPeaks, 16, VisualiserSymmetry.EdgesIn)
        assertEquals(outBars[0], outBars[15], 1e-5f)
        assertTrue("Center (treble) should be taller than outer edges (bass)", outBars[7] > outBars[0])
    }

    @Test
    fun waveformBufferClampsMaintainsRingOrderAndCopiesZeroAlloc() {
        val buf = WaveformBuffer()
        assertTrue(buf.isSilent())
        buf.push(-2f, 2f)
        buf.push(0.5f, -0.5f)
        assertFalse(buf.isSilent())
        val mins = buf.minList()
        val maxs = buf.maxList()
        assertEquals(WaveformBuffer.COLUMNS, mins.size)
        assertEquals(-1f, mins[WaveformBuffer.COLUMNS - 2], 1e-6f)
        assertEquals(1f, maxs[WaveformBuffer.COLUMNS - 2], 1e-6f)
        assertEquals(-0.5f, mins[WaveformBuffer.COLUMNS - 1], 1e-6f)
        assertEquals(0.5f, maxs[WaveformBuffer.COLUMNS - 1], 1e-6f)

        val outMin = FloatArray(WaveformBuffer.COLUMNS)
        val outMax = FloatArray(WaveformBuffer.COLUMNS)
        buf.copyTo(outMin, outMax)
        assertEquals(-0.5f, outMin[WaveformBuffer.COLUMNS - 1], 1e-6f)
        assertEquals(0.5f, outMax[WaveformBuffer.COLUMNS - 1], 1e-6f)

        buf.reset()
        assertTrue(buf.isSilent())
    }

    @Test
    fun analysisProcessorCapturesStereoRmsAndZeroCrossingScope() {
        val processor = AnalysisAudioProcessor()
        processor.configure(AudioFormat(48_000, 2, C.ENCODING_PCM_FLOAT))
        processor.flush(StreamMetadata.DEFAULT)
        processor.enabled = true

        val frames = 2048
        val buf = ByteBuffer.allocateDirect(frames * 2 * Float.SIZE_BYTES).order(ByteOrder.nativeOrder())
        val expected = FloatArray(frames * 2)
        for (n in 0 until frames) {
            // Loud left channel (0.8), quieter right channel (0.1) at 500 Hz
            val wave = sin(2.0 * PI * 500.0 * n / 48_000.0).toFloat()
            val left = 0.8f * wave
            val right = 0.1f * wave
            expected[n * 2] = left
            expected[n * 2 + 1] = right
            buf.putFloat(left)
            buf.putFloat(right)
        }
        buf.flip()

        processor.queueInput(buf)
        val out = processor.output
        val actual = FloatArray(out.remaining() / Float.SIZE_BYTES) { out.getFloat() }
        assertArrayEquals(expected, actual, 1e-6f)

        val bandDb = FloatArray(SpectrumAnalyzer.BANDS)
        val scope = FloatArray(AnalysisAudioProcessor.SCOPE_SAMPLES)
        val snap = processor.readSnapshot(bandDb, scope)
        assertTrue(snap.sequence > 0L)
        assertTrue("Left channel should be significantly louder than right", snap.leftDb > snap.rightDb + 12f)
        assertTrue("Oscilloscope should start at a rising zero-crossing (scope[0] > 0)", scope[0] > 0f)
        assertTrue("Oscilloscope should contain full waveform", scope.max() > 0.3f && scope.min() < -0.3f)
    }

    @Test
    fun multiBinBandsPreserveHighFrequencyTransientPeaks() {
        val sampleRate = 48_000
        val analyzer = SpectrumAnalyzer(2048)
        analyzer.configure(sampleRate)

        val samples = FloatArray(2048) { n ->
            (0.5 * sin(2.0 * PI * 10_000.0 * n / sampleRate)).toFloat()
        }
        val bandDb = FloatArray(SpectrumAnalyzer.BANDS)
        analyzer.analyze(samples, bandDb)

        val peakBand = bandDb.indices.maxBy { bandDb[it] }
        val peakFreq = SpectrumAnalyzer.bandFrequency(peakBand)
        assertTrue("Expected peak near 10000 Hz, got $peakFreq Hz (band $peakBand)", peakFreq in 8500.0..11800.0)
        // 0.5 amplitude sine = -6 dBFS; 50/50 peak+mean blend loses at most ~3 dB vs peak bin, not ~13 dB from pure averaging.
        assertTrue("Expected multi-bin peak+mean blend > -12 dB, got ${bandDb[peakBand]}", bandDb[peakBand] > -12f)
    }

    @Test
    fun analysisProcessorDrainsQueuedBurstHopsInOrder() {
        assertEquals(512, AnalysisAudioProcessor.HOP_SIZE)
        val processor = AnalysisAudioProcessor()
        processor.configure(AudioFormat(48_000, 1, C.ENCODING_PCM_FLOAT))
        processor.flush(StreamMetadata.DEFAULT)
        processor.enabled = true

        assertEquals(48_000, processor.sampleRate)
        assertEquals((512L * 1_000_000_000L) / 48_000L, processor.hopDurationNanos)

        // Feed 4 hops in a single burst.
        val frames = AnalysisAudioProcessor.HOP_SIZE * 4
        val buf = ByteBuffer.allocateDirect(frames * Float.SIZE_BYTES).order(ByteOrder.nativeOrder())
        for (n in 0 until frames) {
            val amp = 0.2f + 0.15f * (n / AnalysisAudioProcessor.HOP_SIZE)
            buf.putFloat((amp * sin(2.0 * PI * 1000.0 * n / 48_000.0)).toFloat())
        }
        buf.flip()
        processor.queueInput(buf)

        assertEquals(4, processor.pendingSnapshotCount(-1L))
        val bandDb = FloatArray(SpectrumAnalyzer.BANDS)
        val scope = FloatArray(AnalysisAudioProcessor.SCOPE_SAMPLES)
        val meta = AnalysisAudioProcessor.SnapshotMeta()
        val seqs = mutableListOf<Long>()
        var lastSeq = -1L
        while (processor.readNextSnapshotInto(lastSeq, bandDb, scope, meta)) {
            seqs.add(meta.sequence)
            lastSeq = meta.sequence
        }
        assertEquals(listOf(1L, 2L, 3L, 4L), seqs)
        assertEquals(0, processor.pendingSnapshotCount(lastSeq))
    }

    @Test
    fun visualiserStylesPresetsAndClampingWork() {
        // Verify all 10 styles cycle cleanly back to Bars.
        var style = VisualiserStyle.Bars
        val seen = mutableSetOf<VisualiserStyle>()
        repeat(VisualiserStyle.entries.size) {
            seen.add(style)
            style = style.next()
        }
        assertEquals(10, seen.size)
        assertEquals(VisualiserStyle.Bars, style)

        assertEquals(12f, VisualiserSettings.limitedSensitivity(25f), 0f)
        assertEquals(-12f, VisualiserSettings.limitedSensitivity(-25f), 0f)
        assertEquals(0f, VisualiserSettings.limitedSensitivity(Float.NaN), 0f)
        assertEquals(12f, VisualiserSettings.limitedFrequencyTilt(20f), 0f)
        assertEquals(-6f, VisualiserSettings.limitedFrequencyTilt(-20f), 0f)
        assertEquals(0, VisualiserSettings.limitedBarCount(33))
        assertEquals(48, VisualiserSettings.limitedBarCount(48))

        // Built-in presets apply without wiping enabled/placements/customPresets.
        assertEquals(7, VisualiserPresets.builtIn.size)
        val base = VisualiserSettings(enabled = true, showInMiniPlayer = true, syncOffsetMs = 150)
        val retro = VisualiserPresets.byId("builtin:retro_led")!!
        val applied = base.applyPreset(retro)
        assertEquals(VisualiserStyle.SegmentedBars, applied.style)
        assertEquals(24, applied.barCount)
        assertTrue(applied.enabled)
        assertTrue(applied.showInMiniPlayer)
        assertEquals(150, applied.syncOffsetMs)

        // Custom preset save & delete
        val saved = applied.saveCustomPreset("Club Night")
        assertEquals(1, saved.customPresets.size)
        val customId = saved.customPresets.first().id
        assertTrue(customId.startsWith("user:"))
        val deleted = saved.deleteCustomPreset(customId)
        assertTrue(deleted.customPresets.isEmpty())
    }
}
