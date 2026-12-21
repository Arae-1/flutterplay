// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.data

import android.content.ContentValues
import android.content.Context
import android.content.res.Resources
import android.net.Uri
import android.os.Environment
import android.provider.MediaStore
import java.io.IOException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import local.arae.flutterplay.R
import local.arae.flutterplay.core.ExportTargetView
import local.arae.flutterplay.core.PinKindView
import local.arae.flutterplay.network.createHttpClient
import okhttp3.OkHttpClient
import okhttp3.Request

/** Outcome of exporting one or more audio files to `MediaStore.Downloads`. */
data class ExportResult(
    val saved: Int,
    val failed: Int,
    val firstError: String = "",
)

/** Format an [ExportResult] as a user-facing summary message. */
fun ExportResult.summaryMessage(resources: Resources): String = when {
    saved == 1 && failed == 0 -> resources.getString(R.string.downloads_export_saved_one)
    saved > 1 && failed == 0 -> resources.getString(R.string.downloads_export_saved_many, saved)
    saved > 0 && failed > 0 -> resources.getString(R.string.downloads_export_saved_partial, saved, failed)
    firstError.isNotBlank() -> resources.getString(R.string.downloads_export_failed_detail, firstError)
    else -> resources.getString(R.string.downloads_export_failed)
}

/**
 * Streams resolved [ExportTargetView] items directly into `MediaStore.Downloads` (`minSdk = 33`,
 * no storage permission required).
 */
object DeviceDownloader {
    private const val BASE_FOLDER = "Flutterplay"
    private val exportScope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    /**
     * Resolves export targets for [kind]/[itemId] and downloads them in the background.
     * Posts the final summary message to [core]'s snackbar message stream.
     */
    fun saveToDownloads(
        context: Context,
        core: CoreSession,
        kind: PinKindView,
        itemId: String,
    ) {
        val appContext = context.applicationContext
        exportScope.launch {
            val resources = appContext.resources
            val targets = runCatching {
                core.library.exportTargets(kind, itemId)
            }.getOrElse { error ->
                val detail = error.message?.takeIf { it.isNotBlank() } ?: error::class.java.simpleName
                core.postMessage(ExportResult(saved = 0, failed = 1, firstError = detail).summaryMessage(resources))
                return@launch
            }
            if (targets.isEmpty()) {
                core.postMessage(ExportResult(saved = 0, failed = 0).summaryMessage(resources))
                return@launch
            }
            val result = downloadTargets(appContext, core, targets)
            core.postMessage(result.summaryMessage(resources))
        }
    }

    /** Downloads every target in [targets] into `MediaStore.Downloads/Flutterplay/...`. */
    suspend fun downloadTargets(
        context: Context,
        core: CoreSession,
        targets: List<ExportTargetView>,
    ): ExportResult = withContext(Dispatchers.IO) {
        val client = createHttpClient(core.requestPolicy)
            .newBuilder()
            .followRedirects(true)
            .followSslRedirects(true)
            .build()

        var saved = 0
        var failed = 0
        var firstError = ""

        for (target in targets) {
            val outcome = downloadOne(context, client, target)
            if (outcome == null) {
                saved += 1
            } else {
                failed += 1
                if (firstError.isEmpty()) {
                    firstError = outcome
                }
            }
        }
        ExportResult(saved = saved, failed = failed, firstError = firstError)
    }

    /** Returns `null` on success, or a short error message on failure. */
    private fun downloadOne(
        context: Context,
        client: OkHttpClient,
        target: ExportTargetView,
    ): String? {
        val resolver = context.contentResolver
        val relativePath = buildRelativePath(target.relativeDir)
        val values = ContentValues().apply {
            put(MediaStore.Downloads.DISPLAY_NAME, target.fileName)
            put(MediaStore.Downloads.MIME_TYPE, target.mimeType)
            put(MediaStore.Downloads.RELATIVE_PATH, relativePath)
            put(MediaStore.Downloads.IS_PENDING, 1)
        }
        val uri: Uri = resolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values)
            ?: return "Could not create download entry"

        val primaryError = streamToUri(context, client, target.url, uri)
        val finalError = if (primaryError == null) {
            null
        } else if (target.fallbackUrl.isNotBlank() && target.fallbackUrl != target.url) {
            streamToUri(context, client, target.fallbackUrl, uri) ?: null
        } else {
            primaryError
        }

        if (finalError != null) {
            runCatching { resolver.delete(uri, null, null) }
            return finalError
        }

        val publish = ContentValues().apply {
            put(MediaStore.Downloads.IS_PENDING, 0)
        }
        val updated = runCatching { resolver.update(uri, publish, null, null) }.getOrDefault(0)
        if (updated <= 0) {
            runCatching { resolver.delete(uri, null, null) }
            return "Could not finalize download entry"
        }
        return null
    }

    private fun streamToUri(
        context: Context,
        client: OkHttpClient,
        url: String,
        destination: Uri,
    ): String? = runCatching {
        val request = Request.Builder().url(url).build()
        client.newCall(request).execute().use { response ->
            if (!response.isSuccessful) {
                throw IOException("HTTP ${response.code}")
            }
            val contentType = response.header("Content-Type").orEmpty()
            if (isErrorContentType(contentType)) {
                throw IOException("Unexpected response type")
            }
            val body = response.body ?: throw IOException("Empty response")
            val out = context.contentResolver.openOutputStream(destination, "wt")
                ?: throw IOException("Cannot open output stream")
            out.use { stream ->
                body.byteStream().use { input ->
                    input.copyTo(stream)
                }
                stream.flush()
            }
        }
        null
    }.getOrElse { error ->
        error.message?.takeIf { it.isNotBlank() } ?: error::class.java.simpleName
    }

    private fun buildRelativePath(relativeDir: String): String {
        val base = "${Environment.DIRECTORY_DOWNLOADS}/$BASE_FOLDER"
        val cleaned = relativeDir.trim().trim('/')
        return if (cleaned.isEmpty()) base else "$base/$cleaned"
    }

    private fun isErrorContentType(raw: String): Boolean {
        val mediaType = raw.substringBefore(';').trim().lowercase()
        if (mediaType.isEmpty()) return false
        return mediaType == "text/html" ||
            mediaType == "application/xhtml+xml" ||
            mediaType == "text/xml" ||
            mediaType == "application/xml" ||
            mediaType == "application/json" ||
            mediaType.endsWith("+xml") ||
            mediaType.endsWith("+json")
    }
}
