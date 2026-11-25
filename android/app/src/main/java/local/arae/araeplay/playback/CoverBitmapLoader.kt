// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay.playback

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import androidx.annotation.OptIn
import androidx.media3.common.util.BitmapLoader
import androidx.media3.common.util.UnstableApi
import androidx.media3.common.util.Util
import coil3.SingletonImageLoader
import coil3.request.ErrorResult
import coil3.request.ImageRequest
import coil3.request.SuccessResult
import coil3.request.allowHardware
import coil3.toBitmap
import com.google.common.util.concurrent.ListenableFuture
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.guava.future
import local.arae.araeplay.data.CoreSession
import local.arae.araeplay.ui.common.coverCacheKey
import local.arae.araeplay.ui.common.coverServerKey

/**
 * Gives the cover of the song to the media session. The metadata holds a cover address with the id of the cover only
 * (see [COVER_URI_SCHEME]). This loader asks the core for the real address when it loads, and it loads through Coil, so the
 * client of the app with the rule for plain HTTP and the caches of the covers apply. The real address holds the login token and
 * never goes to the session.
 */
@OptIn(UnstableApi::class)
class CoverBitmapLoader(
    private val context: Context,
    private val core: CoreSession,
    private val scope: CoroutineScope,
) : BitmapLoader {
    override fun supportsMimeType(mimeType: String): Boolean = Util.isBitmapFactorySupportedMimeType(mimeType)

    override fun decodeBitmap(data: ByteArray): ListenableFuture<Bitmap> = scope.future {
        BitmapFactory.decodeByteArray(data, 0, data.size) ?: error("The data is not an image.")
    }

    override fun loadBitmap(uri: Uri): ListenableFuture<Bitmap> = scope.future {
        check(uri.scheme == COVER_URI_SCHEME) { "The address is not a cover address." }
        val coverId = uri.schemeSpecificPart
        val key = coverCacheKey(core.session.value.coverServerKey(), coverId, COVER_SIZE_PX)
        val request = ImageRequest.Builder(context)
            .data(core.library.coverUrl(coverId, COVER_SIZE_PX))
            .memoryCacheKey(key)
            .diskCacheKey(key)
            .allowHardware(false)
            .build()
        when (val result = SingletonImageLoader.get(context).execute(request)) {
            is SuccessResult -> result.image.toBitmap()
            // The message of the error can hold the address, so the error does not go on.
            is ErrorResult -> error("The cover did not load: ${result.throwable.javaClass.simpleName}.")
        }
    }

    private companion object {
        /** One of the sizes that the app asks the server for. The notification shows the cover as large as the screen of the phone. */
        const val COVER_SIZE_PX = 512
    }
}
