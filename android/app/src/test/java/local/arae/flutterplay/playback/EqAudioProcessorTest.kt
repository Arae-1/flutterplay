// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.playback

import androidx.media3.common.C
import androidx.media3.common.audio.AudioProcessor.AudioFormat
import androidx.media3.common.audio.AudioProcessor.StreamMetadata
import local.arae.flutterplay.core.EqSettingsView
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.math.PI
import kotlin.math.log10
import kotlin.math.sin
import kotlin.math.sqrt
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Test

class EqAudioProcessorTest {
    private fun direct(size: Int): ByteBuffer =
        ByteBuffer.allocateDirect(size).order(ByteOrder.nativeOrder())

    private fun configured(encoding: Int, channels: Int, sampleRate: Int, eq: EqSettingsView?): EqAudioProcessor {
        val processor = EqAudioProcessor()
        processor.setSettings(eq)
        processor.configure(AudioFormat(sampleRate, channels, encoding))
        processor.flush(StreamMetadata.DEFAULT)
        return processor
    }

    private fun run16(processor: EqAudioProcessor, input: ShortArray): ShortArray {
        val buffer = direct(input.size * Short.SIZE_BYTES)
        input.forEach { buffer.putShort(it) }
        buffer.flip()
        processor.queueInput(buffer)
        val out = processor.output
        return ShortArray(out.remaining() / Short.SIZE_BYTES) { out.getShort() }
    }

    private fun runFloat(processor: EqAudioProcessor, input: FloatArray): FloatArray {
        val buffer = direct(input.size * Float.SIZE_BYTES)
        input.forEach { buffer.putFloat(it) }
        buffer.flip()
        processor.queueInput(buffer)
        val out = processor.output
        return FloatArray(out.remaining() / Float.SIZE_BYTES) { out.getFloat() }
    }

    private fun sineWaveMono(freqHz: Double, sampleRate: Int, frames: Int, amplitude: Float = 0.25f): FloatArray =
        FloatArray(frames) { n ->
            (amplitude * sin(2.0 * PI * freqHz * n / sampleRate)).toFloat()
        }

    private fun rmsDb(samples: FloatArray, start: Int = samples.size / 2): Double {
        var sum = 0.0
        val count = samples.size - start
        for (i in start until samples.size) {
            val s = samples[i].toDouble()
            sum += s * s
        }
        return 10.0 * log10(sum / count)
    }

    @Test
    fun flatAndDisabledPassThroughUnchanged() {
        val pcm16 = shortArrayOf(0, 100, -100, 12345, -12345, Short.MAX_VALUE, Short.MIN_VALUE)
        val disabled = configured(C.ENCODING_PCM_16BIT, 1, 48_000, null)
        assertArrayEquals(pcm16, run16(disabled, pcm16))

        val flat = EqSettingsView(
            enabled = true,
            autoHeadroom = true,
            preampDb = 0.0,
            gainsDb = List(EqAudioProcessor.BANDS) { 0.0 },
            headroomDb = 0.0,
        )
        val flatFloat = floatArrayOf(0f, 0.25f, -0.5f, 0.75f, -0.125f)
        val outFloat = runFloat(configured(C.ENCODING_PCM_FLOAT, 1, 48_000, flat), flatFloat)
        assertArrayEquals(flatFloat, outFloat, 1e-6f)
    }

    @Test
    fun boostAndCutChangeGainAtCenterFrequency() {
        val sampleRate = 48_000
        val input = sineWaveMono(1000.0, sampleRate, 4800)
        val inputDb = rmsDb(input)

        val boostGains = MutableList(EqAudioProcessor.BANDS) { 0.0 }.apply { this[5] = 6.0 }
        val boostEq = EqSettingsView(
            enabled = true,
            autoHeadroom = false,
            preampDb = 0.0,
            gainsDb = boostGains,
            headroomDb = 6.0,
        )
        val boosted = runFloat(configured(C.ENCODING_PCM_FLOAT, 1, sampleRate, boostEq), input)
        assertEquals(6.0, rmsDb(boosted) - inputDb, 0.3)

        val cutGains = MutableList(EqAudioProcessor.BANDS) { 0.0 }.apply { this[5] = -6.0 }
        val cutEq = EqSettingsView(
            enabled = true,
            autoHeadroom = false,
            preampDb = 0.0,
            gainsDb = cutGains,
            headroomDb = 0.0,
        )
        val cut = runFloat(configured(C.ENCODING_PCM_FLOAT, 1, sampleRate, cutEq), input)
        assertEquals(-6.0, rmsDb(cut) - inputDb, 0.3)
    }

    @Test
    fun autoHeadroomAttenuatesBoostToUnityAtPeak() {
        val sampleRate = 48_000
        val input = sineWaveMono(1000.0, sampleRate, 4800)
        val inputDb = rmsDb(input)

        val gains = MutableList(EqAudioProcessor.BANDS) { 0.0 }.apply { this[5] = 6.0 }
        val eq = EqSettingsView(
            enabled = true,
            autoHeadroom = true,
            preampDb = 0.0,
            gainsDb = gains,
            headroomDb = 6.0,
        )
        val output = runFloat(configured(C.ENCODING_PCM_FLOAT, 1, sampleRate, eq), input)
        assertEquals(0.0, rmsDb(output) - inputDb, 0.3)
    }

    @Test
    fun flushClearsFilterState() {
        val gains = MutableList(EqAudioProcessor.BANDS) { 0.0 }.apply { this[0] = 9.0 }
        val eq = EqSettingsView(
            enabled = true,
            autoHeadroom = false,
            preampDb = 0.0,
            gainsDb = gains,
            headroomDb = 0.0,
        )
        val processor = configured(C.ENCODING_PCM_FLOAT, 2, 48_000, eq)
        runFloat(processor, floatArrayOf(0.5f, -0.5f, 0.5f, -0.5f))
        processor.flush(StreamMetadata.DEFAULT)
        val silence = FloatArray(16)
        val out = runFloat(processor, silence)
        assertArrayEquals(silence, out, 1e-7f)
    }
}
