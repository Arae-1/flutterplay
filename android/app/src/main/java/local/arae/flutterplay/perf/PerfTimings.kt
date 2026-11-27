// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.perf

import android.os.Handler
import android.os.HandlerThread
import android.util.Log
import android.view.FrameMetrics
import android.view.Window
import java.util.Locale

/** Lightweight runtime performance timing for frame metrics and slow core/list calls. */
object PerfTimings {
    const val TAG = "flutterplay.perf"
    private const val JANK_THRESHOLD_MS = 7.0
    private const val JANK_120HZ_THRESHOLD_MS = 8.3
    private const val JANK_60HZ_THRESHOLD_MS = 16.6
    private const val CALL_THRESHOLD_MS = 8.0
    private const val SUMMARY_INTERVAL_FRAMES = 120

    inline fun <T> traceCall(name: String, block: () -> T): T {
        val startNs = System.nanoTime()
        try {
            return block()
        } finally {
            logCallIfSlow(name, startNs)
        }
    }

    fun logCallIfSlow(name: String, startNs: Long) {
        val elapsedMs = (System.nanoTime() - startNs) / 1_000_000.0
        if (elapsedMs > CALL_THRESHOLD_MS) {
            try {
                Log.i(TAG, String.format(Locale.US, "call=%s durationMs=%.2f", name, elapsedMs))
            } catch (_: RuntimeException) {
                // android.util.Log is unmocked in plain JVM unit tests.
            }
        }
    }

    /** Attaches a [Window.OnFrameMetricsAvailableListener] on a dedicated background thread. */
    class FrameMonitor {
        private var thread: HandlerThread? = null
        private var handler: Handler? = null
        private var attachedWindow: Window? = null
        private val totalsMs = ArrayList<Double>(SUMMARY_INTERVAL_FRAMES)
        private var jankCount = 0
        private var jank120HzCount = 0
        private var jank60HzCount = 0

        private val listener = Window.OnFrameMetricsAvailableListener { _, metrics, dropCount ->
            if (metrics.getMetric(FrameMetrics.FIRST_DRAW_FRAME) == 1L) return@OnFrameMetricsAvailableListener
            val totalMs = nsToMs(metrics.getMetric(FrameMetrics.TOTAL_DURATION))
            val inputMs = nsToMs(metrics.getMetric(FrameMetrics.INPUT_HANDLING_DURATION))
            val animMs = nsToMs(metrics.getMetric(FrameMetrics.ANIMATION_DURATION))
            val layoutMeasureMs = nsToMs(metrics.getMetric(FrameMetrics.LAYOUT_MEASURE_DURATION))
            val drawMs = nsToMs(metrics.getMetric(FrameMetrics.DRAW_DURATION))
            val syncMs = nsToMs(metrics.getMetric(FrameMetrics.SYNC_DURATION))
            val gpuMs = nsToMs(metrics.getMetric(FrameMetrics.GPU_DURATION))
            val vsyncNs = metrics.getMetric(FrameMetrics.VSYNC_TIMESTAMP)
            val intendedVsyncNs = metrics.getMetric(FrameMetrics.INTENDED_VSYNC_TIMESTAMP)
            val vsyncDelayMs = if (vsyncNs >= 0L && intendedVsyncNs >= 0L) {
                (vsyncNs - intendedVsyncNs).coerceAtLeast(0L) / 1_000_000.0
            } else {
                0.0
            }

            if (totalMs > JANK_THRESHOLD_MS) {
                jankCount++
                if (totalMs > JANK_120HZ_THRESHOLD_MS) jank120HzCount++
                if (totalMs > JANK_60HZ_THRESHOLD_MS) jank60HzCount++
                Log.i(
                    TAG,
                    String.format(
                        Locale.US,
                        "jank totalMs=%.2f inputMs=%.2f animMs=%.2f layoutMeasureMs=%.2f drawMs=%.2f syncMs=%.2f gpuMs=%.2f vsyncDelayMs=%.2f drop=%d",
                        totalMs,
                        inputMs,
                        animMs,
                        layoutMeasureMs,
                        drawMs,
                        syncMs,
                        gpuMs,
                        vsyncDelayMs,
                        dropCount,
                    ),
                )
            }

            totalsMs.add(totalMs)
            if (totalsMs.size >= SUMMARY_INTERVAL_FRAMES) {
                flushSummary()
            }
        }

        fun start() {
            if (thread != null) return
            val t = HandlerThread("flutterplay-perf").apply { start() }
            thread = t
            handler = Handler(t.looper)
        }

        fun attach(window: Window) {
            val h = handler ?: return
            if (attachedWindow === window) return
            detach()
            window.addOnFrameMetricsAvailableListener(listener, h)
            attachedWindow = window
        }

        fun detach() {
            val w = attachedWindow ?: return
            runCatching { w.removeOnFrameMetricsAvailableListener(listener) }
            attachedWindow = null
            handler?.post { flushSummary() }
        }

        fun stop() {
            detach()
            thread?.quitSafely()
            thread = null
            handler = null
        }

        private fun flushSummary() {
            val count = totalsMs.size
            if (count == 0) return
            val sorted = totalsMs.sorted()
            val p50 = percentile(sorted, 0.50)
            val p95 = percentile(sorted, 0.95)
            val p99 = percentile(sorted, 0.99)
            val jankPct = jankCount * 100.0 / count
            val jank120Pct = jank120HzCount * 100.0 / count
            val jank60Pct = jank60HzCount * 100.0 / count
            Log.i(
                TAG,
                String.format(
                    Locale.US,
                    "summary frames=%d jank7_0=%d (%.1f%%) jank8_3=%d (%.1f%%) jank16_6=%d (%.1f%%) p50Ms=%.2f p95Ms=%.2f p99Ms=%.2f",
                    count,
                    jankCount,
                    jankPct,
                    jank120HzCount,
                    jank120Pct,
                    jank60HzCount,
                    jank60Pct,
                    p50,
                    p95,
                    p99,
                ),
            )
            totalsMs.clear()
            jankCount = 0
            jank120HzCount = 0
            jank60HzCount = 0
        }

        private fun nsToMs(ns: Long): Double = if (ns < 0L) 0.0 else ns / 1_000_000.0

        private fun percentile(sorted: List<Double>, p: Double): Double {
            if (sorted.isEmpty()) return 0.0
            val idx = ((sorted.size - 1) * p).toInt().coerceIn(0, sorted.lastIndex)
            return sorted[idx]
        }
    }
}
