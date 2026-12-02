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
import androidx.media3.datasource.cache.Cache
import androidx.media3.datasource.cache.CacheDataSource
import androidx.media3.datasource.cache.CacheEvictor
import androidx.media3.datasource.cache.CacheSpan
import androidx.media3.datasource.cache.SimpleCache
import java.io.File
import java.util.TreeSet

/**
 * The cache for streamed audio (OFFLINE_DESIGN.md, section 13.2). A song that played once plays again with no request to the server,
 * and a seek inside a song that the cache holds does not load the data again. The cache is not a pin: the user cannot see or choose its files.
 *
 * The folder is `filesDir/audio-cache`, not `cacheDir`: the system can delete the files of `cacheDir` when the device is low on storage,
 * and a [SimpleCache] keeps an index of its files. A [SimpleCache] on a folder shall be the only one for that folder (the constructor
 * throws an `IllegalStateException` for a second one), so one [AudioCache] lives as long as the application.
 *
 * [folder] is `filesDir/audio-cache` unless a test gives another one. The default cannot be a default argument: the `Application` has no context yet
 * when it builds this object. [limitMib] gives the size limit in MiB when the cache is built, at the first read of a stream. 0 means no cache.
 * Call [updateLimit] to apply a new size limit immediately without restarting the app.
 */
@OptIn(UnstableApi::class)
class AudioCache(
    private val context: Context,
    private val folder: File? = null,
    private val limitMib: () -> Int,
) {
    private val lock = Any()
    private val evictor = DynamicLruCacheEvictor(0L)

    @Volatile
    private var currentLimitMib: Int? = null

    @Volatile
    private var cache: SimpleCache? = null

    private fun getOrCreateCache(): SimpleCache? {
        cache?.let { return it }
        synchronized(lock) {
            cache?.let { return it }
            val mib = currentLimitMib ?: limitMib().also { currentLimitMib = it }
            if (mib <= 0) return null
            evictor.setMaxBytes(mib * BYTES_PER_MIB, null)
            return SimpleCache(
                folder ?: context.filesDir.resolve(FOLDER),
                evictor,
                StandaloneDatabaseProvider(context),
            ).also { cache = it }
        }
    }

    /** The bytes that the cache holds on the disk. 0 when the cache is off. Call it off the main thread: it builds the cache once. */
    val usedBytes: Long get() = getOrCreateCache()?.cacheSpace ?: 0L

    /** The keys of the songs that the cache holds (at least a part of each). Empty when the cache is off. */
    val keys: Set<String> get() = cache?.keys.orEmpty()

    /** Update the cache size limit in MiB immediately, evicting or clearing cached spans as needed. */
    fun updateLimit(newLimitMib: Int) {
        currentLimitMib = newLimitMib
        val active = cache
        if (newLimitMib <= 0) {
            evictor.setMaxBytes(0L, active)
            if (active != null) {
                active.keys.forEach(active::removeResource)
            }
        } else {
            evictor.setMaxBytes(newLimitMib * BYTES_PER_MIB, active)
        }
    }

    /**
     * Delete all songs from the cache. `removeResource` takes out the spans of one key, so the cache object stays and no player has to rebuild its
     * data source (**verified (docs)**: `SimpleCache.removeResource` and `getKeys` in the sources of Media3 1.11.1).
     */
    fun clear() {
        val active = cache ?: return
        active.keys.forEach(active::removeResource)
    }

    /**
     * Wraps [upstream] with the cache. A request with a custom cache key (`MediaItem.Builder.setCustomCacheKey`, which the player sets from the
     * key of the core) goes through the cache. A request without a key goes straight to [upstream]: the default key is the address, which
     * holds a new login salt on each request, so such an entry would never hit and would only use space. A stream that starts at an offset has no key.
     * The cache is built when the first data source is made, on the loader thread of ExoPlayer, so the main thread never waits for it.
     */
    fun wrap(upstream: DataSource.Factory): DataSource.Factory = DataSource.Factory {
        val active = if ((currentLimitMib ?: limitMib()) <= 0) null else getOrCreateCache()
        if (active == null) {
            upstream.createDataSource()
        } else {
            val cached = CacheDataSource.Factory()
                .setCache(active)
                .setUpstreamDataSourceFactory(upstream)
                .setFlags(CacheDataSource.FLAG_IGNORE_CACHE_ON_ERROR)
                .createDataSource()
            KeyedDataSource(cached, upstream.createDataSource())
        }
    }

    /** LRU cache evictor whose maximum byte size can be changed dynamically at runtime. */
    private class DynamicLruCacheEvictor(initialMaxBytes: Long) : CacheEvictor {
        private val lru = TreeSet(
            compareBy<CacheSpan>({ it.lastTouchTimestamp }, { it.key }, { it.position }),
        )
        @Volatile
        private var maxBytes: Long = initialMaxBytes.coerceAtLeast(0L)
        private var currentSize: Long = 0L

        override fun requiresCacheSpanTouches(): Boolean = true

        override fun onCacheInitialized() = Unit

        @Synchronized
        override fun onStartFile(cache: Cache, key: String, position: Long, length: Long) {
            if (length > 0L) {
                evictCache(cache, length)
            }
        }

        @Synchronized
        override fun onSpanAdded(cache: Cache, span: CacheSpan) {
            lru.add(span)
            currentSize += span.length
            evictCache(cache, 0L)
        }

        @Synchronized
        override fun onSpanRemoved(cache: Cache, span: CacheSpan) {
            lru.remove(span)
            currentSize -= span.length
        }

        @Synchronized
        override fun onSpanTouched(cache: Cache, oldSpan: CacheSpan, newSpan: CacheSpan) {
            onSpanRemoved(cache, oldSpan)
            onSpanAdded(cache, newSpan)
        }

        /**
         * Updates [maxBytes] and evicts excess spans without holding the evictor monitor across
         * [Cache.removeSpan], avoiding an AB-BA deadlock with [SimpleCache]'s internal lock.
         */
        fun setMaxBytes(newMaxBytes: Long, cache: Cache?) {
            val target = newMaxBytes.coerceAtLeast(0L)
            synchronized(this) {
                maxBytes = target
            }
            if (cache == null) return
            var previous: CacheSpan? = null
            while (true) {
                val span = synchronized(this) {
                    if (currentSize > maxBytes && lru.isNotEmpty()) lru.first() else null
                } ?: break
                if (span === previous) break
                previous = span
                cache.removeSpan(span)
            }
        }

        private fun evictCache(cache: Cache, requiredSpace: Long) {
            while (currentSize + requiredSpace > maxBytes && lru.isNotEmpty()) {
                cache.removeSpan(lru.first())
            }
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
