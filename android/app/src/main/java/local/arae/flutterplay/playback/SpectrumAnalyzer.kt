// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.playback

import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.exp
import kotlin.math.ln
import kotlin.math.log10
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.sin

/**
 * Computes 32 logarithmically-spaced spectrum band levels (in dB) from mono PCM audio using a Hann-windowed
 * radix-2 FFT. Band frequencies and dB-to-height mapping match `rust/crates/flutterplay-playback/src/audio_analysis.rs`
 * and `bar_levels.rs`.
 *
 * All working buffers are pre-allocated so [analyze] performs zero heap allocations on the audio thread.
 */
class SpectrumAnalyzer(val fftSize: Int = DEFAULT_FFT_SIZE) {
    init {
        require(fftSize >= 64 && (fftSize and (fftSize - 1)) == 0) {
            "fftSize must be a power of two >= 64, got $fftSize"
        }
    }

    private val halfSize = fftSize / 2
    private val window = FloatArray(fftSize) { i ->
        (0.5 * (1.0 - cos(2.0 * PI * i / (fftSize - 1)))).toFloat()
    }
    private val windowSum = window.sum().coerceAtLeast(1f)
    private val real = FloatArray(fftSize)
    private val imag = FloatArray(fftSize)
    private val magSq = FloatArray(halfSize + 1)
    private val bitRev = IntArray(fftSize)
    private val cosTable = FloatArray(halfSize)
    private val sinTable = FloatArray(halfSize)

    private val bandLowBin = IntArray(BANDS)
    private val bandHighBin = IntArray(BANDS)
    private var configuredRate = 0

    init {
        val levels = Integer.numberOfTrailingZeros(fftSize)
        for (i in 0 until fftSize) {
            var rev = 0
            var x = i
            for (b in 0 until levels) {
                rev = (rev shl 1) or (x and 1)
                x = x ushr 1
            }
            bitRev[i] = rev
        }
        for (i in 0 until halfSize) {
            val angle = -2.0 * PI * i / fftSize
            cosTable[i] = cos(angle).toFloat()
            sinTable[i] = sin(angle).toFloat()
        }
        configure(DEFAULT_SAMPLE_RATE)
    }

    /** Recomputes FFT bin-to-band ranges for [sampleRate] Hz. */
    fun configure(sampleRate: Int) {
        val rate = sampleRate.coerceAtLeast(8000)
        if (rate == configuredRate) return
        configuredRate = rate
        val binHz = rate.toDouble() / fftSize
        for (band in 0 until BANDS) {
            val lowHz = bandEdgeHz(band)
            val highHz = bandEdgeHz(band + 1)
            val lowBin = (lowHz / binHz).toInt().coerceIn(1, halfSize)
            val highBin = max(lowBin, (highHz / binHz).toInt().coerceIn(1, halfSize))
            bandLowBin[band] = lowBin
            bandHighBin[band] = highBin
        }
    }

    /**
     * Analyzes [fftSize] mono samples in `[-1f, 1f]` and writes [BANDS] dB values into [outBandDb].
     * Performs zero heap allocations.
     */
    fun analyze(samples: FloatArray, outBandDb: FloatArray) {
        val n = min(samples.size, fftSize)
        for (i in 0 until n) {
            real[i] = samples[i] * window[i]
            imag[i] = 0f
        }
        for (i in n until fftSize) {
            real[i] = 0f
            imag[i] = 0f
        }

        fftInPlace()

        val scale = 2.0f / windowSum
        val scaleSq = scale * scale
        for (bin in 1..halfSize) {
            val re = real[bin]
            val im = imag[bin]
            magSq[bin] = (re * re + im * im) * scaleSq
        }

        for (band in 0 until BANDS) {
            val lo = bandLowBin[band]
            val hi = bandHighBin[band]
            var sum = 0f
            for (bin in lo..hi) {
                sum += magSq[bin]
            }
            val avg = sum / (hi - lo + 1)
            outBandDb[band] = if (avg > MIN_POWER) {
                (10.0 * log10(avg.toDouble())).toFloat().coerceAtLeast(SILENCE_DB)
            } else {
                SILENCE_DB
            }
        }
    }

    private fun fftInPlace() {
        for (i in 0 until fftSize) {
            val j = bitRev[i]
            if (i < j) {
                val tr = real[i]
                real[i] = real[j]
                real[j] = tr
                val ti = imag[i]
                imag[i] = imag[j]
                imag[j] = ti
            }
        }
        var size = 2
        while (size <= fftSize) {
            val half = size ushr 1
            val step = fftSize / size
            var start = 0
            while (start < fftSize) {
                var k = 0
                for (i in start until start + half) {
                    val c = cosTable[k]
                    val s = sinTable[k]
                    val j = i + half
                    val tRe = real[j] * c - imag[j] * s
                    val tIm = real[j] * s + imag[j] * c
                    real[j] = real[i] - tRe
                    imag[j] = imag[i] - tIm
                    real[i] = real[i] + tRe
                    imag[i] = imag[i] + tIm
                    k += step
                }
                start += size
            }
            size = size shl 1
        }
    }

    companion object {
        const val BANDS = 32
        const val DEFAULT_FFT_SIZE = 2048
        const val DEFAULT_SAMPLE_RATE = 48_000
        const val LOW_HZ = 20.0
        const val HIGH_HZ = 16_000.0
        const val SILENCE_DB = -120f
        const val FLOOR_DB = -70f
        const val CEILING_DB = -15f
        const val ATTACK_SECONDS = 0.03
        const val RELEASE_SECONDS = 0.22
        const val SNAP_TO_ZERO = 0.004f
        private const val MIN_POWER = 1e-12f

        /** Centre frequency of [band] in Hz, matching `flutterplay_playback::audio_analysis::band_frequency`. */
        fun bandFrequency(band: Int): Double =
            LOW_HZ * (HIGH_HZ / LOW_HZ).pow((band + 0.5) / BANDS)

        private fun bandEdgeHz(edge: Int): Double =
            LOW_HZ * (HIGH_HZ / LOW_HZ).pow(edge.toDouble() / BANDS)

        /** Maps a decibel level to a bar height in `[0f, 1f]`, matching `BarLevels::height_from_db`. */
        fun heightFromDb(db: Float, sensitivityDb: Float = 0f): Float {
            if (db.isNaN()) return 0f
            return (((db + sensitivityDb) - FLOOR_DB) / (CEILING_DB - FLOOR_DB)).coerceIn(0f, 1f)
        }
    }
}

/**
 * Exponential attack/release smoother for [SpectrumAnalyzer.BANDS] bar heights.
 * Matches `rust/crates/flutterplay-playback/src/bar_levels.rs`.
 */
class BarSmoother {
    private val heights = FloatArray(SpectrumAnalyzer.BANDS)
    private val targets = FloatArray(SpectrumAnalyzer.BANDS)

    fun update(bandDb: FloatArray, seconds: Double, sensitivityDb: Float = 0f) {
        val count = min(bandDb.size, SpectrumAnalyzer.BANDS)
        for (i in 0 until count) {
            targets[i] = SpectrumAnalyzer.heightFromDb(bandDb[i], sensitivityDb)
        }
        for (i in count until SpectrumAnalyzer.BANDS) {
            targets[i] = 0f
        }
        approach(seconds)
    }

    fun fall(seconds: Double) {
        targets.fill(0f)
        approach(seconds)
    }

    fun reset() {
        heights.fill(0f)
    }

    fun isSilent(): Boolean = heights.all { it == 0f }

    fun toList(): List<Float> = heights.toList()

    private fun approach(seconds: Double) {
        val dt = seconds.coerceAtLeast(0.0)
        val attack = (1.0 - exp(-dt / SpectrumAnalyzer.ATTACK_SECONDS)).toFloat()
        val release = (1.0 - exp(-dt / SpectrumAnalyzer.RELEASE_SECONDS)).toFloat()
        for (i in 0 until SpectrumAnalyzer.BANDS) {
            val target = targets[i]
            val current = heights[i]
            val factor = if (target > current) attack else release
            var next = current + (target - current) * factor
            if (next < SpectrumAnalyzer.SNAP_TO_ZERO && target == 0f) {
                next = 0f
            }
            heights[i] = next
        }
    }
}

/**
 * Fixed-length rolling waveform history of [COLUMNS] min/max sample pairs.
 * Matches `rust/crates/flutterplay-playback/src/waveform_history.rs`.
 */
class WaveformBuffer {
    private val mins = FloatArray(COLUMNS)
    private val maxs = FloatArray(COLUMNS)
    private var head = 0

    fun push(minimum: Float, maximum: Float) {
        val a = if (minimum.isNaN()) 0f else minimum.coerceIn(-1f, 1f)
        val b = if (maximum.isNaN()) 0f else maximum.coerceIn(-1f, 1f)
        mins[head] = min(a, b)
        maxs[head] = max(a, b)
        head = (head + 1) % COLUMNS
    }

    fun pushSilence() = push(0f, 0f)

    fun reset() {
        mins.fill(0f)
        maxs.fill(0f)
        head = 0
    }

    fun isSilent(): Boolean = mins.all { it == 0f } && maxs.all { it == 0f }

    fun minList(): List<Float> = List(COLUMNS) { i -> mins[(head + i) % COLUMNS] }

    fun maxList(): List<Float> = List(COLUMNS) { i -> maxs[(head + i) % COLUMNS] }

    companion object {
        const val COLUMNS = 64
    }
}
