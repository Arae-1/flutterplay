// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.common

import android.content.Context
import android.graphics.Bitmap
import coil3.SingletonImageLoader
import coil3.request.ErrorResult
import coil3.request.ImageRequest
import coil3.request.SuccessResult
import coil3.request.allowHardware
import coil3.toBitmap
import local.arae.flutterplay.data.CoreSession

/**
 * Load a cover as a bitmap that the code can read (no hardware bitmap). The request goes through Coil, so the client of the app with
 * the rule for plain HTTP, the caches of the covers, and the covers of the downloads apply ([CoverInterceptor]). The address holds the login token and goes to Coil only.
 * [sizePx] is one of the sizes that the app asks the server for.
 */
suspend fun loadCoverBitmap(context: Context, core: CoreSession, coverArtId: String, sizePx: Int): Bitmap {
    val key = coverCacheKey(core.session.value.coverServerKey(), coverArtId, sizePx)
    val request = ImageRequest.Builder(context)
        .data(CoverData(coverArtId, sizePx) { core.library.coverUrl(coverArtId, sizePx) })
        .memoryCacheKey(key)
        .diskCacheKey(key)
        .allowHardware(false)
        .build()
    return when (val result = SingletonImageLoader.get(context).execute(request)) {
        is SuccessResult -> result.image.toBitmap()
        // The message of the error can hold the address, so the error does not go on.
        is ErrorResult -> error("The cover did not load: ${result.throwable.javaClass.simpleName}.")
    }
}
