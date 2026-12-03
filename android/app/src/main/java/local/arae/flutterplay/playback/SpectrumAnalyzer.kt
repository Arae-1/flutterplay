// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.playback

import local.arae.flutterplay.data.VisualiserSettings
import local.arae.flutterplay.data.VisualiserSymmetry
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.exp
import kotlin.math.floor
import kotlin.math.log10
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.sin

/**
 * Computes [BANDS] (64) logarithmically-spaced spectrum band levels (in dB) from mono PCM audio
 * using a Hann-windowed radix-2 FFT.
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
    private val bandCenterBin = FloatArray(BANDS)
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
            val centerHz = bandFrequency(band)
            val lowBin = (lowHz / binHz).toInt().coerceIn(1, halfSize)
            val highBin = max(lowBin, (highHz / binHz).toInt().coerceIn(1, halfSize))
            bandLowBin[band] = lowBin
            bandHighBin[band] = highBin
            bandCenterBin[band] = (centerHz / binHz).toFloat().coerceIn(1f, halfSize.toFloat())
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

        val outCount = min(outBandDb.size, BANDS)
        for (band in 0 until outCount) {
            val lo = bandLowBin[band]
            val hi = bandHighBin[band]
            val avg = if (lo == hi) {
                val cBin = bandCenterBin[band]
                val b0 = floor(cBin).toInt().coerceIn(1, halfSize)
                val b1 = min(b0 + 1, halfSize)
                val frac = cBin - b0
                magSq[b0] * (1f - frac) + magSq[b1] * frac
            } else {
                var sum = 0f
                var peakMagSq = 0f
                for (bin in lo..hi) {
                    val m = magSq[bin]
                    sum += m
                    if (m > peakMagSq) peakMagSq = m
                }
                val mean = sum / (hi - lo + 1)
                0.5f * mean + 0.5f * peakMagSq
            }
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
        const val BANDS = 64
        const val DEFAULT_FFT_SIZE = 2048
        const val DEFAULT_SAMPLE_RATE = 48_000
        const val LOW_HZ = 20.0
        const val HIGH_HZ = 16_000.0
        const val SILENCE_DB = -120f
        const val FLOOR_DB = -66f
        const val CEILING_DB = -6f
        const val ATTACK_SECONDS = 0.010
        const val RELEASE_SECONDS = 0.110
        const val SNAP_TO_ZERO = 0.003f
        private const val MIN_POWER = 1e-12f

        /** Centre frequency of [band] in Hz across [bandCount] log-spaced bands. */
        fun bandFrequency(band: Int, bandCount: Int = BANDS): Double =
            LOW_HZ * (HIGH_HZ / LOW_HZ).pow((band + 0.5) / bandCount)

        private fun bandEdgeHz(edge: Int): Double =
            LOW_HZ * (HIGH_HZ / LOW_HZ).pow(edge.toDouble() / BANDS)

        /** Maps a decibel level to a normalized bar height in `[0f, 1f]`. */
        fun heightFromDb(db: Float, sensitivityDb: Float = 0f, tiltDb: Float = 0f): Float {
            if (db.isNaN()) return 0f
            return (((db + sensitivityDb + tiltDb) - FLOOR_DB) / (CEILING_DB - FLOOR_DB)).coerceIn(0f, 1f)
        }

        /** Converts a linear RMS amplitude in `[0f, 1f]` to decibels, floored at [SILENCE_DB]. */
        fun rmsToDb(rms: Float): Float {
            if (rms.isNaN() || rms <= 1e-6f) return SILENCE_DB
            return (20.0 * log10(rms.toDouble())).toFloat().coerceAtLeast(SILENCE_DB)
        }
    }
}

/**
 * Exponential attack/release smoother with peak-hold, frequency tilt, stereo L/R VU levels,
 * band resampling, and symmetry remapping. Performs zero heap allocations in its hot path.
 */
class BarSmoother {
    private val heights = FloatArray(SpectrumAnalyzer.BANDS)
    private val targets = FloatArray(SpectrumAnalyzer.BANDS)
    private val peaks = FloatArray(SpectrumAnalyzer.BANDS)
    private val peakHoldTimers = FloatArray(SpectrumAnalyzer.BANDS)

    private val scratchBars = FloatArray(SpectrumAnalyzer.BANDS)
    private val scratchPeaks = FloatArray(SpectrumAnalyzer.BANDS)

    var leftLevel: Float = 0f
        private set
    var rightLevel: Float = 0f
        private set
    var leftPeak: Float = 0f
        private set
    var rightPeak: Float = 0f
        private set
    private var leftPeakTimer: Float = 0f
    private var rightPeakTimer: Float = 0f

    var energy: Float = 0f
        private set

    fun update(
        bandDb: FloatArray,
        seconds: Double,
        sensitivityDb: Float = 0f,
        frequencyTiltDb: Float = 0f,
        attackMs: Int = 10,
        releaseMs: Int = 110,
        peakHoldMs: Int = 450,
        peakFallSpeed: Float = 1.0f,
        leftDb: Float = SpectrumAnalyzer.SILENCE_DB,
        rightDb: Float = SpectrumAnalyzer.SILENCE_DB,
    ) {
        val count = min(bandDb.size, SpectrumAnalyzer.BANDS)
        val denom = (SpectrumAnalyzer.BANDS - 1).toFloat().coerceAtLeast(1f)
        for (i in 0 until count) {
            val tilt = (i / denom - 0.5f) * frequencyTiltDb
            targets[i] = SpectrumAnalyzer.heightFromDb(bandDb[i], sensitivityDb, tilt)
        }
        for (i in count until SpectrumAnalyzer.BANDS) {
            targets[i] = 0f
        }
        val targetLeft = SpectrumAnalyzer.heightFromDb(leftDb, sensitivityDb)
        val targetRight = SpectrumAnalyzer.heightFromDb(rightDb, sensitivityDb)
        approach(seconds, targetLeft, targetRight, attackMs, releaseMs, peakHoldMs, peakFallSpeed)
    }

    fun fall(
        seconds: Double,
        releaseMs: Int = 110,
        peakHoldMs: Int = 450,
        peakFallSpeed: Float = 1.0f,
    ) {
        targets.fill(0f)
        approach(seconds, 0f, 0f, attackMs = 10, releaseMs = releaseMs, peakHoldMs = peakHoldMs, peakFallSpeed = peakFallSpeed)
    }

    fun reset() {
        heights.fill(0f)
        targets.fill(0f)
        peaks.fill(0f)
        peakHoldTimers.fill(0f)
        leftLevel = 0f
        rightLevel = 0f
        leftPeak = 0f
        rightPeak = 0f
        leftPeakTimer = 0f
        rightPeakTimer = 0f
        energy = 0f
    }

    fun isSilent(): Boolean {
        if (leftLevel > 0f || rightLevel > 0f || leftPeak > 0f || rightPeak > 0f) return false
        for (i in 0 until SpectrumAnalyzer.BANDS) {
            if (heights[i] > 0f || peaks[i] > 0f) return false
        }
        return true
    }

    fun toList(): List<Float> = heights.toList()

    fun peaksToList(): List<Float> = peaks.toList()

    /**
     * Resamples the 64 internal bands into [targetCount] (`1..64`) and applies [symmetry],
     * writing into [outBars] and [outPeaks] with zero heap allocations.
     */
    fun copyTo(
        outBars: FloatArray,
        outPeaks: FloatArray,
        targetCount: Int,
        symmetry: VisualiserSymmetry = VisualiserSymmetry.None,
    ) {
        val count = targetCount.coerceIn(1, min(SpectrumAnalyzer.BANDS, min(outBars.size, outPeaks.size)))
        if (count == SpectrumAnalyzer.BANDS) {
            System.arraycopy(heights, 0, scratchBars, 0, count)
            System.arraycopy(peaks, 0, scratchPeaks, 0, count)
        } else {
            val scale = SpectrumAnalyzer.BANDS.toFloat() / count
            for (i in 0 until count) {
                val startF = i * scale
                val endF = (i + 1) * scale
                val lo = startF.toInt().coerceIn(0, SpectrumAnalyzer.BANDS - 1)
                val hi = (endF - 1e-4f).toInt().coerceIn(lo, SpectrumAnalyzer.BANDS - 1)
                var weightedSum = 0f
                var weightTotal = 0f
                var peakMax = 0f
                for (b in lo..hi) {
                    val segLo = max(startF, b.toFloat())
                    val segHi = min(endF, (b + 1).toFloat())
                    val w = (segHi - segLo).coerceAtLeast(0f)
                    weightedSum += heights[b] * w
                    weightTotal += w
                    if (peaks[b] > peakMax) peakMax = peaks[b]
                }
                scratchBars[i] = if (weightTotal > 0f) weightedSum / weightTotal else heights[lo]
                scratchPeaks[i] = peakMax
            }
        }

        when (symmetry) {
            VisualiserSymmetry.None -> {
                System.arraycopy(scratchBars, 0, outBars, 0, count)
                System.arraycopy(scratchPeaks, 0, outPeaks, 0, count)
            }
            VisualiserSymmetry.Reversed -> {
                for (i in 0 until count) {
                    val src = count - 1 - i
                    outBars[i] = scratchBars[src]
                    outPeaks[i] = scratchPeaks[src]
                }
            }
            VisualiserSymmetry.CenterOut -> {
                val mid = (count - 1) * 0.5f
                val invMid = if (mid > 0f) 1f / mid else 0f
                for (i in 0 until count) {
                    val d = (abs(i - mid) * invMid).coerceIn(0f, 1f)
                    val src = (d * (count - 1)).toInt().coerceIn(0, count - 1)
                    outBars[i] = scratchBars[src]
                    outPeaks[i] = scratchPeaks[src]
                }
            }
            VisualiserSymmetry.EdgesIn -> {
                val mid = (count - 1) * 0.5f
                val invMid = if (mid > 0f) 1f / mid else 0f
                for (i in 0 until count) {
                    val d = (abs(i - mid) * invMid).coerceIn(0f, 1f)
                    val src = ((1f - d) * (count - 1)).toInt().coerceIn(0, count - 1)
                    outBars[i] = scratchBars[src]
                    outPeaks[i] = scratchPeaks[src]
                }
            }
        }
    }

    private fun approach(
        seconds: Double,
        targetLeft: Float,
        targetRight: Float,
        attackMs: Int,
        releaseMs: Int,
        peakHoldMs: Int,
        peakFallSpeed: Float,
    ) {
        val dt = seconds.coerceAtLeast(0.0)
        val dtF = dt.toFloat()
        val attackSec = VisualiserSettings.limitedAttackMs(attackMs) / 1000.0
        val releaseSec = VisualiserSettings.limitedReleaseMs(releaseMs) / 1000.0
        val holdSec = VisualiserSettings.limitedPeakHoldMs(peakHoldMs) / 1000f
        val fallRate = VisualiserSettings.limitedPeakFallSpeed(peakFallSpeed)

        val attack = (1.0 - exp(-dt / attackSec)).toFloat()
        val release = (1.0 - exp(-dt / releaseSec)).toFloat()

        var sumHeight = 0f
        for (i in 0 until SpectrumAnalyzer.BANDS) {
            val target = targets[i]
            val current = heights[i]
            val factor = if (target > current) attack else release
            var next = current + (target - current) * factor
            if (next < SpectrumAnalyzer.SNAP_TO_ZERO && target == 0f) {
                next = 0f
            }
            heights[i] = next
            sumHeight += next

            if (next >= peaks[i]) {
                peaks[i] = next
                peakHoldTimers[i] = holdSec
            } else if (peakHoldTimers[i] > 0f) {
                peakHoldTimers[i] = (peakHoldTimers[i] - dtF).coerceAtLeast(0f)
            } else {
                var p = peaks[i] - fallRate * dtF
                if (p < next) p = next
                if (p < SpectrumAnalyzer.SNAP_TO_ZERO && target == 0f) p = 0f
                peaks[i] = p
            }
        }
        energy = (sumHeight / SpectrumAnalyzer.BANDS).coerceIn(0f, 1f)

        // Stereo L/R VU smoothing + peaks
        leftLevel = smoothScalar(leftLevel, targetLeft, attack, release)
        rightLevel = smoothScalar(rightLevel, targetRight, attack, release)

        if (leftLevel >= leftPeak) {
            leftPeak = leftLevel
            leftPeakTimer = holdSec
        } else if (leftPeakTimer > 0f) {
            leftPeakTimer = (leftPeakTimer - dtF).coerceAtLeast(0f)
        } else {
            var p = leftPeak - fallRate * dtF
            if (p < leftLevel) p = leftLevel
            if (p < SpectrumAnalyzer.SNAP_TO_ZERO && targetLeft == 0f) p = 0f
            leftPeak = p
        }

        if (rightLevel >= rightPeak) {
            rightPeak = rightLevel
            rightPeakTimer = holdSec
        } else if (rightPeakTimer > 0f) {
            rightPeakTimer = (rightPeakTimer - dtF).coerceAtLeast(0f)
        } else {
            var p = rightPeak - fallRate * dtF
            if (p < rightLevel) p = rightLevel
            if (p < SpectrumAnalyzer.SNAP_TO_ZERO && targetRight == 0f) p = 0f
            rightPeak = p
        }
    }

    private fun smoothScalar(current: Float, target: Float, attack: Float, release: Float): Float {
        val factor = if (target > current) attack else release
        var next = current + (target - current) * factor
        if (next < SpectrumAnalyzer.SNAP_TO_ZERO && target == 0f) next = 0f
        return next
    }
}

/**
 * Generates deterministic, realistic synthetic audio features for live Settings preview
 * when playback is paused. Zero heap allocations.
 */
object DemoAudioGenerator {
    const val META_LEFT_DB = 0
    const val META_RIGHT_DB = 1
    const val META_MIN = 2
    const val META_MAX = 3
    const val META_SIZE = 4

    /**
     * Fills [outBandDb] (`64`), [outScope] (`128`), and [outMeta] (`[leftDb, rightDb, min, max]`)
     * with zero heap allocations.
     */
    fun fill(
        timeSeconds: Double,
        outBandDb: FloatArray,
        outScope: FloatArray,
        outMeta: FloatArray,
    ) {
        val t = timeSeconds
        val beat = 0.5 + 0.5 * sin(t * 2.0 * PI * 1.9)
        val groove = 0.5 + 0.5 * sin(t * 2.0 * PI * 0.45 + 0.7)
        val bandCount = min(outBandDb.size, SpectrumAnalyzer.BANDS)
        for (i in 0 until bandCount) {
            val norm = i.toDouble() / (bandCount - 1).coerceAtLeast(1)
            val bassWeight = exp(-norm * 3.2) * (0.45 + 0.55 * beat)
            val midWave = 0.35 * (0.5 + 0.5 * sin(t * 4.2 + norm * 9.0)) * exp(-((norm - 0.4) * (norm - 0.4)) / 0.08)
            val trebleShimmer = 0.22 * (0.5 + 0.5 * sin(t * 7.8 - norm * 14.0)) * groove * norm
            val level = (bassWeight * 0.75 + midWave + trebleShimmer).coerceIn(0.02, 0.96)
            outBandDb[i] = SpectrumAnalyzer.FLOOR_DB +
                (SpectrumAnalyzer.CEILING_DB - SpectrumAnalyzer.FLOOR_DB) * level.toFloat()
        }

        var minSample = 0f
        var maxSample = 0f
        val scopeLen = outScope.size
        for (i in 0 until scopeLen) {
            val phase = i.toDouble() / scopeLen * 2.0 * PI
            val sample = (
                0.55 * sin(phase * 2.0) * (0.6 + 0.4 * beat) +
                    0.25 * sin(phase * 5.0 + t * 3.0) +
                    0.12 * sin(phase * 9.0 - t * 5.5)
                ).toFloat().coerceIn(-1f, 1f)
            outScope[i] = sample
            if (sample < minSample) minSample = sample
            if (sample > maxSample) maxSample = sample
        }

        val leftNorm = (0.35 + 0.55 * beat + 0.1 * sin(t * 3.3)).coerceIn(0.05, 0.95).toFloat()
        val rightNorm = (0.35 + 0.55 * beat + 0.1 * cos(t * 2.9)).coerceIn(0.05, 0.95).toFloat()
        val leftDb = SpectrumAnalyzer.FLOOR_DB + (SpectrumAnalyzer.CEILING_DB - SpectrumAnalyzer.FLOOR_DB) * leftNorm
        val rightDb = SpectrumAnalyzer.FLOOR_DB + (SpectrumAnalyzer.CEILING_DB - SpectrumAnalyzer.FLOOR_DB) * rightNorm
        if (outMeta.size >= META_SIZE) {
            outMeta[META_LEFT_DB] = leftDb
            outMeta[META_RIGHT_DB] = rightDb
            outMeta[META_MIN] = minSample
            outMeta[META_MAX] = maxSample
        }
    }
}

/**
 * Fixed-length rolling waveform history of [COLUMNS] min/max sample pairs.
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

    /** Copies the rolling history oldest -> newest into [outMin] and [outMax] with zero heap allocations. */
    fun copyTo(outMin: FloatArray, outMax: FloatArray) {
        val count = min(COLUMNS, min(outMin.size, outMax.size))
        for (i in 0 until count) {
            val idx = (head + i) % COLUMNS
            outMin[i] = mins[idx]
            outMax[i] = maxs[idx]
        }
    }

    fun minList(): List<Float> = List(COLUMNS) { i -> mins[(head + i) % COLUMNS] }

    fun maxList(): List<Float> = List(COLUMNS) { i -> maxs[(head + i) % COLUMNS] }

    companion object {
        const val COLUMNS = 64
    }
}
