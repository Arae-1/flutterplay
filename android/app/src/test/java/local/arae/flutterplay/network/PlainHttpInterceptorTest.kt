// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.network

import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import okhttp3.Request
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Before
import org.junit.Test

class PlainHttpInterceptorTest {
    private lateinit var server: MockWebServer
    private lateinit var other: MockWebServer

    @Before
    fun start() {
        server = MockWebServer().apply { start() }
        other = MockWebServer().apply { start() }
    }

    @After
    fun stop() {
        server.close()
        other.close()
    }

    private fun get(client: okhttp3.OkHttpClient, url: okhttp3.HttpUrl): String =
        client.newCall(Request.Builder().url(url).build()).execute().use { it.body.string() }

    @Test
    fun aRequestToAConfirmedAddressGoesThrough() {
        server.enqueue(MockResponse.Builder().body("pong").build())
        val client = createHttpClient { url -> url.port == server.port }
        assertEquals("pong", get(client, server.url("/rest/ping")))
        assertEquals(1, server.requestCount)
    }

    @Test
    fun aRequestToAnUnconfirmedAddressFailsBeforeAnythingIsSent() {
        val client = createHttpClient { false }
        try {
            get(client, server.url("/rest/ping?u=ann&t=token&s=salt"))
            fail("The request shall fail")
        } catch (error: PlainHttpNotConfirmedException) {
            assertTrue(error.message!!.contains(":${server.port}"))
            // The message has no query: the token of the login stays out of the logs.
            assertFalse(error.message!!.contains("token"))
        }
        assertEquals(0, server.requestCount)
    }

    @Test
    fun aRedirectToAnotherAddressIsCheckedAgain() {
        server.enqueue(
            MockResponse.Builder().code(302).addHeader("Location", other.url("/rest/ping").toString()).build(),
        )
        other.enqueue(MockResponse.Builder().body("pong").build())
        val client = createHttpClient { url -> url.port == server.port }
        try {
            get(client, server.url("/start"))
            fail("The redirect shall fail")
        } catch (_: PlainHttpNotConfirmedException) {
        }
        assertEquals(1, server.requestCount)
        assertEquals(0, other.requestCount)
    }
}
