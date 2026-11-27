// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.playback

import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.audio.AudioProcessor.AudioFormat
import androidx.media3.common.audio.BaseAudioProcessor
import androidx.media3.common.util.UnstableApi
import local.arae.flutterplay.core.EqSettingsView
import java.nio.ByteBuffer
import java.util.concurrent.atomic.AtomicReference
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.ln
import kotlin.math.pow
import kotlin.math.roundToInt
import kotlin.math.sin
import kotlin.math.sinh

/**
 * 10-band RBJ peaking EQ biquad processor with preamp and automatic headroom attenuation.
 *
 * Centre frequencies and bandwidth (1.0 octave) match `rust/crates/flutterplay-playback/src/equalizer.rs`.
 * Live updates via [setSettings] are lock-free and take effect on the next audio buffer without
 * resetting biquad delay lines.
 */
@OptIn(UnstableApi::class)
class EqAudioProcessor : BaseAudioProcessor() {
    private data class Config(
        val enabled: Boolean = false,
        val autoHeadroom: Boolean = true,
        val preampDb: Double = 0.0,
        val headroomDb: Double = 0.0,
        val gainsDb: DoubleArray = DoubleArray(BANDS),
    ) {
        override fun equals(other: Any?): Boolean {
            if (this === other) return true
            if (other !is Config) return false
            return enabled == other.enabled &&
                autoHeadroom == other.autoHeadroom &&
                preampDb == other.preampDb &&
                headroomDb == other.headroomDb &&
                gainsDb.contentEquals(other.gainsDb)
        }

        override fun hashCode(): Int {
            var result = enabled.hashCode()
            result = 31 * result + autoHeadroom.hashCode()
            result = 31 * result + preampDb.hashCode()
            result = 31 * result + headroomDb.hashCode()
            result = 31 * result + gainsDb.contentHashCode()
            return result
        }
    }

    private val pendingConfig = AtomicReference(Config())
    private var activeConfig: Config? = null

    // Coefficients per band (flat arrays of size BANDS).
    private val b0 = DoubleArray(BANDS) { 1.0 }
    private val b1 = DoubleArray(BANDS)
    private val b2 = DoubleArray(BANDS)
    private val a1 = DoubleArray(BANDS)
    private val a2 = DoubleArray(BANDS)
    private var linearGain = 1.0

    // Direct Form II Transposed delay state per (band, channel): index = band * channels + ch.
    private var z1 = DoubleArray(0)
    private var z2 = DoubleArray(0)
    private var channels = 0
    private var sampleRate = 0

    fun setSettings(eq: EqSettingsView?) {
        if (eq == null) {
            pendingConfig.set(Config())
            return
        }
        val gains = DoubleArray(BANDS)
        val count = minOf(BANDS, eq.gainsDb.size)
        for (i in 0 until count) {
            val g = eq.gainsDb[i]
            gains[i] = if (g.isNaN()) 0.0 else g.coerceIn(MIN_GAIN_DB, MAX_GAIN_DB)
        }
        pendingConfig.set(
            Config(
                enabled = eq.enabled,
                autoHeadroom = eq.autoHeadroom,
                preampDb = if (eq.preampDb.isNaN()) 0.0 else eq.preampDb.coerceIn(MIN_GAIN_DB, MAX_GAIN_DB),
                headroomDb = if (eq.headroomDb.isNaN()) 0.0 else eq.headroomDb.coerceAtLeast(0.0),
                gainsDb = gains,
            ),
        )
    }

    override fun onConfigure(inputAudioFormat: AudioFormat): AudioFormat = when (inputAudioFormat.encoding) {
        C.ENCODING_PCM_16BIT, C.ENCODING_PCM_FLOAT -> {
            if (inputAudioFormat.channelCount != channels || inputAudioFormat.sampleRate != sampleRate) {
                channels = inputAudioFormat.channelCount
                sampleRate = inputAudioFormat.sampleRate
                z1 = DoubleArray(BANDS * channels)
                z2 = DoubleArray(BANDS * channels)
                activeConfig = null
            }
            inputAudioFormat
        }
        else -> AudioFormat.NOT_SET
    }

    override fun onFlush() {
        z1.fill(0.0)
        z2.fill(0.0)
    }

    override fun onReset() {
        z1 = DoubleArray(0)
        z2 = DoubleArray(0)
        channels = 0
        sampleRate = 0
        activeConfig = null
    }

    override fun queueInput(inputBuffer: ByteBuffer) {
        val size = inputBuffer.remaining()
        if (size == 0) return

        val cfg = pendingConfig.get()
        if (cfg != activeConfig) {
            recomputeCoefficients(cfg)
            activeConfig = cfg
        }

        val output = replaceOutputBuffer(size)
        if (!cfg.enabled || channels <= 0 || sampleRate <= 0) {
            output.put(inputBuffer)
            output.flip()
            return
        }

        val gain = linearGain
        val chCount = channels
        if (inputAudioFormat.encoding == C.ENCODING_PCM_FLOAT) {
            var ch = 0
            while (inputBuffer.remaining() >= Float.SIZE_BYTES) {
                val sample = processSample(inputBuffer.getFloat().toDouble() * gain, ch)
                output.putFloat(sample.toFloat())
                ch = if (ch + 1 >= chCount) 0 else ch + 1
            }
        } else {
            var ch = 0
            while (inputBuffer.remaining() >= Short.SIZE_BYTES) {
                val sample = processSample(inputBuffer.getShort().toDouble() * gain, ch)
                val clamped = sample.roundToInt().coerceIn(Short.MIN_VALUE.toInt(), Short.MAX_VALUE.toInt())
                output.putShort(clamped.toShort())
                ch = if (ch + 1 >= chCount) 0 else ch + 1
            }
        }
        output.flip()
    }

    private fun processSample(input: Double, ch: Int): Double {
        var x = input
        val chCount = channels
        for (band in 0 until BANDS) {
            val idx = band * chCount + ch
            val y = b0[band] * x + z1[idx]
            z1[idx] = b1[band] * x - a1[band] * y + z2[idx]
            z2[idx] = b2[band] * x - a2[band] * y
            x = y
        }
        return x
    }

    private fun recomputeCoefficients(cfg: Config) {
        if (!cfg.enabled || sampleRate <= 0) {
            linearGain = 1.0
            for (i in 0 until BANDS) {
                b0[i] = 1.0
                b1[i] = 0.0
                b2[i] = 0.0
                a1[i] = 0.0
                a2[i] = 0.0
            }
            return
        }
        val reduction = if (cfg.autoHeadroom) cfg.headroomDb else 0.0
        val outGainDb = (cfg.preampDb - reduction).coerceIn(MIN_OUTPUT_GAIN_DB, MAX_OUTPUT_GAIN_DB)
        linearGain = 10.0.pow(outGainDb / DB_PER_DECADE)

        val nyquist = sampleRate * 0.5
        for (i in 0 until BANDS) {
            val freq = FREQUENCIES_HZ[i]
            val gainDb = cfg.gainsDb[i]
            if (freq >= nyquist || abs(gainDb) < FLAT_EPSILON) {
                b0[i] = 1.0
                b1[i] = 0.0
                b2[i] = 0.0
                a1[i] = 0.0
                a2[i] = 0.0
                continue
            }
            val amplitude = 10.0.pow(gainDb / 40.0)
            val w0 = 2.0 * PI * freq / sampleRate
            val sinW0 = sin(w0)
            val cosW0 = cos(w0)
            val alpha = sinW0 * sinh(ln(2.0) / 2.0 * BANDWIDTH_OCTAVES * w0 / sinW0)
            val a0 = 1.0 + alpha / amplitude
            b0[i] = (1.0 + alpha * amplitude) / a0
            b1[i] = (-2.0 * cosW0) / a0
            b2[i] = (1.0 - alpha * amplitude) / a0
            a1[i] = (-2.0 * cosW0) / a0
            a2[i] = (1.0 - alpha / amplitude) / a0
        }
    }

    companion object {
        const val BANDS = 10
        const val MIN_GAIN_DB = -12.0
        const val MAX_GAIN_DB = 12.0
        private const val MIN_OUTPUT_GAIN_DB = -60.0
        private const val MAX_OUTPUT_GAIN_DB = 24.0
        private const val DB_PER_DECADE = 20.0
        private const val BANDWIDTH_OCTAVES = 1.0
        private const val FLAT_EPSILON = 1e-6

        val FREQUENCIES_HZ = doubleArrayOf(
            31.25, 62.5, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
        )
    }
}
