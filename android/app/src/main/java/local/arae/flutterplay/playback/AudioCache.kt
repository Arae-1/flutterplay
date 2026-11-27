// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.playback

import android.content.Context
import android.net.Uri
import androidx.annotation.OptIn
import androidx.media3.common.util.UnstableApi
import androidx.media3.database.StandaloneDatabaseProvider
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DataSpec
import androidx.media3.datasource.TransferListener
import androidx.media3.datasource.cache.CacheDataSource
import androidx.media3.datasource.cache.LeastRecentlyUsedCacheEvictor
import androidx.media3.datasource.cache.SimpleCache
import java.io.File

/**
 * The cache for streamed audio (OFFLINE_DESIGN.md, section 13.2). A song that played once plays again with no request to the server,
 * and a seek inside a song that the cache holds does not load the data again. The cache is not a pin: the user cannot see or choose its files.
 *
 * The folder is `filesDir/audio-cache`, not `cacheDir`: the system can delete the files of `cacheDir` when the device is low on storage,
 * and a [SimpleCache] keeps an index of its files. A [SimpleCache] on a folder shall be the only one for that folder (the constructor
 * throws an `IllegalStateException` for a second one), so one [AudioCache] lives as long as the application.
 *
 * [folder] is `filesDir/audio-cache` unless a test gives another one. The default cannot be a default argument: the `Application` has no context yet
 * when it builds this object. [limitMib] gives the size limit in MiB when the cache is built, at the first read of a stream. 0 means no cache. A new limit applies at the
 * next start of the app, as the limit of the cover cache does: the evictor of a built [SimpleCache] has a fixed size.
 */
@OptIn(UnstableApi::class)
class AudioCache(
    private val context: Context,
    private val folder: File? = null,
    private val limitMib: () -> Int,
) {
    private val cache: SimpleCache? by lazy {
        limitMib().takeIf { it > 0 }?.let { mib ->
            SimpleCache(
                folder ?: context.filesDir.resolve(FOLDER),
                LeastRecentlyUsedCacheEvictor(mib * BYTES_PER_MIB),
                StandaloneDatabaseProvider(context),
            )
        }
    }

    /** The bytes that the cache holds on the disk. 0 when the cache is off. Call it off the main thread: it builds the cache once. */
    val usedBytes: Long get() = cache?.cacheSpace ?: 0L

    /** The keys of the songs that the cache holds (at least a part of each). Empty when the cache is off. */
    val keys: Set<String> get() = cache?.keys.orEmpty()

    /**
     * Delete all songs from the cache. `removeResource` takes out the spans of one key, so the cache object stays and no player has to rebuild its
     * data source (**verified (docs)**: `SimpleCache.removeResource` and `getKeys` in the sources of Media3 1.11.1).
     */
    fun clear() {
        val cache = cache ?: return
        cache.keys.forEach(cache::removeResource)
    }

    /**
     * Wraps [upstream] with the cache. A request with a custom cache key (`MediaItem.Builder.setCustomCacheKey`, which the player sets from the
     * key of the core) goes through the cache. A request without a key goes straight to [upstream]: the default key is the address, which
     * holds a new login salt on each request, so such an entry would never hit and would only use space. A stream that starts at an offset has no key.
     * The cache is built when the first data source is made, on the loader thread of ExoPlayer, so the main thread never waits for it.
     */
    fun wrap(upstream: DataSource.Factory): DataSource.Factory = DataSource.Factory {
        val cache = cache
        if (cache == null) {
            upstream.createDataSource()
        } else {
            val cached = CacheDataSource.Factory()
                .setCache(cache)
                .setUpstreamDataSourceFactory(upstream)
                .setFlags(CacheDataSource.FLAG_IGNORE_CACHE_ON_ERROR)
                .createDataSource()
            KeyedDataSource(cached, upstream.createDataSource())
        }
    }

    /** Reads a request with a cache key from [cached] and every other request from [plain]. */
    private class KeyedDataSource(private val cached: DataSource, private val plain: DataSource) : DataSource {
        private var active: DataSource? = null

        override fun addTransferListener(transferListener: TransferListener) {
            cached.addTransferListener(transferListener)
            plain.addTransferListener(transferListener)
        }

        override fun open(dataSpec: DataSpec): Long {
            val source = if (dataSpec.key != null) cached else plain
            active = source
            return source.open(dataSpec)
        }

        override fun read(buffer: ByteArray, offset: Int, length: Int): Int = checkNotNull(active).read(buffer, offset, length)

        override fun getUri(): Uri? = active?.uri

        override fun getResponseHeaders(): Map<String, List<String>> = active?.responseHeaders.orEmpty()

        override fun close() {
            try {
                active?.close()
            } finally {
                active = null
            }
        }
    }

    companion object {
        const val FOLDER = "audio-cache"
        private const val BYTES_PER_MIB = 1024L * 1024L
    }
}
