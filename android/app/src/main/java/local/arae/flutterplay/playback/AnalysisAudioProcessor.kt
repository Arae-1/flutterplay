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
import kotlin.math.sqrt

/**
 * Pass-through [BaseAudioProcessor] that computes 64-band spectrum dB levels, stereo L/R RMS dB,
 * a 128-sample rising-zero-crossing-aligned oscilloscope snapshot, and block min/max waveform peaks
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
    private val tempScope = FloatArray(SCOPE_SAMPLES)

    private val snapshotLock = Any()
    private val snapshotBandDb = FloatArray(SpectrumAnalyzer.BANDS) { SpectrumAnalyzer.SILENCE_DB }
    private val snapshotScope = FloatArray(SCOPE_SAMPLES)
    private var snapshotLeftDb = SpectrumAnalyzer.SILENCE_DB
    private var snapshotRightDb = SpectrumAnalyzer.SILENCE_DB
    private var snapshotMin = 0f
    private var snapshotMax = 0f
    private var snapshotSeq = 0L

    private var ringWrite = 0
    private var hopCount = 0
    private var blockMin = 0f
    private var blockMax = 0f
    private var leftSqSum = 0.0
    private var rightSqSum = 0.0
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
                var left = 0f
                var right = 0f
                for (c in 0 until chCount) {
                    val s = sanitize(inputBuffer.getFloat())
                    if (c == 0) left = s
                    if (c == 1) right = s
                    sum += s
                }
                val mono = sum / chCount
                if (chCount == 1) {
                    pushSample(mono, mono, mono)
                } else {
                    pushSample(mono, left, right)
                }
            }
        } else {
            val frameBytes = Short.SIZE_BYTES * chCount
            while (inputBuffer.remaining() >= frameBytes) {
                var sum = 0f
                var left = 0f
                var right = 0f
                for (c in 0 until chCount) {
                    val s = sanitize(inputBuffer.getShort() * INV_SHORT_MAX)
                    if (c == 0) left = s
                    if (c == 1) right = s
                    sum += s
                }
                val mono = sum / chCount
                if (chCount == 1) {
                    pushSample(mono, mono, mono)
                } else {
                    pushSample(mono, left, right)
                }
            }
        }
    }

    /**
     * Copies the latest analyzed 64-band dB array into [outBandDb], optional 128-sample oscilloscope
     * into [outScope], and scalar metadata into [outMeta] with zero heap allocations.
     */
    fun readSnapshotInto(
        outBandDb: FloatArray,
        outScope: FloatArray?,
        outMeta: SnapshotMeta,
    ) {
        synchronized(snapshotLock) {
            System.arraycopy(snapshotBandDb, 0, outBandDb, 0, min(outBandDb.size, SpectrumAnalyzer.BANDS))
            if (outScope != null) {
                System.arraycopy(snapshotScope, 0, outScope, 0, min(outScope.size, SCOPE_SAMPLES))
            }
            outMeta.sequence = snapshotSeq
            outMeta.min = snapshotMin
            outMeta.max = snapshotMax
            outMeta.leftDb = snapshotLeftDb
            outMeta.rightDb = snapshotRightDb
        }
    }

    /** Convenience snapshot reader returning an immutable [AnalysisSnapshot]. */
    fun readSnapshot(outBandDb: FloatArray, outScope: FloatArray? = null): AnalysisSnapshot {
        synchronized(snapshotLock) {
            System.arraycopy(snapshotBandDb, 0, outBandDb, 0, min(outBandDb.size, SpectrumAnalyzer.BANDS))
            if (outScope != null) {
                System.arraycopy(snapshotScope, 0, outScope, 0, min(outScope.size, SCOPE_SAMPLES))
            }
            return AnalysisSnapshot(
                sequence = snapshotSeq,
                min = snapshotMin,
                max = snapshotMax,
                leftDb = snapshotLeftDb,
                rightDb = snapshotRightDb,
            )
        }
    }

    private fun pushSample(mono: Float, left: Float, right: Float) {
        ring[ringWrite] = mono
        ringWrite = (ringWrite + 1) % FFT_SIZE
        if (hopCount == 0) {
            blockMin = mono
            blockMax = mono
            leftSqSum = (left * left).toDouble()
            rightSqSum = (right * right).toDouble()
        } else {
            blockMin = min(blockMin, mono)
            blockMax = max(blockMax, mono)
            leftSqSum += (left * left).toDouble()
            rightSqSum += (right * right).toDouble()
        }
        hopCount++
        if (hopCount >= HOP_SIZE) {
            // Unroll ring buffer oldest -> newest into linear[0..FFT_SIZE).
            val tail = FFT_SIZE - ringWrite
            System.arraycopy(ring, ringWrite, linear, 0, tail)
            System.arraycopy(ring, 0, linear, tail, ringWrite)
            analyzer.analyze(linear, tempBandDb)
            extractOscilloscope(linear, tempScope)
            val leftRms = sqrt(leftSqSum / hopCount).toFloat()
            val rightRms = sqrt(rightSqSum / hopCount).toFloat()
            val leftDb = SpectrumAnalyzer.rmsToDb(leftRms)
            val rightDb = SpectrumAnalyzer.rmsToDb(rightRms)
            synchronized(snapshotLock) {
                System.arraycopy(tempBandDb, 0, snapshotBandDb, 0, SpectrumAnalyzer.BANDS)
                System.arraycopy(tempScope, 0, snapshotScope, 0, SCOPE_SAMPLES)
                snapshotLeftDb = leftDb
                snapshotRightDb = rightDb
                snapshotMin = blockMin
                snapshotMax = blockMax
                snapshotSeq++
            }
            hopCount = 0
        }
    }

    /**
     * Copies [SCOPE_SAMPLES] samples from [samples] starting at the most recent rising zero-crossing
     * within the search window so the oscilloscope trace stays phase-locked and jitter-free.
     */
    private fun extractOscilloscope(samples: FloatArray, outScope: FloatArray) {
        val maxStart = samples.size - SCOPE_SAMPLES
        val minStart = max(1, maxStart - SCOPE_TRIGGER_SEARCH)
        var triggerIdx = -1
        for (i in maxStart downTo minStart) {
            if (samples[i - 1] <= 0f && samples[i] > 0f) {
                triggerIdx = i
                break
            }
        }
        val start = if (triggerIdx >= 0) triggerIdx else maxStart
        System.arraycopy(samples, start, outScope, 0, SCOPE_SAMPLES)
    }

    private fun sanitize(sample: Float): Float = if (sample.isNaN()) 0f else sample.coerceIn(-1f, 1f)

    private fun resetAccumulators() {
        ring.fill(0f)
        ringWrite = 0
        hopCount = 0
        blockMin = 0f
        blockMax = 0f
        leftSqSum = 0.0
        rightSqSum = 0.0
    }

    /** Mutable reusable holder for zero-allocation snapshot reads. */
    class SnapshotMeta {
        var sequence: Long = 0L
        var min: Float = 0f
        var max: Float = 0f
        var leftDb: Float = SpectrumAnalyzer.SILENCE_DB
        var rightDb: Float = SpectrumAnalyzer.SILENCE_DB
    }

    data class AnalysisSnapshot(
        val sequence: Long,
        val min: Float,
        val max: Float,
        val leftDb: Float = SpectrumAnalyzer.SILENCE_DB,
        val rightDb: Float = SpectrumAnalyzer.SILENCE_DB,
    )

    companion object {
        const val FFT_SIZE = SpectrumAnalyzer.DEFAULT_FFT_SIZE
        const val HOP_SIZE = 1024
        const val SCOPE_SAMPLES = 128
        private const val SCOPE_TRIGGER_SEARCH = 512
        private const val INV_SHORT_MAX = 1f / 32768f
    }
}
