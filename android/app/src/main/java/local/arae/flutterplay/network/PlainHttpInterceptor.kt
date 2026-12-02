// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.network

import java.io.IOException
import okhttp3.HttpUrl
import okhttp3.Interceptor
import okhttp3.OkHttpClient
import okhttp3.Response

/** Decides whether the app may send a request to an address. The core holds the confirmations (see `CoreSession`). */
fun interface RequestPolicy {
    fun allows(url: HttpUrl): Boolean
}

/** The request went to an `http` address that the user did not confirm. The message has no path and no query. */
class PlainHttpNotConfirmedException(origin: String) : IOException("Plain HTTP is not confirmed for $origin")

/**
 * Fails a request to an `http` address that the user did not confirm at sign in.
 * The network security config of the app allows plain HTTP for every address (the addresses are not known at build time),
 * so this check enforces the rule (ANDROID_ARCHITECTURE.md, section 7.2).
 * It is a network interceptor: OkHttp calls it for each hop, so a redirect to another address is checked too.
 */
class PlainHttpInterceptor(private val policy: RequestPolicy) : Interceptor {
    override fun intercept(chain: Interceptor.Chain): Response {
        val url = chain.request().url
        if (!policy.allows(url)) {
            throw PlainHttpNotConfirmedException("${url.scheme}://${url.host}:${url.port}")
        }
        return chain.proceed(chain.request())
    }
}

/** The OkHttp client of the app. The player and the image loader use it (milestones A4 and A5). */
fun createHttpClient(policy: RequestPolicy): OkHttpClient =
    OkHttpClient.Builder().addNetworkInterceptor(PlainHttpInterceptor(policy)).build()

/** OkHttp client for internet radio streams, which may use plain HTTP on third-party origins and redirects. */
fun createRadioHttpClient(): OkHttpClient = OkHttpClient.Builder().build()
