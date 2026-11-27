// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.common

import coil3.intercept.Interceptor
import coil3.request.CachePolicy
import coil3.request.ImageResult
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.File
import local.arae.flutterplay.core.OfflineKindView
import local.arae.flutterplay.data.CoreSession

/** The size in pixels of the cover that the downloader stores for a pin (`COVER_SIZE` of `offline_downloader.rs`, OFFLINE_DESIGN.md, finding F13). */
internal const val OFFLINE_COVER_PX = 512

/**
 * Chooses where a cover comes from (OFFLINE_DESIGN.md, section 13.3). A request with [CoverData] becomes one of two requests:
 *
 * - The file of the download, when the core has one for the cover and the file is large enough: the app is offline, or the request asks for
 *   [OFFLINE_COVER_PX] pixels or fewer. In offline mode a larger request gets the file too, and Coil scales it up. Online, a larger request
 *   (the player cover on a dense screen) goes to the server, which gives a sharp cover.
 * - The address of the server. In offline mode this request may read the disk cache of Coil but never the network, so a cover that the app
 *   has seen stays, and a cover that it has not seen shows the placeholder of the app, with no error message.
 *
 * The memory cache of Coil is read after the interceptors (`EngineInterceptor`), so this code runs for each cover that a screen shows. The question to the core
 * costs a call to its runtime, so the code asks only while at least one pin exists: the downloader stores covers for pins only.
 */
class CoverInterceptor(private val core: CoreSession) : Interceptor {
    override suspend fun intercept(chain: Interceptor.Chain): ImageResult {
        val data = chain.request.data as? CoverData ?: return chain.proceed()
        val offline = core.offline.value.kind != OfflineKindView.ONLINE
        val file = if (core.pins.value.isEmpty()) {
            null
        } else {
            // The call runs on the IO dispatcher. Coil can run an interceptor with an unconfined dispatcher, and UniFFI resumes a suspended call on the
            // thread of the core. The core call then polls again on that thread, inside its own callback, and the runtime of Android aborts the process
            // (found by OfflineEndToEndTest: "attempting to detach while still running code").
            withContext(Dispatchers.IO) { core.library.coverOfflineFile(data.coverArtId) }?.takeIf { offline || data.sizePx <= OFFLINE_COVER_PX }
        }
        val request = chain.request.newBuilder().apply {
            if (file != null) {
                data(File(file))
            } else {
                data(data.url())
                if (offline) networkCachePolicy(CachePolicy.DISABLED)
            }
        }.build()
        return chain.withRequest(request).proceed()
    }
}
