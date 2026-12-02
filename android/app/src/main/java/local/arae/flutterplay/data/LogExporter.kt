// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.data

import android.content.Context
import android.net.Uri
import android.os.Build
import java.io.File
import java.time.Instant

/**
 * Collects recent device/app logs, redacts sensitive tokens and URL queries via [LogRedactor],
 * and writes them either to `cacheDir/logs/` or to a user-selected document [Uri].
 */
object LogExporter {
    private const val DEFAULT_MAX_LINES = 500

    /** Collects diagnostic metadata and recent `logcat` lines, fully redacted. */
    fun collectRedactedLogs(context: Context, maxLines: Int = DEFAULT_MAX_LINES): String {
        val packageInfo = runCatching {
            context.packageManager.getPackageInfo(context.packageName, 0)
        }.getOrNull()
        val versionName = packageInfo?.versionName ?: "unknown"

        val header = buildString {
            appendLine("Flutterplay diagnostic log")
            appendLine("Timestamp: ${Instant.now()}")
            appendLine("App version: $versionName")
            appendLine("Android SDK: ${Build.VERSION.SDK_INT} (${Build.VERSION.RELEASE})")
            appendLine("Device: ${Build.MANUFACTURER} ${Build.MODEL}")
            appendLine("---")
        }

        val rawLogcat = readLogcat(maxLines)
        return LogRedactor.redact(header + rawLogcat)
    }

    /** Writes redacted logs into `cacheDir/logs/flutterplay-logs.txt` and returns the file. */
    fun writeRedactedLogFile(context: Context, maxLines: Int = DEFAULT_MAX_LINES): File =
        writeCacheLogFile(context, collectRedactedLogs(context, maxLines))

    /** Writes redacted logs to [uri] via [Context.getContentResolver]. */
    fun exportLogsToUri(context: Context, uri: Uri, maxLines: Int = DEFAULT_MAX_LINES): Boolean =
        runCatching {
            val content = collectRedactedLogs(context, maxLines)
            writeCacheLogFile(context, content)
            context.contentResolver.openOutputStream(uri)?.use { out ->
                out.write(content.toByteArray(Charsets.UTF_8))
                out.flush()
            } ?: error("Cannot open output stream for $uri")
            true
        }.getOrDefault(false)

    private fun writeCacheLogFile(context: Context, content: String): File {
        val dir = context.cacheDir.resolve("logs").apply { mkdirs() }
        return dir.resolve("flutterplay-logs.txt").apply { writeText(content) }
    }

    private fun readLogcat(maxLines: Int): String = runCatching {
        val process = ProcessBuilder("logcat", "-d", "-t", maxLines.toString())
            .redirectErrorStream(true)
            .start()
        process.inputStream.bufferedReader().use { it.readText() }.also {
            process.waitFor()
        }
    }.getOrElse { error ->
        "logcat unavailable: ${error.message ?: error::class.java.simpleName}\n"
    }
}
