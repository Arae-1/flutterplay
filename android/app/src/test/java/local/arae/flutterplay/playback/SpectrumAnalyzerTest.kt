// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.playback

import androidx.media3.common.C
import androidx.media3.common.audio.AudioProcessor.AudioFormat
import androidx.media3.common.audio.AudioProcessor.StreamMetadata
import local.arae.flutterplay.data.VisualiserSettings
import local.arae.flutterplay.data.VisualiserStyle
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
    fun bandFrequenciesAreLogarithmicallySpaced() {
        assertTrue(SpectrumAnalyzer.bandFrequency(0) > SpectrumAnalyzer.LOW_HZ)
        assertTrue(SpectrumAnalyzer.bandFrequency(SpectrumAnalyzer.BANDS - 1) < SpectrumAnalyzer.HIGH_HZ)
        val ratio0 = SpectrumAnalyzer.bandFrequency(1) / SpectrumAnalyzer.bandFrequency(0)
        val ratio15 = SpectrumAnalyzer.bandFrequency(16) / SpectrumAnalyzer.bandFrequency(15)
        assertEquals(ratio0, ratio15, 1e-6)
    }

    @Test
    fun heightFromDbMapsFloorCeilingAndSensitivity() {
        assertEquals(0f, SpectrumAnalyzer.heightFromDb(SpectrumAnalyzer.FLOOR_DB), 1e-6f)
        assertEquals(1f, SpectrumAnalyzer.heightFromDb(SpectrumAnalyzer.CEILING_DB), 1e-6f)
        assertEquals(
            0.5f,
            SpectrumAnalyzer.heightFromDb((SpectrumAnalyzer.FLOOR_DB + SpectrumAnalyzer.CEILING_DB) / 2f),
            1e-6f,
        )
        assertEquals(0f, SpectrumAnalyzer.heightFromDb(Float.NaN), 1e-6f)
        assertEquals(1f, SpectrumAnalyzer.heightFromDb(-20f, sensitivityDb = 10f), 1e-6f)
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
        assertTrue("Expected peak near 1000 Hz, got $peakFreq Hz (band $peakBand)", peakFreq in 800.0..1250.0)
        assertTrue("Expected peak > -15 dB, got ${bandDb[peakBand]}", bandDb[peakBand] > -15f)
        assertTrue("Expected distant band quieter than peak", bandDb[0] < bandDb[peakBand] - 20f)
    }

    @Test
    fun barSmootherAttacksReleasesAndSnapsToZero() {
        val smoother = BarSmoother()
        assertTrue(smoother.isSilent())

        val loud = FloatArray(SpectrumAnalyzer.BANDS) { SpectrumAnalyzer.CEILING_DB }
        smoother.update(loud, 0.033)
        val afterAttack = smoother.toList()
        assertTrue(afterAttack[0] > 0.5f)

        val silent = FloatArray(SpectrumAnalyzer.BANDS) { SpectrumAnalyzer.SILENCE_DB }
        smoother.update(silent, 0.033)
        val afterRelease = smoother.toList()
        assertTrue(afterRelease[0] < afterAttack[0])
        assertTrue(afterRelease[0] > 0f)

        repeat(40) { smoother.fall(0.1) }
        assertTrue(smoother.isSilent())
    }

    @Test
    fun waveformBufferClampsAndMaintainsRingOrder() {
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
        buf.reset()
        assertTrue(buf.isSilent())
    }

    @Test
    fun analysisProcessorPassesAudioThroughAndUpdatesSnapshotWhenEnabled() {
        val processor = AnalysisAudioProcessor()
        processor.configure(AudioFormat(48_000, 1, C.ENCODING_PCM_FLOAT))
        processor.flush(StreamMetadata.DEFAULT)
        processor.enabled = true

        val frames = 2048
        val input = FloatArray(frames) { n -> (0.5 * sin(2.0 * PI * 1000.0 * n / 48_000.0)).toFloat() }
        val buf = ByteBuffer.allocateDirect(frames * Float.SIZE_BYTES).order(ByteOrder.nativeOrder())
        input.forEach { buf.putFloat(it) }
        buf.flip()

        processor.queueInput(buf)
        val out = processor.output
        val actual = FloatArray(out.remaining() / Float.SIZE_BYTES) { out.getFloat() }
        assertArrayEquals(input, actual, 1e-6f)

        val bandDb = FloatArray(SpectrumAnalyzer.BANDS)
        val snap = processor.readSnapshot(bandDb)
        assertTrue(snap.sequence > 0L)
        assertTrue(snap.max > 0.4f)
        assertTrue(snap.min < -0.4f)
    }

    @Test
    fun visualiserStyleCyclesAndSensitivityClamps() {
        assertEquals(VisualiserStyle.Waveform, VisualiserStyle.Bars.next())
        assertEquals(VisualiserStyle.MirroredBars, VisualiserStyle.Waveform.next())
        assertEquals(VisualiserStyle.Bars, VisualiserStyle.MirroredBars.next())
        assertEquals(12f, VisualiserSettings.limitedSensitivity(25f), 0f)
        assertEquals(-12f, VisualiserSettings.limitedSensitivity(-25f), 0f)
        assertEquals(0f, VisualiserSettings.limitedSensitivity(Float.NaN), 0f)
    }
}
