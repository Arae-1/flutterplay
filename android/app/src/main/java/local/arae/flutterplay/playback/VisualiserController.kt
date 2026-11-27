// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.playback

import android.os.SystemClock
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import local.arae.flutterplay.data.SettingsRepository
import local.arae.flutterplay.data.VisualiserSettings

/** Immutable snapshot of smoothed visualiser data ready for Compose drawing. */
data class VisualiserFrame(
    val bars: List<Float> = List(SpectrumAnalyzer.BANDS) { 0f },
    val waveformMin: List<Float> = List(WaveformBuffer.COLUMNS) { 0f },
    val waveformMax: List<Float> = List(WaveformBuffer.COLUMNS) { 0f },
)

/**
 * Coordinates [AnalysisAudioProcessor] with playback state, reduced motion, and UI visibility.
 * Only enables PCM analysis and runs the smoothing ticker while the visualiser is enabled and visible on screen.
 */
class VisualiserController(
    private val processor: AnalysisAudioProcessor,
    private val settingsFlow: Flow<VisualiserSettings>,
    private val playingFlow: Flow<Boolean>,
    private val settingsRepo: SettingsRepository,
    private val scope: CoroutineScope,
) {
    private val watchingState = MutableStateFlow(false)
    private val reducedMotionState = MutableStateFlow(false)
    private val frameState = MutableStateFlow(VisualiserFrame())
    val frame: StateFlow<VisualiserFrame> = frameState.asStateFlow()

    private val barSmoother = BarSmoother()
    private val waveform = WaveformBuffer()
    private val bandDb = FloatArray(SpectrumAnalyzer.BANDS) { SpectrumAnalyzer.SILENCE_DB }
    private var lastSeq = -1L
    private var tickerJob: Job? = null

    fun setWatching(watching: Boolean) {
        watchingState.value = watching
    }

    fun setReducedMotion(reduced: Boolean) {
        reducedMotionState.value = reduced
    }

    fun cycleStyle() {
        settingsRepo.update { it.copy(visualiser = it.visualiser.copy(style = it.visualiser.style.next())) }
    }

    fun start() {
        scope.launch {
            combine(
                settingsFlow.distinctUntilChanged(),
                playingFlow.distinctUntilChanged(),
                watchingState,
                reducedMotionState,
            ) { settings, playing, watching, reduced ->
                ActiveConfig(settings, playing, watching, reduced)
            }.collect { cfg ->
                val active = cfg.settings.enabled && cfg.watching
                processor.enabled = active && cfg.playing
                tickerJob?.cancel()
                tickerJob = null
                if (!active) {
                    barSmoother.reset()
                    waveform.reset()
                    lastSeq = -1L
                    frameState.value = VisualiserFrame()
                    return@collect
                }
                val stepMs = if (cfg.reducedMotion) REDUCED_INTERVAL_MS else INTERVAL_MS
                tickerJob = scope.launch {
                    var lastMs = SystemClock.elapsedRealtime()
                    while (isActive) {
                        val nowMs = SystemClock.elapsedRealtime()
                        val dtSeconds = ((nowMs - lastMs).coerceIn(1L, MAX_STEP_MS)) / 1000.0
                        lastMs = nowMs

                        if (cfg.playing) {
                            val snap = processor.readSnapshot(bandDb)
                            if (snap.sequence != lastSeq) {
                                lastSeq = snap.sequence
                                barSmoother.update(bandDb, dtSeconds, cfg.settings.sensitivityDb)
                                waveform.push(snap.min, snap.max)
                            } else {
                                barSmoother.update(bandDb, dtSeconds, cfg.settings.sensitivityDb)
                            }
                            frameState.value = VisualiserFrame(
                                bars = barSmoother.toList(),
                                waveformMin = waveform.minList(),
                                waveformMax = waveform.maxList(),
                            )
                        } else {
                            barSmoother.fall(dtSeconds)
                            waveform.pushSilence()
                            frameState.value = VisualiserFrame(
                                bars = barSmoother.toList(),
                                waveformMin = waveform.minList(),
                                waveformMax = waveform.maxList(),
                            )
                            if (barSmoother.isSilent() && waveform.isSilent()) {
                                break
                            }
                        }
                        delay(stepMs)
                    }
                }
            }
        }
    }

    private data class ActiveConfig(
        val settings: VisualiserSettings,
        val playing: Boolean,
        val watching: Boolean,
        val reducedMotion: Boolean,
    )

    private companion object {
        const val INTERVAL_MS = 33L
        const val REDUCED_INTERVAL_MS = 250L
        const val MAX_STEP_MS = 250L
    }
}
