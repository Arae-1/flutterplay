// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay.ui.common

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import coil3.compose.AsyncImage
import coil3.request.ImageRequest
import local.arae.araeplay.R
import local.arae.araeplay.core.SessionView

/**
 * Where the covers come from. [serverKey] names the server, so two servers never share a cache entry.
 * [url] asks the core for the address of a cover. Each call gives a new address (a new login salt).
 */
class CoverSource(val serverKey: String, val url: (coverArtId: String, sizePx: Int) -> String?)

val LocalCoverSource = compositionLocalOf<CoverSource?> { null }

/** The sizes in pixels that the app asks the server for. A request has the smallest size that is not below the displayed size. */
private val CoverSizes = intArrayOf(64, 128, 256, 512, 1024)

internal fun coverSizeFor(displayPx: Int): Int = CoverSizes.firstOrNull { it >= displayPx } ?: CoverSizes.last()

/** The key of a cover in the memory cache and in the disk cache. The address cannot be the key: its salt changes at each call. */
internal fun coverCacheKey(serverKey: String, coverArtId: String, sizePx: Int): String = "cover|$serverKey|$coverArtId|$sizePx"

/** The name of the server in the cache keys of the covers. It changes with the server and with the user. */
fun SessionView?.coverServerKey(): String = "${this?.serverUrl}|${this?.userName}"

/**
 * A cover. The image has the server size that fits [width] (the displayed width), so the app does not load more pixels than it shows.
 * The caller sets the size of the box with [modifier]. A note shows until the image arrives, and for a cover that does not load.
 */
@Composable
fun CoverImage(
    coverArtId: String,
    width: Dp,
    modifier: Modifier = Modifier,
    shape: Shape = CoverShape,
) {
    val source = LocalCoverSource.current
    val context = LocalContext.current
    val sizePx = coverSizeFor(with(LocalDensity.current) { width.roundToPx() })
    Box(
        modifier = modifier.clip(shape).background(MaterialTheme.colorScheme.surfaceContainerHighest),
        contentAlignment = Alignment.Center,
    ) {
        Icon(
            painterResource(R.drawable.ic_music_note),
            contentDescription = null,
            tint = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        if (source != null && coverArtId.isNotEmpty()) {
            val request = remember(source, coverArtId, sizePx) {
                val key = coverCacheKey(source.serverKey, coverArtId, sizePx)
                ImageRequest.Builder(context)
                    .data(source.url(coverArtId, sizePx))
                    .memoryCacheKey(key)
                    .diskCacheKey(key)
                    .build()
            }
            AsyncImage(
                model = request,
                contentDescription = null,
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize(),
            )
        }
    }
}

/** The corner of a cover in a row (ANDROID_DESIGN.md, section 7.4). */
val CoverShape = RoundedCornerShape(12.dp)
