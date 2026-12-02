// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.perf

/** No-op timing helper retained for source compatibility; production builds do not emit perf logs or frame threads. */
object PerfTimings {
    inline fun <T> traceCall(@Suppress("UNUSED_PARAMETER") name: String, block: () -> T): T = block()
}
