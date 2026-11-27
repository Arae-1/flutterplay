// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.playback

import androidx.media3.common.C
import androidx.media3.common.audio.AudioProcessor.AudioFormat
import androidx.media3.common.audio.AudioProcessor.StreamMetadata
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.math.pow
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class GainAudioProcessorTest {
    private fun configured(encoding: Int, gainDb: Double): GainAudioProcessor {
        val processor = GainAudioProcessor()
        processor.gainDb = gainDb
        processor.configure(AudioFormat(44_100, 2, encoding))
        processor.flush(StreamMetadata.DEFAULT)
        return processor
    }

    private fun direct(size: Int): ByteBuffer = ByteBuffer.allocateDirect(size).order(ByteOrder.nativeOrder())

    private fun run16(processor: GainAudioProcessor, input: ShortArray): ShortArray {
        val buffer = direct(input.size * 2)
        input.forEach { buffer.putShort(it) }
        buffer.flip()
        processor.queueInput(buffer)
        val out = processor.output
        return ShortArray(out.remaining() / 2) { out.getShort() }
    }

    private fun runFloat(processor: GainAudioProcessor, input: FloatArray): FloatArray {
        val buffer = direct(input.size * 4)
        input.forEach { buffer.putFloat(it) }
        buffer.flip()
        processor.queueInput(buffer)
        val out = processor.output
        return FloatArray(out.remaining() / 4) { out.getFloat() }
    }

    @Test
    fun zeroDbLeavesTheSamplesAsTheyAre() {
        val input = shortArrayOf(0, 1, -1, 1000, -1000, Short.MAX_VALUE, Short.MIN_VALUE)
        assertArrayEquals(input, run16(configured(C.ENCODING_PCM_16BIT, 0.0), input))
    }

    @Test
    fun aNegativeGainLowersTheSamplesByTheFactorOfTheDecibels() {
        val factor = 10.0.pow(-6.0 / 20.0)
        val out = run16(configured(C.ENCODING_PCM_16BIT, -6.0), shortArrayOf(10_000, -10_000, 0))
        assertEquals((10_000 * factor).toInt().toDouble(), out[0].toDouble(), 1.0)
        assertEquals(-out[0].toInt(), out[1].toInt())
        assertEquals(0, out[2].toInt())
    }

    @Test
    fun aPositiveGainRaisesTheSamplesAndHoldsThemAtFullScale() {
        val out = run16(configured(C.ENCODING_PCM_16BIT, 6.0), shortArrayOf(5_000, 20_000, -20_000, Short.MIN_VALUE))
        assertEquals(5_000 * 10.0.pow(6.0 / 20.0), out[0].toDouble(), 1.0)
        assertEquals(Short.MAX_VALUE, out[1])
        assertEquals(Short.MIN_VALUE, out[2])
        assertEquals(Short.MIN_VALUE, out[3])
    }

    @Test
    fun floatSamplesScaleWithTheSameFactor() {
        val out = runFloat(configured(C.ENCODING_PCM_FLOAT, -20.0), floatArrayOf(1f, -0.5f, 0f))
        assertEquals(0.1f, out[0], 1e-6f)
        assertEquals(-0.05f, out[1], 1e-6f)
        assertEquals(0f, out[2], 0f)
    }

    @Test
    fun aChangeOfTheGainAppliesToTheNextBuffer() {
        val processor = configured(C.ENCODING_PCM_16BIT, 0.0)
        assertEquals(1000, run16(processor, shortArrayOf(1000))[0].toInt())
        processor.gainDb = -20.0
        assertEquals(100, run16(processor, shortArrayOf(1000))[0].toInt())
    }

    @Test
    fun aValueThatIsNotANumberIsZeroDb() {
        val processor = configured(C.ENCODING_PCM_16BIT, Double.NaN)
        assertEquals(0.0, processor.gainDb, 0.0)
        assertEquals(1000, run16(processor, shortArrayOf(1000))[0].toInt())
    }

    @Test
    fun aFormatThatItDoesNotHandleLeavesItInactive() {
        val processor = GainAudioProcessor()
        processor.configure(AudioFormat(44_100, 2, C.ENCODING_PCM_24BIT))
        assertFalse(processor.isActive)
        val handled = GainAudioProcessor()
        handled.configure(AudioFormat(44_100, 2, C.ENCODING_PCM_16BIT))
        assertTrue(handled.isActive)
    }
}
