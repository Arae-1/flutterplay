// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.network

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import okhttp3.Request
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeNotNull
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The network security config of the app allows plain HTTP for every address (the user enters the address at run time).
 * This test sends a request with OkHttp to the fake server. Pass `-e serverUrl http://10.0.2.2:<port>`: the emulator
 * reaches the host there. Use that address and not 127.0.0.1, because Android lets plain HTTP go to loopback in any case.
 * Without `cleartextTrafficPermitted="true"` the request fails with "CLEARTEXT communication ... not permitted".
 */
@RunWith(AndroidJUnit4::class)
class CleartextConfigTest {
    @Test
    fun okHttpReachesAPlainHttpServer() {
        val serverUrl = InstrumentationRegistry.getArguments().getString("serverUrl")
        assumeNotNull(serverUrl)
        val client = createHttpClient { true }
        client.newCall(Request.Builder().url("$serverUrl/rest/ping.view").build()).execute().use { response ->
            assertTrue(response.code in 100..599)
        }
    }
}
