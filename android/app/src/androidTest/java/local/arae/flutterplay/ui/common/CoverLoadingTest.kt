// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.common

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import coil3.SingletonImageLoader
import coil3.request.CachePolicy
import coil3.request.ErrorResult
import coil3.request.ImageRequest
import coil3.request.SuccessResult
import coil3.decode.DataSource
import kotlinx.coroutines.runBlocking
import local.arae.flutterplay.FlutterplayApplication
import local.arae.flutterplay.data.FakeServerSession
import local.arae.flutterplay.network.PlainHttpInterceptor
import local.arae.flutterplay.network.PlainHttpNotConfirmedException
import okhttp3.OkHttp
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeNotNull
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The covers load through the image loader (Coil 3.6.3) and the OkHttp client of the app (OkHttp 5.5.1), which both Coil and the
 * plain-HTTP interceptor use. This checks that the libraries work together, because Coil 3.6.3 was built with OkHttp 4.12.0.
 * The fake server serves one image for every cover. Pass the address with `-e serverUrl http://127.0.0.1:<port>`.
 */
@RunWith(AndroidJUnit4::class)
class CoverLoadingTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val application = context.applicationContext as FlutterplayApplication
    private val loader get() = SingletonImageLoader.get(context)

    @Before
    fun setUp() {
        assumeNotNull(FakeServerSession.serverUrl)
        FakeServerSession.signInAndSync()
        loader.memoryCache?.clear()
        loader.diskCache?.clear()
    }

    @After
    fun tearDown() {
        if (FakeServerSession.serverUrl != null) FakeServerSession.forget()
    }

    private fun request(coverArtId: String, sizePx: Int, memory: CachePolicy = CachePolicy.ENABLED): ImageRequest {
        val key = coverCacheKey("test-server", coverArtId, sizePx)
        return ImageRequest.Builder(context)
            .data(FakeServerSession.core.library.coverUrl(coverArtId, sizePx))
            .memoryCacheKey(key)
            .diskCacheKey(key)
            .memoryCachePolicy(memory)
            .build()
    }

    @Test
    fun theLibrariesOfTheClientAreTheOnesThatTheAppDeclares() {
        assertEquals("5.5.1", OkHttp.VERSION)
        assertTrue(application.httpClient.networkInterceptors.any { it is PlainHttpInterceptor })
    }

    @Test
    fun aCoverLoadsThroughTheSharedClient() = runBlocking {
        val result = loader.execute(request("al-al0-0", 64))
        assertTrue("The cover shall load: $result", result is SuccessResult)
        result as SuccessResult
        assertEquals(DataSource.NETWORK, result.dataSource)
        assertEquals(1, result.image.width)
    }

    @Test
    fun theSecondLoadComesFromTheCachesAlthoughTheAddressHasANewSalt() = runBlocking {
        val first = request("al-al0-1", 128)
        val second = request("al-al0-1", 128)
        assertTrue("Each address has its own salt", first.data != second.data)
        assertEquals(DataSource.NETWORK, (loader.execute(first) as SuccessResult).dataSource)
        assertEquals(DataSource.MEMORY_CACHE, (loader.execute(second) as SuccessResult).dataSource)
        val third = request("al-al0-1", 128, memory = CachePolicy.DISABLED)
        assertEquals(DataSource.DISK, (loader.execute(third) as SuccessResult).dataSource)
    }

    @Test
    fun anAddressThatTheUserDidNotConfirmFailsInTheInterceptor() = runBlocking {
        // The server answers on "localhost" too, but the user confirmed the address with "127.0.0.1". A network interceptor runs
        // after the connection opened, so the address shall be one that the device can reach.
        val unconfirmed = checkNotNull(FakeServerSession.serverUrl).replace("127.0.0.1", "localhost")
        val result = loader.execute(ImageRequest.Builder(context).data("$unconfirmed/rest/getCoverArt?id=al-al0-0").build())
        assertTrue("The request shall fail: $result", result is ErrorResult)
        var cause: Throwable? = (result as ErrorResult).throwable
        while (cause != null && cause !is PlainHttpNotConfirmedException) cause = cause.cause
        assertTrue("The interceptor shall stop the request: ${result.throwable}", cause is PlainHttpNotConfirmedException)
    }
}
