// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.playback

import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.audio.AudioProcessor.AudioFormat
import androidx.media3.common.audio.BaseAudioProcessor
import androidx.media3.common.util.UnstableApi
import java.nio.ByteBuffer
import kotlin.math.max
import kotlin.math.min

/**
 * Pass-through [BaseAudioProcessor] that computes 32-band spectrum dB levels and block min/max waveform peaks
 * when [enabled] is true. Performs zero heap allocations in [queueInput].
 */
@OptIn(UnstableApi::class)
class AnalysisAudioProcessor : BaseAudioProcessor() {
    @Volatile
    var enabled: Boolean = false

    private val analyzer = SpectrumAnalyzer(FFT_SIZE)
    private val ring = FloatArray(FFT_SIZE)
    private val linear = FloatArray(FFT_SIZE)
    private val tempBandDb = FloatArray(SpectrumAnalyzer.BANDS) { SpectrumAnalyzer.SILENCE_DB }

    private val snapshotLock = Any()
    private val snapshotBandDb = FloatArray(SpectrumAnalyzer.BANDS) { SpectrumAnalyzer.SILENCE_DB }
    private var snapshotMin = 0f
    private var snapshotMax = 0f
    private var snapshotSeq = 0L

    private var ringWrite = 0
    private var hopCount = 0
    private var blockMin = 0f
    private var blockMax = 0f
    private var channels = 0

    override fun onConfigure(inputAudioFormat: AudioFormat): AudioFormat = when (inputAudioFormat.encoding) {
        C.ENCODING_PCM_16BIT, C.ENCODING_PCM_FLOAT -> {
            channels = inputAudioFormat.channelCount.coerceAtLeast(1)
            analyzer.configure(inputAudioFormat.sampleRate)
            resetAccumulators()
            inputAudioFormat
        }
        else -> AudioFormat.NOT_SET
    }

    override fun onFlush() {
        resetAccumulators()
    }

    override fun onReset() {
        channels = 0
        resetAccumulators()
    }

    override fun queueInput(inputBuffer: ByteBuffer) {
        val size = inputBuffer.remaining()
        if (size == 0) return

        val startPos = inputBuffer.position()
        val output = replaceOutputBuffer(size)
        output.put(inputBuffer)
        output.flip()

        if (!enabled || channels <= 0) return

        inputBuffer.position(startPos)
        val chCount = channels
        if (inputAudioFormat.encoding == C.ENCODING_PCM_FLOAT) {
            val frameBytes = Float.SIZE_BYTES * chCount
            while (inputBuffer.remaining() >= frameBytes) {
                var sum = 0f
                for (c in 0 until chCount) {
                    sum += inputBuffer.getFloat()
                }
                pushMonoSample(sum / chCount)
            }
        } else {
            val frameBytes = Short.SIZE_BYTES * chCount
            while (inputBuffer.remaining() >= frameBytes) {
                var sum = 0f
                for (c in 0 until chCount) {
                    sum += inputBuffer.getShort() * INV_SHORT_MAX
                }
                pushMonoSample(sum / chCount)
            }
        }
    }

    /** Copies the latest analyzed 32-band dB array into [outBandDb] and returns `(sequence, blockMin, blockMax)`. */
    fun readSnapshot(outBandDb: FloatArray): AnalysisSnapshot {
        synchronized(snapshotLock) {
            System.arraycopy(snapshotBandDb, 0, outBandDb, 0, min(outBandDb.size, SpectrumAnalyzer.BANDS))
            return AnalysisSnapshot(snapshotSeq, snapshotMin, snapshotMax)
        }
    }

    private fun pushMonoSample(sample: Float) {
        val clamped = if (sample.isNaN()) 0f else sample.coerceIn(-1f, 1f)
        ring[ringWrite] = clamped
        ringWrite = (ringWrite + 1) % FFT_SIZE
        if (hopCount == 0) {
            blockMin = clamped
            blockMax = clamped
        } else {
            blockMin = min(blockMin, clamped)
            blockMax = max(blockMax, clamped)
        }
        hopCount++
        if (hopCount >= HOP_SIZE) {
            // Unroll ring buffer oldest -> newest into linear[0..FFT_SIZE).
            val tail = FFT_SIZE - ringWrite
            System.arraycopy(ring, ringWrite, linear, 0, tail)
            System.arraycopy(ring, 0, linear, tail, ringWrite)
            analyzer.analyze(linear, tempBandDb)
            synchronized(snapshotLock) {
                System.arraycopy(tempBandDb, 0, snapshotBandDb, 0, SpectrumAnalyzer.BANDS)
                snapshotMin = blockMin
                snapshotMax = blockMax
                snapshotSeq++
            }
            hopCount = 0
        }
    }

    private fun resetAccumulators() {
        ring.fill(0f)
        ringWrite = 0
        hopCount = 0
        blockMin = 0f
        blockMax = 0f
    }

    data class AnalysisSnapshot(val sequence: Long, val min: Float, val max: Float)

    private companion object {
        const val FFT_SIZE = SpectrumAnalyzer.DEFAULT_FFT_SIZE
        const val HOP_SIZE = 1024
        const val INV_SHORT_MAX = 1f / 32768f
    }
}
