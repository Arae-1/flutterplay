// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.playback

import androidx.compose.runtime.State
import androidx.compose.runtime.mutableLongStateOf
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.launch
import local.arae.flutterplay.data.SettingsRepository
import local.arae.flutterplay.data.VisualiserSettings
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min

/**
 * Reusable pre-allocated visualiser data read inside Compose's draw phase (`Canvas` / `drawBehind`).
 * Reading [VisualiserController.frameTick] inside the draw lambda guarantees a vsync-synced draw
 * invalidation with zero recompositions and zero per-frame heap allocations.
 */
class VisualiserRenderState {
    val bars = FloatArray(SpectrumAnalyzer.BANDS)
    val peaks = FloatArray(SpectrumAnalyzer.BANDS)
    var barCount: Int = DEFAULT_BAR_COUNT
    val waveformMin = FloatArray(WaveformBuffer.COLUMNS)
    val waveformMax = FloatArray(WaveformBuffer.COLUMNS)
    val oscilloscope = FloatArray(AnalysisAudioProcessor.SCOPE_SAMPLES)
    var leftLevel: Float = 0f
    var rightLevel: Float = 0f
    var leftPeak: Float = 0f
    var rightPeak: Float = 0f
    var energy: Float = 0f
    var isPlaying: Boolean = false
    var isSilent: Boolean = true
    var phaseSeconds: Double = 0.0

    fun reset() {
        bars.fill(0f)
        peaks.fill(0f)
        waveformMin.fill(0f)
        waveformMax.fill(0f)
        oscilloscope.fill(0f)
        leftLevel = 0f
        rightLevel = 0f
        leftPeak = 0f
        rightPeak = 0f
        energy = 0f
        isPlaying = false
        isSilent = true
    }

    companion object {
        const val DEFAULT_BAR_COUNT = 32
    }
}

/**
 * Pre-allocated timestamped ring buffer that delays audio analysis snapshots by `syncOffsetMs`
 * so visualiser motion lines up with audio output / Bluetooth latency. Zero heap allocations.
 */
internal class AudioDelayRing(private val capacity: Int = DEFAULT_CAPACITY) {
    private val timestamps = LongArray(capacity)
    private val bandDbs = Array(capacity) { FloatArray(SpectrumAnalyzer.BANDS) { SpectrumAnalyzer.SILENCE_DB } }
    private val scopes = Array(capacity) { FloatArray(AnalysisAudioProcessor.SCOPE_SAMPLES) }
    private val leftDbs = FloatArray(capacity) { SpectrumAnalyzer.SILENCE_DB }
    private val rightDbs = FloatArray(capacity) { SpectrumAnalyzer.SILENCE_DB }
    private val mins = FloatArray(capacity)
    private val maxs = FloatArray(capacity)

    private var writeIndex = 0
    private var size = 0

    fun clear() {
        writeIndex = 0
        size = 0
    }

    fun push(
        timestampNanos: Long,
        bandDb: FloatArray,
        scope: FloatArray,
        leftDb: Float,
        rightDb: Float,
        minSample: Float,
        maxSample: Float,
    ) {
        val idx = writeIndex
        timestamps[idx] = timestampNanos
        System.arraycopy(bandDb, 0, bandDbs[idx], 0, min(bandDb.size, SpectrumAnalyzer.BANDS))
        System.arraycopy(scope, 0, scopes[idx], 0, min(scope.size, AnalysisAudioProcessor.SCOPE_SAMPLES))
        leftDbs[idx] = leftDb
        rightDbs[idx] = rightDb
        mins[idx] = minSample
        maxs[idx] = maxSample
        writeIndex = (writeIndex + 1) % capacity
        if (size < capacity) size++
    }

    /**
     * Copies the newest buffered snapshot with `timestampNanos <= targetNanos` into the output buffers.
     * If all buffered snapshots are newer than [targetNanos], falls back to the oldest buffered
     * snapshot so startup/resume does not drop to silence while waiting for `syncOffsetMs`.
     * Returns the chosen slot's timestamp, or [NO_SNAPSHOT] if the ring is empty.
     */
    fun readAtOrBefore(
        targetNanos: Long,
        outBandDb: FloatArray,
        outScope: FloatArray,
        outMeta: AnalysisAudioProcessor.SnapshotMeta,
    ): Long {
        if (size == 0) return NO_SNAPSHOT
        for (offset in 1..size) {
            val idx = (writeIndex - offset + capacity) % capacity
            if (timestamps[idx] <= targetNanos) {
                return copySlot(idx, outBandDb, outScope, outMeta)
            }
        }
        val oldestIdx = (writeIndex - size + capacity) % capacity
        return copySlot(oldestIdx, outBandDb, outScope, outMeta)
    }

    private fun copySlot(
        idx: Int,
        outBandDb: FloatArray,
        outScope: FloatArray,
        outMeta: AnalysisAudioProcessor.SnapshotMeta,
    ): Long {
        System.arraycopy(bandDbs[idx], 0, outBandDb, 0, min(outBandDb.size, SpectrumAnalyzer.BANDS))
        System.arraycopy(scopes[idx], 0, outScope, 0, min(outScope.size, AnalysisAudioProcessor.SCOPE_SAMPLES))
        outMeta.leftDb = leftDbs[idx]
        outMeta.rightDb = rightDbs[idx]
        outMeta.min = mins[idx]
        outMeta.max = maxs[idx]
        return timestamps[idx]
    }

    companion object {
        const val DEFAULT_CAPACITY = 48
        const val NO_SNAPSHOT = Long.MIN_VALUE
    }
}

/**
 * Coordinates [AnalysisAudioProcessor] with playback state, reduced motion, refcounted UI watchers,
 * audio-output sync delay, and a Compose vsync frame-clock driver.
 *
 * Callers drive frames from Compose's `LaunchedEffect` + `withFrameNanos { controller.stepFrame(it) }`
 * and read [frameTick] + [renderState] inside `Canvas` / `drawBehind`.
 */
class VisualiserController(
    private val processors: List<AnalysisAudioProcessor>,
    private val settingsFlow: Flow<VisualiserSettings>,
    private val playingFlow: Flow<Boolean>,
    private val settingsRepo: SettingsRepository?,
    private val scope: CoroutineScope,
) {
    private val watcherLock = Any()
    private val watcherCountFlow = MutableStateFlow(0)
    private val previewWatcherCountFlow = MutableStateFlow(0)
    private val activeStateFlow = MutableStateFlow(false)
    val isActive: StateFlow<Boolean> = activeStateFlow.asStateFlow()

    @Volatile
    private var currentSettings: VisualiserSettings = VisualiserSettings()

    @Volatile
    private var isPlaying: Boolean = false

    @Volatile
    private var reducedMotion: Boolean = false

    private val _frameTick = mutableLongStateOf(0L)
    val frameTick: State<Long> = _frameTick

    val renderState = VisualiserRenderState()

    private val stepLock = Any()
    private val barSmoother = BarSmoother()
    private val waveform = WaveformBuffer()
    private val delayRing = AudioDelayRing()

    private val polledBandDb = FloatArray(SpectrumAnalyzer.BANDS) { SpectrumAnalyzer.SILENCE_DB }
    private val polledScope = FloatArray(AnalysisAudioProcessor.SCOPE_SAMPLES)
    private val tempBandDb = FloatArray(SpectrumAnalyzer.BANDS) { SpectrumAnalyzer.SILENCE_DB }
    private val tempScope = FloatArray(AnalysisAudioProcessor.SCOPE_SAMPLES)
    private val tempMeta = AnalysisAudioProcessor.SnapshotMeta()
    private val delayedBandDb = FloatArray(SpectrumAnalyzer.BANDS) { SpectrumAnalyzer.SILENCE_DB }
    private val delayedScope = FloatArray(AnalysisAudioProcessor.SCOPE_SAMPLES)
    private val delayedMeta = AnalysisAudioProcessor.SnapshotMeta()
    private val demoMeta = FloatArray(DemoAudioGenerator.META_SIZE)
    private val lastSeqs = LongArray(processors.size) { -1L }
    private val lastPushNanos = LongArray(processors.size)

    private var lastFrameNanos: Long = 0L
    private var lastRenderedDelayNanos: Long = AudioDelayRing.NO_SNAPSHOT
    private var demoTimeSeconds: Double = 0.0

    val watcherCount: Int get() = watcherCountFlow.value
    val previewWatcherCount: Int get() = previewWatcherCountFlow.value

    fun addWatcher() {
        synchronized(watcherLock) {
            watcherCountFlow.value = watcherCountFlow.value + 1
            syncProcessorEnabledLocked()
        }
    }

    fun removeWatcher() {
        synchronized(watcherLock) {
            watcherCountFlow.value = (watcherCountFlow.value - 1).coerceAtLeast(0)
            syncProcessorEnabledLocked()
        }
    }

    fun addPreviewWatcher() {
        synchronized(watcherLock) {
            previewWatcherCountFlow.value = previewWatcherCountFlow.value + 1
            syncProcessorEnabledLocked()
        }
    }

    fun removePreviewWatcher() {
        synchronized(watcherLock) {
            previewWatcherCountFlow.value = (previewWatcherCountFlow.value - 1).coerceAtLeast(0)
            syncProcessorEnabledLocked()
        }
    }

    fun setReducedMotion(reduced: Boolean) {
        reducedMotion = reduced
    }

    fun cycleStyle() {
        settingsRepo?.update { it.copy(visualiser = it.visualiser.copy(style = it.visualiser.style.next())) }
    }

    fun start() {
        scope.launch {
            combine(
                settingsFlow.distinctUntilChanged(),
                playingFlow.distinctUntilChanged(),
                watcherCountFlow,
                previewWatcherCountFlow,
            ) { settings, playing, watchers, previewWatchers ->
                ConfigSnapshot(settings, playing, watchers, previewWatchers)
            }.collect { cfg ->
                val wasPlaying = isPlaying
                currentSettings = cfg.settings
                isPlaying = cfg.playing
                synchronized(watcherLock) {
                    syncProcessorEnabledLocked()
                }
                val active = (cfg.settings.enabled && cfg.watchers > 0) || cfg.previewWatchers > 0
                activeStateFlow.value = active
                if (!active) {
                    synchronized(stepLock) {
                        resetInternalLocked()
                    }
                } else if (wasPlaying && !cfg.playing) {
                    synchronized(stepLock) {
                        delayRing.clear()
                        lastPushNanos.fill(0L)
                        lastRenderedDelayNanos = AudioDelayRing.NO_SNAPSHOT
                    }
                }
            }
        }
    }

    /**
     * Advances the visualiser simulation to [nowNanos] (from Compose's `withFrameNanos`) with zero
     * per-frame heap allocations. Returns `true` when [renderState] and [frameTick] were updated.
     */
    fun stepFrame(
        nowNanos: Long,
        isPreview: Boolean = false,
        targetBarCount: Int = 0,
    ): Boolean {
        val settings = currentSettings
        val previewActive = isPreview || previewWatcherCountFlow.value > 0
        val active = previewActive || (settings.enabled && watcherCountFlow.value > 0)
        if (!active) return false

        synchronized(stepLock) {
            val minIntervalNanos = when {
                reducedMotion -> REDUCED_INTERVAL_NANOS
                !settings.highRefresh -> LOW_REFRESH_INTERVAL_NANOS
                else -> MIN_VSYNC_GUARD_NANOS
            }
            if (lastFrameNanos != 0L && (nowNanos - lastFrameNanos) < minIntervalNanos) {
                return false
            }
            val dtSeconds = if (lastFrameNanos == 0L) {
                DEFAULT_STEP_SECONDS
            } else {
                ((nowNanos - lastFrameNanos).coerceIn(1_000_000L, MAX_STEP_NANOS)) / 1_000_000_000.0
            }
            lastFrameNanos = nowNanos

            val resolvedBarCount = when {
                settings.barCount > 0 -> settings.barCount
                targetBarCount > 0 -> targetBarCount.coerceIn(8, SpectrumAnalyzer.BANDS)
                else -> VisualiserRenderState.DEFAULT_BAR_COUNT
            }

            val playing = isPlaying
            if (playing) {
                pollProcessorsIntoDelayRing(nowNanos)
                val targetNanos = nowNanos - settings.syncOffsetMs.toLong() * 1_000_000L
                val delayedTs = delayRing.readAtOrBefore(targetNanos, delayedBandDb, delayedScope, delayedMeta)
                if (delayedTs != AudioDelayRing.NO_SNAPSHOT) {
                    barSmoother.update(
                        bandDb = delayedBandDb,
                        seconds = dtSeconds,
                        sensitivityDb = settings.sensitivityDb,
                        frequencyTiltDb = settings.frequencyTiltDb,
                        attackMs = settings.attackMs,
                        releaseMs = settings.releaseMs,
                        peakHoldMs = settings.peakHoldMs,
                        peakFallSpeed = settings.peakFallSpeed,
                        leftDb = delayedMeta.leftDb,
                        rightDb = delayedMeta.rightDb,
                    )
                    System.arraycopy(delayedScope, 0, renderState.oscilloscope, 0, AnalysisAudioProcessor.SCOPE_SAMPLES)
                    if (delayedTs != lastRenderedDelayNanos) {
                        lastRenderedDelayNanos = delayedTs
                        waveform.push(delayedMeta.min, delayedMeta.max)
                    }
                } else {
                    barSmoother.fall(
                        seconds = dtSeconds,
                        releaseMs = settings.releaseMs,
                        peakHoldMs = settings.peakHoldMs,
                        peakFallSpeed = settings.peakFallSpeed,
                    )
                }
            } else if (previewActive) {
                demoTimeSeconds += dtSeconds
                DemoAudioGenerator.fill(demoTimeSeconds, polledBandDb, renderState.oscilloscope, demoMeta)
                barSmoother.update(
                    bandDb = polledBandDb,
                    seconds = dtSeconds,
                    sensitivityDb = settings.sensitivityDb,
                    frequencyTiltDb = settings.frequencyTiltDb,
                    attackMs = settings.attackMs,
                    releaseMs = settings.releaseMs,
                    peakHoldMs = settings.peakHoldMs,
                    peakFallSpeed = settings.peakFallSpeed,
                    leftDb = demoMeta[DemoAudioGenerator.META_LEFT_DB],
                    rightDb = demoMeta[DemoAudioGenerator.META_RIGHT_DB],
                )
                waveform.push(demoMeta[DemoAudioGenerator.META_MIN], demoMeta[DemoAudioGenerator.META_MAX])
            } else {
                barSmoother.fall(
                    seconds = dtSeconds,
                    releaseMs = settings.releaseMs,
                    peakHoldMs = settings.peakHoldMs,
                    peakFallSpeed = settings.peakFallSpeed,
                )
                waveform.pushSilence()
                decayOscilloscope(renderState.oscilloscope)
            }

            barSmoother.copyTo(renderState.bars, renderState.peaks, resolvedBarCount, settings.symmetry)
            renderState.barCount = resolvedBarCount
            waveform.copyTo(renderState.waveformMin, renderState.waveformMax)
            renderState.leftLevel = barSmoother.leftLevel
            renderState.rightLevel = barSmoother.rightLevel
            renderState.leftPeak = barSmoother.leftPeak
            renderState.rightPeak = barSmoother.rightPeak
            renderState.energy = barSmoother.energy
            renderState.isPlaying = playing || previewActive
            renderState.isSilent = barSmoother.isSilent() && waveform.isSilent()
            renderState.phaseSeconds += dtSeconds

            _frameTick.longValue = _frameTick.longValue + 1L
            return true
        }
    }

    private fun pollProcessorsIntoDelayRing(nowNanos: Long) {
        for (i in processors.indices) {
            val proc = processors[i]
            val pending = proc.pendingSnapshotCount(lastSeqs[i])
            if (pending <= 0) continue

            val hopDur = proc.hopDurationNanos
            val spanNanos = (pending - 1).toLong() * hopDur
            val anchoredStart = nowNanos - spanNanos
            val maxAhead = hopDur * 2L
            val maxBehind = hopDur * 4L
            var nextTs = if (lastPushNanos[i] == 0L) anchoredStart else lastPushNanos[i] + hopDur
            if (nextTs < anchoredStart - maxBehind || nextTs + spanNanos > nowNanos + maxAhead) {
                nextTs = anchoredStart.coerceAtLeast(lastPushNanos[i] + 1L)
            }

            var k = 0
            while (proc.readNextSnapshotInto(lastSeqs[i], tempBandDb, tempScope, tempMeta)) {
                lastSeqs[i] = tempMeta.sequence
                val ts = (nextTs + k.toLong() * hopDur).coerceAtMost(nowNanos + maxAhead)
                val clampedTs = if (lastPushNanos[i] != 0L && ts <= lastPushNanos[i]) {
                    lastPushNanos[i] + 1L
                } else {
                    ts
                }
                lastPushNanos[i] = clampedTs
                delayRing.push(
                    timestampNanos = clampedTs,
                    bandDb = tempBandDb,
                    scope = tempScope,
                    leftDb = tempMeta.leftDb,
                    rightDb = tempMeta.rightDb,
                    minSample = tempMeta.min,
                    maxSample = tempMeta.max,
                )
                k++
            }
        }
    }

    private fun decayOscilloscope(scope: FloatArray) {
        for (i in scope.indices) {
            val next = scope[i] * 0.8f
            scope[i] = if (abs(next) < 0.002f) 0f else next
        }
    }

    private fun syncProcessorEnabledLocked() {
        val watchers = watcherCountFlow.value
        val previewWatchers = previewWatcherCountFlow.value
        val active = (currentSettings.enabled && watchers > 0) || previewWatchers > 0
        val enableAnalysis = active && isPlaying
        for (i in processors.indices) {
            processors[i].enabled = enableAnalysis
        }
        activeStateFlow.value = active
    }

    private fun resetInternalLocked() {
        barSmoother.reset()
        waveform.reset()
        delayRing.clear()
        renderState.reset()
        lastSeqs.fill(-1L)
        lastPushNanos.fill(0L)
        lastFrameNanos = 0L
        lastRenderedDelayNanos = AudioDelayRing.NO_SNAPSHOT
        _frameTick.longValue = _frameTick.longValue + 1L
    }

    private data class ConfigSnapshot(
        val settings: VisualiserSettings,
        val playing: Boolean,
        val watchers: Int,
        val previewWatchers: Int,
    )

    companion object {
        private const val MIN_VSYNC_GUARD_NANOS = 1_000_000L
        private const val LOW_REFRESH_INTERVAL_NANOS = 33_333_333L
        private const val REDUCED_INTERVAL_NANOS = 250_000_000L
        private const val MAX_STEP_NANOS = 250_000_000L
        private const val DEFAULT_STEP_SECONDS = 1.0 / 60.0
    }
}
