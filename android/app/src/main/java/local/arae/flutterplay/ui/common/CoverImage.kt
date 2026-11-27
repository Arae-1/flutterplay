// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.common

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
import kotlin.math.roundToInt
import coil3.request.crossfade
import coil3.compose.useExistingImageAsPlaceholder
import coil3.annotation.ExperimentalCoilApi
import android.provider.Settings
import android.content.Context
import android.database.ContentObserver
import android.os.Handler
import android.os.Looper
import local.arae.flutterplay.R
import local.arae.flutterplay.core.SessionView

/**
 * Where the covers come from. [serverKey] names the server, so two servers never share a cache entry.
 * [url] asks the core for the address of a cover. Each call gives a new address (a new login salt).
 */
class CoverSource(val serverKey: String, val url: (coverArtId: String, sizePx: Int) -> String?)

val LocalCoverSource = compositionLocalOf<CoverSource?> { null }

/**
 * What a cover request carries as its data. [CoverInterceptor] turns it into the file of a download or into the address of the server.
 * [url] asks the core for the address. It runs when the request loads, so each load has a new login salt.
 */
class CoverData(val coverArtId: String, val sizePx: Int, val url: () -> String?)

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
@OptIn(ExperimentalCoilApi::class)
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
                    .data(CoverData(coverArtId, sizePx) { source.url(coverArtId, sizePx) })
                    .memoryCacheKey(key)
                    .diskCacheKey(key)
                    // A new cover fades in over the cover on the screen (a new song, or a list that loads). Coil measures the time by
                    // itself, so the duration follows the animation scale of the system: scale 0 gives no fade.
                    .crossfade((CROSSFADE_MS * animatorScale(context)).roundToInt())
                    .useExistingImageAsPlaceholder(true)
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

private const val CROSSFADE_MS = 300

@Volatile
private var cachedAnimatorScale: Float? = null

@Volatile
private var animatorScaleObserved = false

/** The animation scale of the system (Settings, Developer options). Compose animations follow it, so the code that Coil runs follows it too. */
private fun animatorScale(context: Context): Float {
    cachedAnimatorScale?.let { return it }
    val appContext = context.applicationContext ?: context
    val resolver = appContext.contentResolver
    val scale = Settings.Global.getFloat(resolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f)
    cachedAnimatorScale = scale
    if (!animatorScaleObserved) {
        animatorScaleObserved = true
        runCatching {
            val uri = Settings.Global.getUriFor(Settings.Global.ANIMATOR_DURATION_SCALE)
            resolver.registerContentObserver(
                uri,
                false,
                object : ContentObserver(Handler(Looper.getMainLooper())) {
                    override fun onChange(selfChange: Boolean) {
                        cachedAnimatorScale = Settings.Global.getFloat(resolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f)
                    }
                },
            )
        }
    }
    return scale
}

/** The corner of a cover in a row (ANDROID_DESIGN.md, section 7.4). */
val CoverShape = RoundedCornerShape(12.dp)
